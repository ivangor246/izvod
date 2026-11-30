use std::future::Future;

use anyhow::{Context, Result, ensure};

use crate::credentials::CredentialId;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModelProvider {
    OpenAi,
    Anthropic,
    DeepSeek,
    Yandex,
    Ollama,
}

impl ModelProvider {
    const ALL: [Self; 5] = [
        Self::OpenAi,
        Self::Anthropic,
        Self::DeepSeek,
        Self::Yandex,
        Self::Ollama,
    ];

    pub fn credential(self) -> Option<CredentialId> {
        match self {
            Self::OpenAi => Some(CredentialId::OpenAi),
            Self::Anthropic => Some(CredentialId::Anthropic),
            Self::DeepSeek => Some(CredentialId::DeepSeek),
            Self::Yandex => Some(CredentialId::Yandex),
            Self::Ollama => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        self.credential().map_or("ollama", CredentialId::as_str)
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct ModelSelection {
    pub provider: ModelProvider,
    model: String,
}

impl ModelSelection {
    pub fn parse(provider: &str, model: &str) -> Result<Self> {
        let provider = ModelProvider::ALL
            .into_iter()
            .find(|id| id.as_str() == provider)
            .context("Unknown model provider")?;
        ensure!(
            !model.chars().any(char::is_control),
            "Model ID contains a control character"
        );
        let model = model.trim();
        ensure!(!model.is_empty(), "Model ID is required");
        Ok(Self {
            provider,
            model: model.to_owned(),
        })
    }

    pub fn model(&self) -> &str {
        &self.model
    }
}

#[derive(Debug)]
pub enum ModelError {
    MissingCredential,
    Storage(anyhow::Error),
    InvalidModel,
    Timeout,
    Provider,
}

pub trait ModelSettingsStore {
    fn model_selection(&self) -> impl Future<Output = Result<Option<ModelSelection>>> + Send;
    fn set_model_selection(&self, selection: &ModelSelection) -> impl Future<Output = Result<()>> + Send;
    fn clear_model_selection(&self) -> impl Future<Output = Result<()>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_provider_model_identifiers() {
        for provider in ["openai", "anthropic", "deepseek", "yandex", "ollama"] {
            let selected = ModelSelection::parse(provider, "  org/model:tag  ").unwrap();
            assert_eq!(selected.provider.as_str(), provider);
            assert_eq!(selected.model(), "org/model:tag");
            assert_eq!(selected.provider.credential().is_none(), provider == "ollama");
        }
    }

    #[test]
    fn rejects_non_model_integrations_and_invalid_ids() {
        assert!(ModelSelection::parse("brave-search", "example").is_err());
        for model in ["", "  ", "a\0b", "model\nname"] {
            assert!(ModelSelection::parse("ollama", model).is_err());
        }
    }
}
