use std::fmt;

const MAX_LANGUAGE_LENGTH: usize = 80;
const MAX_STYLE_LENGTH: usize = 2_000;
const MAX_POST_LENGTH: i32 = 4_096;

#[derive(Debug, PartialEq, Eq)]
pub struct PublicationSettings {
    pub format: PostFormat,
    pub auto_publish: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct PostFormat {
    language: String,
    style: String,
    max_characters: i32,
}

impl PostFormat {
    pub fn new(language: &str, style: &str, max_characters: i32) -> Result<Self, InvalidPublicationSettings> {
        let language = language.trim();
        let style = style.trim();
        if language.contains('\0') || style.contains('\0') {
            return Err(InvalidPublicationSettings::NulCharacter);
        }
        if !(1..=MAX_LANGUAGE_LENGTH).contains(&language.chars().count()) {
            return Err(InvalidPublicationSettings::Language);
        }
        if !(1..=MAX_STYLE_LENGTH).contains(&style.chars().count()) {
            return Err(InvalidPublicationSettings::Style);
        }
        if !(1..=MAX_POST_LENGTH).contains(&max_characters) {
            return Err(InvalidPublicationSettings::MaxCharacters);
        }
        Ok(Self {
            language: language.to_owned(),
            style: style.to_owned(),
            max_characters,
        })
    }

    pub fn language(&self) -> &str {
        &self.language
    }

    pub fn style(&self) -> &str {
        &self.style
    }

    pub fn max_characters(&self) -> i32 {
        self.max_characters
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum InvalidPublicationSettings {
    Language,
    Style,
    MaxCharacters,
    NulCharacter,
}

impl fmt::Display for InvalidPublicationSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Language => write!(
                formatter,
                "Use 1 to {MAX_LANGUAGE_LENGTH} characters for the post language."
            ),
            Self::Style => write!(formatter, "Use 1 to {MAX_STYLE_LENGTH} characters for the post style."),
            Self::MaxCharacters => write!(formatter, "Use a post length limit from 1 to {MAX_POST_LENGTH}."),
            Self::NulCharacter => formatter.write_str("The post language and style cannot contain a NUL character."),
        }
    }
}

impl std::error::Error for InvalidPublicationSettings {}

#[cfg(test)]
mod tests {
    use super::{InvalidPublicationSettings, MAX_LANGUAGE_LENGTH, MAX_POST_LENGTH, PostFormat};

    #[test]
    fn validates_trimmed_settings_and_post_length() {
        let language = "я".repeat(MAX_LANGUAGE_LENGTH);
        let settings = PostFormat::new(&format!(" {language} "), "  Clear  ", MAX_POST_LENGTH).unwrap();
        assert_eq!(settings.language(), language);
        assert_eq!(settings.style(), "Clear");
        assert_eq!(settings.max_characters(), MAX_POST_LENGTH);
        assert_eq!(
            PostFormat::new(&language, "Clear", MAX_POST_LENGTH + 1),
            Err(InvalidPublicationSettings::MaxCharacters)
        );
        assert_eq!(
            PostFormat::new(&language, "  ", 1000),
            Err(InvalidPublicationSettings::Style)
        );
    }
}
