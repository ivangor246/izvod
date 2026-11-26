use url::Url;

#[derive(Debug, PartialEq, Eq)]
pub struct WebUrl(Url);

impl WebUrl {
    pub fn parse(input: &str) -> Option<Self> {
        let input = input.trim();
        if input.chars().any(char::is_control) {
            return None;
        }
        let url = Url::parse(input).ok()?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.has_host()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return None;
        }
        Some(Self(url))
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    pub(crate) fn remove_fragment(&mut self) {
        self.0.set_fragment(None);
    }
}
