#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CredentialId {
    BraveSearch,
    OpenAi,
    Anthropic,
    DeepSeek,
    Yandex,
}

impl CredentialId {
    pub const ALL: [Self; 5] = [Self::BraveSearch, Self::OpenAi, Self::Anthropic, Self::DeepSeek, Self::Yandex];

    /// Stable identifier for the API path, database row, and authenticated encryption context.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BraveSearch => "brave-search",
            Self::OpenAi => "openai",
            Self::Anthropic => "anthropic",
            Self::DeepSeek => "deepseek",
            Self::Yandex => "yandex",
        }
    }
}
