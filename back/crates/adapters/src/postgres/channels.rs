use std::num::NonZeroU32;

use anyhow::{Context, Result, bail};
use izvod_application::channels::{ChannelStore, CollectionSource};
use izvod_domain::channels::{Channel, ChannelSettings, CollectionSchedule};
use izvod_domain::evidence::{EvidencePolicy, EvidenceScore};
use izvod_domain::publication_settings::{PostFormat, PublicationSettings};

use super::Postgres;

type ChannelRow = (i32, String, String);

impl Postgres {
    pub(super) async fn channel_exists(&self, channel: i32) -> Result<bool> {
        sqlx::query_scalar("SELECT EXISTS (SELECT FROM izvod.channels WHERE id = $1)")
            .bind(channel)
            .fetch_one(&self.pool)
            .await
            .context("Could not check whether the channel exists")
    }
}

impl ChannelStore for Postgres {
    async fn collection_schedule(&self, id: i32, source: CollectionSource) -> Result<Option<CollectionSchedule>> {
        let sql = match source {
            CollectionSource::Rss => "SELECT collection_interval_minutes FROM izvod.channels WHERE id = $1",
            CollectionSource::WebSearch => "SELECT search_interval_minutes FROM izvod.channels WHERE id = $1",
        };
        let row = sqlx::query_scalar::<_, Option<i64>>(sql)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .context("Could not load collection schedule")?;
        row.map(|value| {
            let interval_minutes = value
                .map(|minutes| {
                    u32::try_from(minutes)
                        .ok()
                        .and_then(NonZeroU32::new)
                        .context("Invalid stored collection interval")
                })
                .transpose()?;
            Ok(CollectionSchedule { interval_minutes })
        })
        .transpose()
    }

    async fn update_collection_schedule(
        &self,
        id: i32,
        source: CollectionSource,
        schedule: CollectionSchedule,
    ) -> Result<Option<CollectionSchedule>> {
        let sql = match source {
            CollectionSource::Rss => "UPDATE izvod.channels SET collection_interval_minutes = $2 WHERE id = $1",
            CollectionSource::WebSearch => "UPDATE izvod.channels SET search_interval_minutes = $2 WHERE id = $1",
        };
        let result = sqlx::query(sql)
            .bind(id)
            .bind(schedule.interval_minutes.map(|minutes| i64::from(minutes.get())))
            .execute(&self.pool)
            .await
            .context("Could not update collection schedule")?;
        Ok((result.rows_affected() == 1).then_some(schedule))
    }

    async fn evidence_policy(&self, id: i32) -> Result<Option<EvidencePolicy>> {
        let row = sqlx::query_as::<_, (String, Option<i16>)>(
            "SELECT evidence_mode, minimum_evidence_score FROM izvod.channels WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .context("Could not load evidence policy")?;
        row.map(decode_policy).transpose()
    }

    async fn update_evidence_policy(&self, id: i32, policy: EvidencePolicy) -> Result<Option<EvidencePolicy>> {
        let (mode, score) = match policy {
            EvidencePolicy::PrimaryOrCorroborated => ("primary_or_corroborated", None),
            EvidencePolicy::TwoIndependentSources => ("two_independent_sources", None),
            EvidencePolicy::MinimumScore(score) => ("minimum_score", Some(i16::from(score.percent()))),
        };
        let result =
            sqlx::query("UPDATE izvod.channels SET evidence_mode = $2, minimum_evidence_score = $3 WHERE id = $1")
                .bind(id)
                .bind(mode)
                .bind(score)
                .execute(&self.pool)
                .await
                .context("Could not update evidence policy")?;
        Ok((result.rows_affected() == 1).then_some(policy))
    }

    async fn insert_channel(&self, settings: ChannelSettings) -> Result<Channel> {
        let id = sqlx::query_scalar("INSERT INTO izvod.channels (name, topic) VALUES ($1, $2) RETURNING id")
            .bind(settings.name())
            .bind(settings.topic())
            .fetch_one(&self.pool)
            .await
            .context("Could not create channel")?;
        Ok(Channel { id, settings })
    }

    async fn list_channels(&self) -> Result<Vec<Channel>> {
        let rows = sqlx::query_as::<_, ChannelRow>("SELECT id, name, topic FROM izvod.channels ORDER BY id")
            .fetch_all(&self.pool)
            .await
            .context("Could not load channels")?;

        rows.into_iter().map(decode_channel).collect()
    }

    async fn find_channel(&self, id: i32) -> Result<Option<Channel>> {
        let row = sqlx::query_as::<_, ChannelRow>("SELECT id, name, topic FROM izvod.channels WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .context("Could not load channel")?;

        row.map(decode_channel).transpose()
    }

    async fn update_channel(&self, id: i32, settings: ChannelSettings) -> Result<Option<Channel>> {
        let id = sqlx::query_scalar("UPDATE izvod.channels SET name = $2, topic = $3 WHERE id = $1 RETURNING id")
            .bind(id)
            .bind(settings.name())
            .bind(settings.topic())
            .fetch_optional(&self.pool)
            .await
            .context("Could not update channel")?;

        Ok(id.map(|id| Channel { id, settings }))
    }

    async fn publication_settings(&self, id: i32) -> Result<Option<PublicationSettings>> {
        let row = sqlx::query_as::<_, (String, String, i32, bool)>(
            "SELECT post_language, post_style, post_max_characters, auto_publish FROM izvod.channels WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .context("Could not load publication settings")?;

        row.map(|(language, style, max_characters, auto_publish)| {
            let format = PostFormat::new(&language, &style, max_characters).context("Invalid stored post format")?;
            Ok(PublicationSettings { format, auto_publish })
        })
        .transpose()
    }

    async fn update_publication_settings(
        &self,
        id: i32,
        format: PostFormat,
        auto_publish: Option<bool>,
    ) -> Result<Option<PublicationSettings>> {
        let saved_mode = sqlx::query_scalar(
            "UPDATE izvod.channels SET post_language = $2, post_style = $3, post_max_characters = $4,
                    auto_publish = COALESCE($5, auto_publish) WHERE id = $1 RETURNING auto_publish",
        )
        .bind(id)
        .bind(format.language())
        .bind(format.style())
        .bind(format.max_characters())
        .bind(auto_publish)
        .fetch_optional(&self.pool)
        .await
        .context("Could not update publication settings")?;
        Ok(saved_mode.map(|auto_publish| PublicationSettings { format, auto_publish }))
    }
}

fn decode_channel((id, name, topic): ChannelRow) -> Result<Channel> {
    let settings = ChannelSettings::new(&name, &topic).context("Invalid stored channel settings")?;
    Ok(Channel { id, settings })
}

pub(super) fn decode_policy((mode, score): (String, Option<i16>)) -> Result<EvidencePolicy> {
    match (mode.as_str(), score) {
        ("primary_or_corroborated", None) => Ok(EvidencePolicy::PrimaryOrCorroborated),
        ("two_independent_sources", None) => Ok(EvidencePolicy::TwoIndependentSources),
        ("minimum_score", Some(value)) => {
            let score = u8::try_from(value).ok().and_then(EvidenceScore::from_percent);
            score
                .map(EvidencePolicy::MinimumScore)
                .context("Invalid stored evidence score")
        }
        _ => bail!("Invalid stored evidence policy"),
    }
}
