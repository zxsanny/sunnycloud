//! What every component shares: the clock, the API database pool, the audit writer, the metrics registry, the
//! one `AbuseLimiter`, the shutdown signals, and the database readiness item (module-layout open point 4).

use std::sync::Arc;
use std::time::Duration;

use sc_audit::{AuditReader, AuditWriter};
use sc_clock::Clock;
use sc_config::Settings;
use sc_db::{Db, DbConfig, DbRole};
use sc_observability::{
    BuildInfo, CheckFuture, Metrics, ReadinessCheck, ReadinessItem, db_collector,
};
use sc_ratelimit::{AbuseLimiter, LimitId, LimitSpec, LimitTable};
use tokio_util::sync::CancellationToken;

use super::failed;
use crate::build_info;
use crate::command_config::ServeSettings;
use crate::context::ContextBuilder;
use crate::operator_log::OperatorLog;

const MINUTE: Duration = Duration::from_secs(60);
/// `InvalidTokenIp` when `invalid_token_ip_limit` is unset: 100 per minute (owner, batch 53). AC-20 gives no number
/// for `DeviceGrantIp` either, and no component checks that limit yet, so it takes the same default.
const IP_LIMIT_DEFAULT: u64 = 100;

/// The signals `serve` raises at shutdown. `feed` goes to 05's `ChangeFeed` at construction (contract part 2,
/// open point 5) and to `ApiServices::feed_shutdown`; `janitors` ends a running GC cycle between batches.
pub struct Shutdown {
    pub feed: CancellationToken,
    pub janitors: CancellationToken,
}

/// The pool families of the API `Db` (`db_up`, `db_pool_connections{state}`, `db_query_duration_seconds{op}`,
/// `migrations_pending`) on the metrics registry. A context builds it once, so the collector is registered once.
pub struct DbMetrics;

pub(super) fn register(builder: ContextBuilder, clock: Arc<dyn Clock>) -> ContextBuilder {
    builder
        .register::<dyn Clock, _, _>(move |_| {
            let clock = Arc::clone(&clock);
            async move { Ok(clock) }
        })
        .register::<Db, _, _>(|services| async move {
            let settings = services.get::<ServeSettings>().await?;
            let config = DbConfig::from_settings(&settings);
            let db = Db::connect(&config, DbRole::Api)
                .await
                .map_err(|error| failed("the API database pool", error))?;
            Ok(Arc::new(db))
        })
        .register::<AuditReader, _, _>(|services| async move {
            let db = services.get::<Db>().await?;
            Ok(Arc::new(AuditReader::new(Db::clone(&db))))
        })
        .register::<AuditWriter, _, _>(|services| async move {
            let db = services.get::<Db>().await?;
            let clock = services.get::<dyn Clock>().await?;
            Ok(Arc::new(AuditWriter::new(Db::clone(&db), clock)))
        })
        .register::<dyn OperatorLog, _, _>(|services| async move {
            let log: Arc<dyn OperatorLog> = services.get::<AuditWriter>().await?;
            Ok(log)
        })
        .register::<Metrics, _, _>(|_| async {
            let metrics = Metrics::new(BuildInfo {
                version: build_info::VERSION,
                commit: option_env!("SUNNYCLOUD_GIT_COMMIT").unwrap_or("unknown"),
                test_clock: cfg!(feature = "test-clock"),
            })
            .map_err(|error| failed("the metrics registry", error))?;
            Ok(Arc::new(metrics))
        })
        .register::<DbMetrics, _, _>(|services| async move {
            let db = services.get::<Db>().await?;
            let metrics = services.get::<Metrics>().await?;
            db_collector(Db::clone(&db))
                .register(&metrics)
                .map_err(|error| failed("the database metrics", error))?;
            Ok(Arc::new(DbMetrics))
        })
        .register::<AbuseLimiter, _, _>(|services| async move {
            let settings = services.get::<ServeSettings>().await?;
            let clock = services.get::<dyn Clock>().await?;
            let limiter = AbuseLimiter::new(clock, limit_table(&settings))
                .map_err(|error| failed("the abuse limiter", error))?;
            Ok(Arc::new(limiter))
        })
        .register::<Shutdown, _, _>(|_| async {
            Ok(Arc::new(Shutdown {
                feed: CancellationToken::new(),
                janitors: CancellationToken::new(),
            }))
        })
        .register::<DatabaseReady, _, _>(|services| async move {
            let db = services.get::<Db>().await?;
            Ok(Arc::new(DatabaseReady { db: Db::clone(&db) }))
        })
        .register::<MigrationsReady, _, _>(|services| async move {
            let db = services.get::<Db>().await?;
            Ok(Arc::new(MigrationsReady { db: Db::clone(&db) }))
        })
}

/// The configured abuse limits on top of the AC-20 defaults of `LimitTable::new`. The IP limits without an
/// AC-20 number are counted per minute, like the other per-address limits.
fn limit_table(settings: &Settings) -> LimitTable {
    let per_minute = |count: u64| LimitSpec::new(u32::try_from(count).unwrap_or(u32::MAX), MINUTE);
    let invalid_token = per_minute(settings.invalid_token_ip_limit.unwrap_or(IP_LIMIT_DEFAULT));
    let device_grant = per_minute(settings.device_grant_ip_limit.unwrap_or(IP_LIMIT_DEFAULT));
    LimitTable::new(device_grant, invalid_token)
        .with_spec(
            LimitId::SharePasswordLink,
            LimitSpec::new(
                u32::try_from(settings.share_wrong_password_limit).unwrap_or(u32::MAX),
                settings.share_wrong_password_window.get(),
            ),
        )
        .with_spec(
            LimitId::ShareTokenIp,
            per_minute(settings.share_invalid_token_limit),
        )
        .with_max_entries(usize::try_from(settings.ratelimit_max_entries).unwrap_or(usize::MAX))
}

/// The `database` item of `/readyz`: Ok while helper 07's health probe reaches the database.
pub struct DatabaseReady {
    db: Db,
}

impl ReadinessCheck for DatabaseReady {
    fn name(&self) -> &str {
        "database"
    }

    fn check(&self) -> CheckFuture<'_, ReadinessItem> {
        Box::pin(async move {
            if self.db.health().await.reachable {
                ReadinessItem::ok()
            } else {
                ReadinessItem::failing("database unreachable")
            }
        })
    }
}

/// The `migrations` item of `/readyz` (AC-22, AC-65): Ok while every embedded migration is applied. An upgrade or a
/// restore that leaves one pending, or a bookkeeping table that cannot be read, is not ready. An unreachable
/// database fails the `database` item; this one then fails too, because nothing can be said about the schema.
pub struct MigrationsReady {
    db: Db,
}

impl ReadinessCheck for MigrationsReady {
    fn name(&self) -> &str {
        "migrations"
    }

    fn check(&self) -> CheckFuture<'_, ReadinessItem> {
        Box::pin(async move {
            match self.db.health().await.migrations_pending {
                Some(0) => ReadinessItem::ok(),
                Some(_) => ReadinessItem::failing("migrations pending"),
                None => ReadinessItem::failing("migration state unknown"),
            }
        })
    }
}
