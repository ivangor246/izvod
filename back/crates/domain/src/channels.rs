use std::fmt;
use std::num::NonZeroU32;

const MAX_NAME_LENGTH: usize = 120;
const MAX_TOPIC_LENGTH: usize = 2_000;

#[derive(Debug, PartialEq, Eq)]
pub struct Channel {
    pub id: i32,
    pub settings: ChannelSettings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CollectionSchedule {
    pub interval_minutes: Option<NonZeroU32>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ChannelSettings {
    name: String,
    topic: String,
}

impl ChannelSettings {
    pub fn new(name: &str, topic: &str) -> Result<Self, InvalidChannelSettings> {
        let name = name.trim();
        let topic = topic.trim();
        if name.contains('\0') || topic.contains('\0') {
            return Err(InvalidChannelSettings::NulCharacter);
        }
        if !(1..=MAX_NAME_LENGTH).contains(&name.chars().count()) {
            return Err(InvalidChannelSettings::Name);
        }
        if !(1..=MAX_TOPIC_LENGTH).contains(&topic.chars().count()) {
            return Err(InvalidChannelSettings::Topic);
        }
        Ok(Self {
            name: name.to_owned(),
            topic: topic.to_owned(),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn topic(&self) -> &str {
        &self.topic
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum InvalidChannelSettings {
    Name,
    Topic,
    NulCharacter,
}

impl fmt::Display for InvalidChannelSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name => write!(formatter, "Use 1 to {MAX_NAME_LENGTH} characters for the channel name."),
            Self::Topic => write!(
                formatter,
                "Use 1 to {MAX_TOPIC_LENGTH} characters for the channel topic."
            ),
            Self::NulCharacter => formatter.write_str("The channel name and topic cannot contain a NUL character."),
        }
    }
}

impl std::error::Error for InvalidChannelSettings {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_trimmed_unicode_text() {
        let name = "я".repeat(MAX_NAME_LENGTH);
        let settings = ChannelSettings::new(&format!(" {name} "), "  A topic  ").unwrap();
        assert_eq!(settings.name(), name);
        assert_eq!(settings.topic(), "A topic");
        assert_eq!(
            ChannelSettings::new(&format!("{name}я"), "Topic"),
            Err(InvalidChannelSettings::Name)
        );
        assert_eq!(ChannelSettings::new("Name", "  "), Err(InvalidChannelSettings::Topic));
        assert_eq!(
            ChannelSettings::new("Name", "Topic\0"),
            Err(InvalidChannelSettings::NulCharacter)
        );
        assert_eq!(
            ChannelSettings::new("Name\0", "Topic"),
            Err(InvalidChannelSettings::NulCharacter)
        );
    }
}
