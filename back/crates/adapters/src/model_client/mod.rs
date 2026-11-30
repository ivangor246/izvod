mod assessment;
mod drafts;
mod events;
mod evidence;
mod excerpt;

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use genai::adapter::AdapterKind;
use genai::chat::{ChatOptions, ChatRequest, ChatResponseFormat, ReasoningEffort, StopReason};
use genai::resolver::{AuthData, Endpoint};
use genai::{Client, ModelIden, ServiceTarget};
use izvod_application::model_settings::{ModelError, ModelProvider, ModelSelection};
use reqwest::{Url, redirect};

use crate::postgres::CredentialStore;

enum ReplyFormat {
    Text,
    Json,
}

#[derive(Clone)]
pub struct ModelClient {
    client: Client,
    ollama: Endpoint,
    timeout: Duration,
    credentials: Option<Arc<CredentialStore>>,
}

impl ModelClient {
    pub fn new(ollama_url: &str, credentials: Option<Arc<CredentialStore>>, timeout: Duration) -> Result<Self> {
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
        let http = reqwest::Client::builder().redirect(redirect::Policy::none()).build()?;
        Ok(Self {
            client: Client::builder().with_reqwest(http).build()?,
            ollama: Endpoint::from_owned(url.as_str()),
            timeout,
            credentials,
        })
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    pub fn has_credential_store(&self) -> bool {
        self.credentials.is_some()
    }

    pub async fn probe(&self, selection: &ModelSelection) -> Result<(), ModelError> {
        self.chat(
            selection,
            ChatRequest::from_user("Reply with the single word OK."),
            256,
            ReplyFormat::Text,
        )
        .await
        .map(|_| ())
    }

    async fn chat(
        &self,
        selection: &ModelSelection,
        request: ChatRequest,
        cloud_max_tokens: u32,
        format: ReplyFormat,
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
        let (target, mut options) = self.target(selection, auth)?;
        if selection.provider == ModelProvider::Ollama {
            options = options.with_reasoning_effort(ReasoningEffort::Zero);
            if matches!(format, ReplyFormat::Json) {
                options = options.with_response_format(ChatResponseFormat::JsonMode);
            }
        } else {
            options = options.with_max_tokens(cloud_max_tokens);
        }
        let inference = self.client.exec_chat(target, request, Some(&options));
        let response = tokio::time::timeout(self.timeout, inference)
            .await
            .map_err(|_| ModelError::Timeout)?
            .map_err(|_| ModelError::Provider)?;
        if matches!(response.stop_reason, Some(StopReason::MaxTokens(_))) {
            return Err(ModelError::Provider);
        }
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
