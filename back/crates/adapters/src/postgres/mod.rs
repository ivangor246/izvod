mod assessments;
mod channels;
mod credentials;
mod events;
mod materials;
mod model_settings;
mod owner_sessions;
mod publication_schedule;
mod rss;
mod scheduled_assessments;
mod scheduled_rss;
mod scheduled_search;
mod telegram;

pub use credentials::CredentialStore;
pub use events::{ClassificationLease, PreparationLease, QueuedDispatch};
pub use publication_schedule::SaveSchedule;
pub use scheduled_assessments::AssessmentLease;
pub use scheduled_rss::FeedLease;
pub use scheduled_search::SearchLease;

use std::env;

use anyhow::{Context, Result, bail};
use sqlx::migrate::Migrate;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{Connection, PgPool};

const MIGRATIONS_TABLE: &str = "public._izvod_migrations";
const INITIAL_SCHEMA_BEFORE_SESSIONS: &str =
    "4359cfccf2d88182afe656c10f8be36e0bceb66f9daa56a4219ea18f626173ec6c2c993676d1f57604d00cf894927d6e";
const INITIAL_SCHEMA_BEFORE_CHANNELS: &str =
    "a3d05135c2a0010b7d35dda0b79b33b0b094b2b7a906840be88d199207b5094d1b6fb78bcfd69ba8c7eaf540ab1926c7";
const INITIAL_SCHEMA_BEFORE_PUBLICATION_SETTINGS: &str =
    "520fd08c832c6b7f58c7e65678ec3f5e8a0c5a842931dde35df3e849a590f4bc557d2a33269bf256e61c799bee90b34d";
const INITIAL_SCHEMA_BEFORE_AUTO_PUBLISH: &str =
    "09d73af4029449b0c30f62f44fcc9698bde0fc1b1688ffb78e627478414348a8fd16e913f386d22ae9ea5611bbb113a5";
const INITIAL_SCHEMA_BEFORE_EVIDENCE_POLICY: &str =
    "4e625f2c4514be97f0e52caa0bcf728f2f60aa9b4dc4d6c66d9f3ebb54f1ed9912a96c1e763dc2188983cc47fcd7d052";
const INITIAL_SCHEMA_BEFORE_RSS_SOURCES: &str =
    "348e93a9fba4d2e3fdc71b857227bd1a3c6c6d241ae4371b0a4caed34965877d2730a36a1420b430a604df47a5f45f81";
const INITIAL_SCHEMA_BEFORE_MATERIALS: &str =
    "bb4cebc7a9c1516cd817bf8ee831d430b3b16545f26d6a19e3d37273950d4a91b9f99d735c7345eada77b44bfc3e0b54";
const INITIAL_SCHEMA_BEFORE_COLLECTION_SCHEDULE: &str =
    "88424555b6745daddc966690293bcd7eaef583732c5d62aabd855fc5460c921ed0ac9a2487bc80666c269ded4e751c86";
const SEPARATE_OWNER_SESSIONS: &str =
    "b20d6bbd7eedf3129930f6ece0bda05f47f7b91eade3e28c4a42b06a034d22028c50240dc585cd23e0f745c10283f5a7";
const INITIAL_SCHEMA_BEFORE_FEED_LEASES: &str =
    "c74a069dda15631bc29725c2ceb9c8426d109962cc2740bff39edd89d73ba2f62b00feab56a9e541dcf78a2cd335f6b9";
const INITIAL_SCHEMA_BEFORE_INTEGRATION_CREDENTIALS: &str =
    "788d58f57fc35f8251ae08320ad8d167662fd53ec6ad8c51e9cd71bd50e760eb4ce19561280f283ea5c1b7a8f0624793";

const INITIAL_SCHEMA_BEFORE_SEARCH_SCHEDULE: &str =
    "18513e51179f20b3f8b954cff3400476c05be80218f3a926f76794e3d5f2cb58c8b455f2c9d78d486ac8bf4882c86d71";
const INITIAL_SCHEMA_BEFORE_MODEL_SETTINGS: &str =
    "ff8288debcddf749ba016a4f13256f98dee399a8dbbba672162750118c82adac00838f725ede9a84ac0c55811c1ce673";

const INITIAL_SCHEMA_BEFORE_MATERIAL_ASSESSMENTS: &str =
    "b4a956d4d0a512a5b16a956dee41c5ff5411411727c42bc3bf033508c7cc1ad547f7a2ec12e11771dca572e2db45bef0";

const INITIAL_SCHEMA_BEFORE_AUTO_ASSESSMENT: &str =
    "f9d5aa7d5468334850f1ea3b06820b380b95038418e170d95b9cc268395b57077b9e4e850129347a26b2b121804992cc";

const INITIAL_SCHEMA_BEFORE_EVENTS: &str =
    "89f0f619fc7abbf6737c8a19367c4b73117d94f6fd9aa142e75272e2c5151989b4f6fd5f1be27d39d6892f277c0777fa";

const INITIAL_SCHEMA_BEFORE_AUTO_CLASSIFICATION: &str =
    "6ada941a199fde80b28bd7ab3df03d43588b412e10da99dde73776afb21248049c3cfad59f25070f31a2b180a7d597f6";

const INITIAL_SCHEMA_BEFORE_EVENT_EVIDENCE: &str =
    "d31cdcdd0bf4f8922d444d39b2dbc0835b237e81f81dfae360d3d143ea8e1a67df63ea4d5dc4782f189ee6f8ebd6cdb5";

const INITIAL_SCHEMA_BEFORE_FEED_AUTHORITY: &str =
    "77ac4d06644ee90f2ff8c613e90f91b1c1677a96f48636f0635a3add8ab20373adabaf9fd8c668a1bc3953de93cbc86f";

const INITIAL_SCHEMA_BEFORE_DRAFTS: &str =
    "8cad3f2bdd3a046474cb5dfb00edefe106b98c193f7aa8701e4d15c619ec2d7c1eaed92175a03fed5abb8c94cdf84e68";

const INITIAL_SCHEMA_BEFORE_DRAFT_REVIEW: &str =
    "4dedf35139c21a0084b5c4b829fe8ed90ff6313f2469acb3d34622cdb98574f0289c36a783c708c4bf5f6b5bdb94e3a3";

const INITIAL_SCHEMA_BEFORE_TELEGRAM_DESTINATION: &str =
    "d79452108f97717f2b9fceddf7a9a7a6ddb35f857f0175a7f8c7084a31019a7492d001279eb1ffdef7671c1d255f2481";

const INITIAL_SCHEMA_BEFORE_DELIVERIES: &str =
    "b2dd0e465ec5c7cc747cdcd73c71a11bf11051e88d24c36dfb39c512fe19412d0720eba47f04698eefbb9d2b26aa6ca7";

const INITIAL_SCHEMA_BEFORE_PUBLICATION_SCHEDULE: &str =
    "285929e4384acfbb7e37bb0b507b96f29b3a9c5f345da0d0ddf070824abc8fa4a07975a36e272c553bc2ad288dd8582c";

const INITIAL_SCHEMA_BEFORE_AUTO_PREPARATION: &str =
    "06164919d01cd11be136178ddcebb269f5272a15e45620542692270ba129dddc1c7810974a6f2718eb3680e45c79ac09";

const INITIAL_SCHEMA_BEFORE_MATCHING_EVENT_IDS: &str =
    "5f3020b0f06c3fb08c53ae7694f422a7b4ddbe4fc113e0a682698af53088256162ab2b87a18f6a30c20cb70b25a91880";

const INITIAL_SCHEMA_BEFORE_ARCHIVE_SEARCH: &str =
    "386f1db6021ccf05a4b3af5e822c6c7ddcd2a24b95da1c3f835b968f557968077c7222610f3001c1868af17ad0e6ecff";

#[derive(Clone)]
pub struct Postgres {
    pool: PgPool,
}

impl Postgres {
    pub async fn connect() -> Result<Self> {
        let pool = PgPoolOptions::new()
            .connect_with(connect_options()?)
            .await
            .context("Could not connect to PostgreSQL")?;
        Ok(Self { pool })
    }

    pub async fn migrate(&self) -> Result<()> {
        let mut migrator = sqlx::migrate!();
        migrator.dangerous_set_table_name(MIGRATIONS_TABLE);
        migrator.set_locking(false);

        let mut connection = self
            .pool
            .acquire()
            .await
            .context("Could not get a migration connection")?;
        // Closing the connection also releases the advisory lock on failure or cancellation.
        connection.close_on_drop();
        connection
            .lock()
            .await
            .context("Could not lock PostgreSQL migrations")?;
        connection.ensure_migrations_table(MIGRATIONS_TABLE).await?;

        let mut transaction = connection.begin().await?;
        // Replay the idempotent baseline only for known development checksums.
        let replaced = sqlx::query(
            "DELETE FROM public._izvod_migrations WHERE success AND (
                (version = 1 AND checksum IN (
                    decode($1, 'hex'), decode($2, 'hex'), decode($3, 'hex'),
                    decode($4, 'hex'), decode($5, 'hex'), decode($6, 'hex'),
                    decode($7, 'hex'), decode($8, 'hex'), decode($9, 'hex'),
                    decode($10, 'hex'), decode($11, 'hex'), decode($12, 'hex'), decode($13, 'hex'),
                    decode($14, 'hex'), decode($15, 'hex'), decode($16, 'hex'), decode($17, 'hex'),
                    decode($18, 'hex'), decode($19, 'hex'), decode($20, 'hex'), decode($21, 'hex'), decode($22, 'hex'),
                    decode($23, 'hex'), decode($24, 'hex'), decode($25, 'hex'), decode($26, 'hex')))
                OR (version = 2 AND checksum = decode($27, 'hex'))
             )",
        )
        .bind(INITIAL_SCHEMA_BEFORE_SESSIONS)
        .bind(INITIAL_SCHEMA_BEFORE_CHANNELS)
        .bind(INITIAL_SCHEMA_BEFORE_PUBLICATION_SETTINGS)
        .bind(INITIAL_SCHEMA_BEFORE_AUTO_PUBLISH)
        .bind(INITIAL_SCHEMA_BEFORE_EVIDENCE_POLICY)
        .bind(INITIAL_SCHEMA_BEFORE_RSS_SOURCES)
        .bind(INITIAL_SCHEMA_BEFORE_MATERIALS)
        .bind(INITIAL_SCHEMA_BEFORE_COLLECTION_SCHEDULE)
        .bind(INITIAL_SCHEMA_BEFORE_FEED_LEASES)
        .bind(INITIAL_SCHEMA_BEFORE_INTEGRATION_CREDENTIALS)
        .bind(INITIAL_SCHEMA_BEFORE_SEARCH_SCHEDULE)
        .bind(INITIAL_SCHEMA_BEFORE_MODEL_SETTINGS)
        .bind(INITIAL_SCHEMA_BEFORE_MATERIAL_ASSESSMENTS)
        .bind(INITIAL_SCHEMA_BEFORE_AUTO_ASSESSMENT)
        .bind(INITIAL_SCHEMA_BEFORE_EVENTS)
        .bind(INITIAL_SCHEMA_BEFORE_AUTO_CLASSIFICATION)
        .bind(INITIAL_SCHEMA_BEFORE_EVENT_EVIDENCE)
        .bind(INITIAL_SCHEMA_BEFORE_FEED_AUTHORITY)
        .bind(INITIAL_SCHEMA_BEFORE_DRAFTS)
        .bind(INITIAL_SCHEMA_BEFORE_DRAFT_REVIEW)
        .bind(INITIAL_SCHEMA_BEFORE_TELEGRAM_DESTINATION)
        .bind(INITIAL_SCHEMA_BEFORE_DELIVERIES)
        .bind(INITIAL_SCHEMA_BEFORE_PUBLICATION_SCHEDULE)
        .bind(INITIAL_SCHEMA_BEFORE_AUTO_PREPARATION)
        .bind(INITIAL_SCHEMA_BEFORE_MATCHING_EVENT_IDS)
        .bind(INITIAL_SCHEMA_BEFORE_ARCHIVE_SEARCH)
        .bind(SEPARATE_OWNER_SESSIONS)
        .execute(&mut *transaction)
        .await
        .context("Could not reconcile the initial migration history")?;
        if replaced.rows_affected() > 0 {
            migrator
                .run_to(1, &mut *transaction)
                .await
                .context("Could not apply the consolidated initial schema")?;
        }
        transaction.commit().await?;

        migrator
            .run(&mut *connection)
            .await
            .context("Could not apply PostgreSQL migrations")
    }

    pub async fn check(&self) -> Result<()> {
        sqlx::query("SELECT 1")
            .execute(&self.pool)
            .await
            .context("PostgreSQL readiness check failed")?;
        Ok(())
    }
}

fn connect_options() -> Result<PgConnectOptions> {
    // SQLx looks up the password file after resolving connection URL parameters.
    let mut params = form_urlencoded::Serializer::new(String::from("postgres://?"));
    params.append_pair("application_name", "izvod");
    for (variable, parameter) in [
        ("PG_HOST", "host"),
        ("PG_DB", "dbname"),
        ("PG_USER", "user"),
        ("PG_PASS", "password"),
    ] {
        if let Some(value) = optional_env(variable)? {
            params.append_pair(parameter, &value);
        }
    }

    params
        .finish()
        .parse()
        .context("Could not configure PostgreSQL connection")
}

fn optional_env(name: &str) -> Result<Option<String>> {
    match env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(env::VarError::NotUnicode(_)) => bail!("{name} must contain valid UTF-8"),
    }
}
