use anyhow::Result;
use izvod_application::publication_schedule::{PublicationSchedule, WeeklySlot};
use sqlx::types::Json;

use super::Postgres;

pub enum SaveSchedule {
    Saved(PublicationSchedule),
    Missing,
    Invalid(&'static str),
}

impl Postgres {
    pub async fn publication_schedule(&self, channel: i32) -> Result<Option<PublicationSchedule>> {
        let row = sqlx::query_as::<_, (String, Json<Vec<WeeklySlot>>)>(
            "SELECT publication_time_zone, publication_slots FROM izvod.channels WHERE id = $1",
        )
        .bind(channel)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(time_zone, slots)| PublicationSchedule {
            time_zone,
            slots: slots.0,
        }))
    }

    pub async fn set_publication_schedule(
        &self,
        channel: i32,
        mut schedule: PublicationSchedule,
    ) -> Result<SaveSchedule> {
        if let Err(reason) = schedule.normalize() {
            return Ok(SaveSchedule::Invalid(reason));
        }
        let known: bool = sqlx::query_scalar("SELECT EXISTS (SELECT FROM pg_timezone_names WHERE name = $1)")
            .bind(&schedule.time_zone)
            .fetch_one(&self.pool)
            .await?;
        if !known {
            return Ok(SaveSchedule::Invalid("Unknown time zone"));
        }
        let saved =
            sqlx::query("UPDATE izvod.channels SET publication_time_zone = $2, publication_slots = $3 WHERE id = $1")
                .bind(channel)
                .bind(&schedule.time_zone)
                .bind(Json(&schedule.slots))
                .execute(&self.pool)
                .await?;
        Ok(if saved.rows_affected() == 1 {
            SaveSchedule::Saved(schedule)
        } else {
            SaveSchedule::Missing
        })
    }
}
