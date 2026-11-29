mod assessment;
mod drafts;
mod events;
mod evidence;
mod excerpt;

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use genai::adapter::AdapterKind;
use genai::chat::{ChatOptions, ChatRequest};
use genai::resolver::{AuthData, Endpoint};
use genai::{Client, ModelIden, ServiceTarget};
use izvod_application::model_settings::{ModelError, ModelProvider, ModelSelection};
use reqwest::{Url, redirect};

use crate::postgres::CredentialStore;

#[derive(Clone)]
pub struct ModelClient {
    client: Client,
    ollama: Endpoint,
    credentials: Option<Arc<CredentialStore>>,
}

impl ModelClient {
    pub fn new(ollama_url: &str, credentials: Option<Arc<CredentialStore>>) -> Result<Self> {
        let mut url = Url::parse(ollama_url).context("Invalid Ollama base URL")?;
        ensure!(
            matches!(url.scheme(), "http" | "https")
                && url.has_host()
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none(),
            "Expected an HTTP(S) Ollama base URL"
        );
        if !url.path().ends_with('/') {
            url.path_segments_mut().expect("HTTP URL has path segments").push("");
        }
        let http = reqwest::Client::builder()
            .redirect(redirect::Policy::none())
            .timeout(Duration::from_secs(60))
            .build()?;
        Ok(Self {
            client: Client::builder().with_reqwest(http).build()?,
            ollama: Endpoint::from_owned(url.as_str()),
            credentials,
        })
    }

    pub fn has_credential_store(&self) -> bool {
        self.credentials.is_some()
    }

    pub async fn probe(&self, selection: &ModelSelection) -> Result<(), ModelError> {
        self.chat(selection, ChatRequest::from_user("Reply with the single word OK."), 256)
            .await
            .map(|_| ())
    }

    async fn chat(
        &self,
        selection: &ModelSelection,
        request: ChatRequest,
        max_tokens: u32,
    ) -> Result<String, ModelError> {
        let auth = match selection.provider.credential() {
            Some(id) => {
                let store = self.credentials.as_ref().ok_or(ModelError::MissingCredential)?;
                let key = store
                    .load(id)
                    .await
                    .map_err(ModelError::Storage)?
                    .ok_or(ModelError::MissingCredential)?;
                AuthData::from_single(
                    std::str::from_utf8(&key)
                        .context("Invalid stored model key")
                        .map_err(ModelError::Storage)?,
                )
            }
            None => AuthData::None,
        };
        let (target, options) = self.target(selection, auth)?;
        let options = options.with_max_tokens(max_tokens);
        let response = self
            .client
            .exec_chat(target, request, Some(&options))
            .await
            .map_err(|_| ModelError::Provider)?;
        response
            .into_first_text()
            .filter(|s| !s.trim().is_empty())
            .ok_or(ModelError::Provider)
    }

    fn target(&self, selection: &ModelSelection, auth: AuthData) -> Result<(ServiceTarget, ChatOptions), ModelError> {
        let model = selection.model();
        let mut options = ChatOptions::default();
        let (kind, endpoint) = match selection.provider {
            ModelProvider::OpenAi => {
                let kind = match AdapterKind::from_model(model) {
                    Ok(AdapterKind::OpenAIResp) => AdapterKind::OpenAIResp,
                    _ => AdapterKind::OpenAI,
                };
                (kind, Endpoint::from_static("https://api.openai.com/v1/"))
            }
            ModelProvider::Anthropic => (
                AdapterKind::Anthropic,
                Endpoint::from_static("https://api.anthropic.com/v1/"),
            ),
            ModelProvider::DeepSeek => (
                AdapterKind::DeepSeek,
                Endpoint::from_static("https://api.deepseek.com/v1/"),
            ),
            ModelProvider::Yandex => {
                let (folder, _) = model
                    .strip_prefix("gpt://")
                    .and_then(|id| id.split_once('/'))
                    .filter(|(folder, name)| !folder.is_empty() && !name.is_empty())
                    .ok_or(ModelError::InvalidModel)?;
                options = options.with_extra_headers(("OpenAI-Project", folder));
                (
                    AdapterKind::OpenAI,
                    Endpoint::from_static("https://ai.api.cloud.yandex.net/v1/"),
                )
            }
            ModelProvider::Ollama => (AdapterKind::Ollama, self.ollama.clone()),
        };
        Ok((
            ServiceTarget {
                endpoint,
                auth,
                model: ModelIden::new(kind, model),
            },
            options,
        ))
    }
}

#[cfg(test)]
mod tests;
