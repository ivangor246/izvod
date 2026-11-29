use anyhow::{Context, Result};
use izvod_application::model_settings::{ModelSelection, ModelSettingsStore};

use super::Postgres;

impl ModelSettingsStore for Postgres {
    async fn model_selection(&self) -> Result<Option<ModelSelection>> {
        let row = sqlx::query_as::<_, (String, String)>("SELECT provider, model FROM izvod.model_settings")
            .fetch_optional(&self.pool)
            .await
            .context("Could not load model selection")?;
        row.map(|(provider, model)| ModelSelection::parse(&provider, &model))
            .transpose()
    }

    async fn set_model_selection(&self, selection: &ModelSelection) -> Result<()> {
        sqlx::query(
            "INSERT INTO izvod.model_settings (provider, model) VALUES ($1, $2)
             ON CONFLICT (singleton) DO UPDATE SET provider = EXCLUDED.provider, model = EXCLUDED.model",
        )
        .bind(selection.provider.as_str())
        .bind(selection.model())
        .execute(&self.pool)
        .await
        .context("Could not save model selection")?;
        Ok(())
    }

    async fn clear_model_selection(&self) -> Result<()> {
        sqlx::query("DELETE FROM izvod.model_settings WHERE singleton")
            .execute(&self.pool)
            .await
            .context("Could not clear model selection")?;
        Ok(())
    }
}
