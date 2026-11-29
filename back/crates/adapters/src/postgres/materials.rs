use std::num::NonZeroU8;

use anyhow::{Context, Result};
use izvod_application::materials::collection::{ArticleStore, SavedArticle};
use izvod_application::materials::{MaterialDetails, MaterialQueue, MaterialReader, MaterialSummary};
use izvod_application::rss::collection::MaterialStore;
use izvod_domain::rss::FeedEntry;
use izvod_domain::web_url::WebUrl;
use jiff::Timestamp;
use sqlx::Row;
use sqlx::postgres::PgRow;

use super::Postgres;

fn summary(row: &PgRow) -> Result<MaterialSummary> {
    Ok(MaterialSummary {
        id: row.try_get("id")?,
        article_url: row.try_get("article_url")?,
        title: row.try_get("title")?,
        event_id: row.try_get("event_id")?,
        classification_review_required: row.try_get("classification_review_required")?,
        matching_event_ids: row.try_get("matching_event_ids")?,
    })
}

impl MaterialReader for Postgres {
    async fn list_materials(
        &self,
        channel_id: i32,
        queue: Option<MaterialQueue>,
        before_id: Option<i64>,
        limit: NonZeroU8,
    ) -> Result<Option<Vec<MaterialSummary>>> {
        let rows = sqlx::query(
            "SELECT id, article_url, title, event_id, classification_review_required, matching_event_ids
             FROM izvod.materials
             WHERE channel_id = $1 AND ($2::bigint IS NULL OR id < $2) AND (NOT $4 OR classification_review_required)
             ORDER BY id DESC LIMIT $3",
        )
        .bind(channel_id)
        .bind(before_id)
        .bind(i64::from(limit.get()))
        .bind(queue == Some(MaterialQueue::ClassificationReview))
        .fetch_all(&self.pool)
        .await
        .context("Could not list channel materials")?;
        if rows.is_empty() {
            return Ok(self.channel_exists(channel_id).await?.then(Vec::new));
        }
        Ok(Some(rows.iter().map(summary).collect::<Result<_>>()?))
    }

    async fn find_material(&self, channel_id: i32, material_id: i64) -> Result<Option<MaterialDetails>> {
        let row = sqlx::query(
            "SELECT id, article_url, title, event_id, classification_review_required, matching_event_ids, body,
                    (extract(epoch FROM published_at) * 1000000)::bigint AS published_us,
                    (extract(epoch FROM collected_at) * 1000000)::bigint AS collected_us,
                    ARRAY(SELECT feed_url FROM izvod.material_feeds WHERE material_id = m.id ORDER BY feed_url)
                        AS feed_urls
             FROM izvod.materials m WHERE channel_id = $1 AND id = $2",
        )
        .bind(channel_id)
        .bind(material_id)
        .fetch_optional(&self.pool)
        .await
        .context("Could not load channel material")?;
        row.map(|row| {
            let published: Option<i64> = row.try_get("published_us")?;
            Ok(MaterialDetails {
                summary: summary(&row)?,
                body: row.try_get("body")?,
                published_at: published.map(Timestamp::from_microsecond).transpose()?,
                collected_at: Timestamp::from_microsecond(row.try_get("collected_us")?)?,
                feed_urls: row.try_get("feed_urls")?,
            })
        })
        .transpose()
    }
}

impl ArticleStore for Postgres {
    async fn article_id(&self, channel_id: i32, url: &WebUrl) -> Result<Option<i64>> {
        sqlx::query_scalar(
            "SELECT id FROM izvod.materials
             WHERE channel_id = $1 AND url_digest = sha256(convert_to($2, 'UTF8'))",
        )
        .bind(channel_id)
        .bind(url.as_str())
        .fetch_optional(&self.pool)
        .await
        .context("Could not check for a collected article")
    }

    async fn insert_article(
        &self,
        channel_id: i32,
        url: &WebUrl,
        title: Option<&str>,
        body: String,
    ) -> Result<SavedArticle> {
        let inserted = sqlx::query_scalar(
            "INSERT INTO izvod.materials (channel_id, article_url, url_digest, title, body)
             VALUES ($1, $2, sha256(convert_to($2, 'UTF8')), $3, $4)
             ON CONFLICT (channel_id, url_digest) DO NOTHING RETURNING id",
        )
        .bind(channel_id)
        .bind(url.as_str())
        .bind(title.map(|text| text.replace('\0', "�")))
        .bind(body.replace('\0', "�"))
        .fetch_optional(&self.pool)
        .await
        .context("Could not save collected web article")?;
        if let Some(id) = inserted {
            return Ok(SavedArticle::Created(id));
        }
        let id = self
            .article_id(channel_id, url)
            .await?
            .context("Conflicting article is missing")?;
        Ok(SavedArticle::Existing(id))
    }
}

impl MaterialStore for Postgres {
    async fn save_entries(&self, channel_id: i32, source_id: i32, entries: &[FeedEntry]) -> Result<Option<u64>> {
        let mut urls = Vec::with_capacity(entries.len());
        let mut titles = Vec::with_capacity(entries.len());
        let mut bodies = Vec::with_capacity(entries.len());
        let mut dates = Vec::with_capacity(entries.len());
        for entry in entries {
            urls.push(entry.article_url.as_str());
            titles.push(entry.title.as_ref().map(|text| text.replace('\0', "�")));
            bodies.push(entry.body.as_ref().map(|text| text.replace('\0', "�")));
            let date = entry.published_at.map(Timestamp::try_from).transpose()?;
            dates.push(date.map(|ts| ts.to_string()));
        }

        let mut tx = self.pool.begin().await?;
        // The download ran outside this transaction. Keep the subscription until the batch commits.
        let feed_url = sqlx::query_scalar::<_, String>(
            "SELECT url FROM izvod.rss_sources WHERE channel_id = $1 AND id = $2 FOR KEY SHARE",
        )
        .bind(channel_id)
        .bind(source_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(feed_url) = feed_url else {
            return Ok(None);
        };

        let inserted = sqlx::query(
            "INSERT INTO izvod.materials (channel_id, article_url, url_digest, title, body, published_at)
             SELECT $1, url, sha256(convert_to(url, 'UTF8')), title, body, published::timestamptz
             FROM unnest($2::text[], $3::text[], $4::text[], $5::text[])
                  WITH ORDINALITY AS entries(url, title, body, published, position)
             ORDER BY url COLLATE \"C\", position
             ON CONFLICT (channel_id, url_digest) DO NOTHING",
        )
        .bind(channel_id)
        .bind(&urls)
        .bind(&titles)
        .bind(&bodies)
        .bind(&dates)
        .execute(&mut *tx)
        .await
        .context("Could not save collected materials")?
        .rows_affected();

        sqlx::query(
            "INSERT INTO izvod.material_feeds AS saved (material_id, feed_url, matches_saved_content)
             SELECT m.id, $6, bool_or(m.title IS NOT DISTINCT FROM e.title AND m.body IS NOT DISTINCT FROM e.body
                 AND m.published_at IS NOT DISTINCT FROM e.published::timestamptz)
             FROM unnest($2::text[], $3::text[], $4::text[], $5::text[]) e(url, title, body, published)
             JOIN izvod.materials m ON m.channel_id = $1 AND m.url_digest = sha256(convert_to(e.url, 'UTF8'))
             GROUP BY m.id ORDER BY m.id
             ON CONFLICT (material_id, feed_url) DO UPDATE SET matches_saved_content = true
             WHERE excluded.matches_saved_content AND NOT saved.matches_saved_content",
        )
        .bind(channel_id)
        .bind(urls)
        .bind(titles)
        .bind(bodies)
        .bind(dates)
        .bind(feed_url)
        .execute(&mut *tx)
        .await
        .context("Could not record material sources")?;
        tx.commit().await?;
        Ok(Some(inserted))
    }
}

#[cfg(test)]
mod tests {
    use izvod_application::assessment::AssessmentStore;
    use izvod_application::channels::ChannelStore;
    use izvod_application::events::EventMaterialReader;
    use izvod_application::materials::collection::{ArticleReader, collect_article};
    use izvod_application::rss::{AddSourceResult, RssSourceStore};
    use izvod_application::search::SearchResult;
    use izvod_application::search::collection::collect;
    use izvod_domain::channels::ChannelSettings;
    use izvod_domain::rss::FeedUrl;

    use super::*;
    use crate::rss::parse_feed;

    struct FixtureArticles;

    impl ArticleReader for FixtureArticles {
        async fn read_article(&self, url: &WebUrl) -> Result<String> {
            match url.as_str() {
                "https://news.example/article" => Ok("Downloaded page".into()),
                "https://news.example/unavailable" => anyhow::bail!("Page unavailable"),
                _ => panic!("Existing material should skip download"),
            }
        }
    }

    fn hit(url: &str) -> SearchResult {
        SearchResult {
            article_url: WebUrl::parse(url).unwrap(),
            title: "Search title".into(),
            description: Some("Search snippet".into()),
        }
    }

    async fn subscribe(db: &Postgres, channel: i32, url: &str) -> Result<i32> {
        match db.add_source(channel, FeedUrl::parse(url).unwrap(), false).await? {
            AddSourceResult::Added(source) => Ok(source.id),
            _ => anyhow::bail!("Expected a new subscription"),
        }
    }

    #[tokio::test]
    #[ignore = "uses the isolated PostgreSQL database from make test-integration"]
    async fn collection_preserves_materials_and_feed_provenance() -> Result<()> {
        let db = Postgres::connect().await?;
        let channel = db.insert_channel(ChannelSettings::new("Feeds", "News")?).await?.id;
        let other = db.insert_channel(ChannelSettings::new("Other", "News")?).await?.id;
        let url = "https://news.example/feed";
        let first = subscribe(&db, channel, url).await?;
        let second = subscribe(&db, channel, "https://news.example/other").await?;
        let third = subscribe(&db, other, url).await?;
        let xml = br#"<rss version="2.0"><channel>
            <item><link>https://news.example/story#citation</link><title>First</title>
            <description>Original</description><pubDate>Thu, 01 Jan 1970 00:00:00 GMT</pubDate></item>
            <item><link>https://news.example/story#citation</link><title>Repeat</title></item>
            </channel></rss>"#;
        let entries = parse_feed(&FeedUrl::parse(url).unwrap(), xml)?;

        let (a, b) = tokio::try_join!(
            db.save_entries(channel, first, &entries),
            db.save_entries(channel, second, &entries)
        )?;
        assert_eq!(a.unwrap() + b.unwrap(), 1);
        assert_eq!(db.save_entries(channel, first, &entries).await?, Some(0));
        assert_eq!(db.save_entries(other, third, &entries).await?, Some(1));
        assert_eq!(db.save_entries(channel, third, &entries).await?, None);
        assert!(db.remove_source(channel, first).await?);
        assert_eq!(db.save_entries(channel, first, &entries).await?, None);
        let limit = NonZeroU8::MIN;
        let first_page = db.list_materials(channel, None, None, limit).await?.unwrap();
        assert_eq!(first_page.len(), 1);
        let id = first_page[0].id;
        let material = db.find_material(channel, id).await?.unwrap();
        assert_eq!(material.summary.article_url, "https://news.example/story#citation");
        assert_eq!(material.summary.title.as_deref(), Some("First"));
        assert_eq!(material.body.as_deref(), Some("Original"));
        assert_eq!(material.published_at, Some(Timestamp::UNIX_EPOCH));
        assert_eq!(material.feed_urls, [url, "https://news.example/other"]);
        assert!(db.find_material(other, id).await?.is_none());
        let input = db.assessment_input(channel, id).await?.unwrap();
        assert_eq!(input.topic, "News");
        assert_eq!(input.title, material.summary.title);
        assert_eq!(input.body, material.body);
        assert_eq!(input.published_at, material.published_at);
        assert!(db.assessment_input(other, id).await?.is_none());
        let other_page = db.list_materials(other, None, None, limit).await?.unwrap();
        let selected = db.event_materials(channel, &[id, other_page[0].id]).await?;
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].id, id);
        assert_eq!(selected[0].published_at, material.published_at);

        let xml = br#"<rss version="2.0"><channel>
            <item><link>https://news.example/later</link><description>New report</description></item>
            </channel></rss>"#;
        let entries = parse_feed(&FeedUrl::parse(url).unwrap(), xml)?;
        assert_eq!(db.save_entries(channel, second, &entries).await?, Some(1));
        let newest = db.list_materials(channel, None, None, limit).await?.unwrap();
        assert_eq!(newest.len(), 1);
        assert!(newest[0].id > id);
        assert!(newest[0].title.is_none());
        let older = db
            .list_materials(channel, None, Some(newest[0].id), limit)
            .await?
            .unwrap();
        assert_eq!(older.len(), 1);
        assert_eq!(older[0].id, id);
        assert!(
            db.list_materials(channel, None, Some(id), limit)
                .await?
                .unwrap()
                .is_empty()
        );
        assert!(db.list_materials(-1, None, None, limit).await?.is_none());

        let article = "https://news.example/article";
        let failed = "https://news.example/unavailable";
        let hits = [
            hit(&material.summary.article_url),
            hit(failed),
            hit(article),
            hit(article),
        ];
        let report = collect(&db, &FixtureArticles, channel, &hits).await?;
        assert_eq!((report.inserted, report.skipped), (1, 2));
        assert_eq!(report.failed_urls, [failed]);
        let repeated = collect(&db, &FixtureArticles, channel, &hits).await?;
        assert_eq!((repeated.inserted, repeated.skipped), (0, 3));
        let page = db.list_materials(channel, None, None, limit).await?.unwrap();
        let saved = db.find_material(channel, page[0].id).await?.unwrap();
        assert_eq!(saved.summary.article_url, article);
        assert_eq!(saved.body.as_deref(), Some("Downloaded page"));
        assert!(saved.feed_urls.is_empty());
        assert!(db.article_id(other, &hits[2].article_url).await?.is_none());

        let direct_url = &hits[2].article_url;
        let existing = collect_article(&db, &FixtureArticles, channel, direct_url, None)
            .await
            .unwrap();
        assert_eq!(existing, SavedArticle::Existing(saved.summary.id));
        let (first, repeated) = tokio::join!(
            collect_article(&db, &FixtureArticles, other, direct_url, None),
            collect_article(&db, &FixtureArticles, other, direct_url, None)
        );
        let id = match (first.unwrap(), repeated.unwrap()) {
            (SavedArticle::Created(a), SavedArticle::Existing(b))
            | (SavedArticle::Existing(a), SavedArticle::Created(b))
                if a == b =>
            {
                a
            }
            results => anyhow::bail!("Expected both imports to return the same material: {results:?}"),
        };
        let direct = db.find_material(other, id).await?.unwrap();
        assert_eq!(direct.body.as_deref(), Some("Downloaded page"));
        assert!(direct.summary.title.is_none());
        assert!(direct.feed_urls.is_empty());

        let xml = br#"<rss version="2.0"><channel><item><link>https://news.example/article</link>
            <title>Later RSS title</title></item></channel></rss>"#;
        let entries = parse_feed(&FeedUrl::parse(url).unwrap(), xml)?;
        assert_eq!(db.save_entries(channel, second, &entries).await?, Some(0));
        let saved = db.find_material(channel, page[0].id).await?.unwrap();
        assert_eq!(saved.summary.title.as_deref(), Some("Search title"));
        assert_eq!(saved.feed_urls, ["https://news.example/other"]);
        Ok(())
    }
}
