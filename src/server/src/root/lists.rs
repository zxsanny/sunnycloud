//! The late lists (ADR-015): the cycles a constructor graph cannot express, registered once in their documented
//! order and handed to their consumers.

use std::sync::Arc;
use std::time::Duration;

use contracts::{AccountLifecycleHook, BlobOwnerCleanup, CommitEffect, DoctorCheck, Janitor};
use media_api::{DerivedJanitor, JobReaper, MediaEnqueueEffect};
use sc_audit::AuditWriter;
use sc_clock::Clock;
use sc_config::ConfigError;
use sc_db::{Db, DbConfig};
use sc_observability::{HealthContributor, Metrics, ReadinessCheck};
use sunnycloud_admin::DeletionPurger;
use sunnycloud_blobstore::{
    BlobHealthContributor, BlobstoreConfig, GcSweeper, KeyDoctorCheck, OrphanSweeper,
    RetentionCheck, ScrubJanitor, VolumeCheck,
};
use sunnycloud_data_server::{CheckIn, MainCheckIn};
use sunnycloud_http_api::{ProbeTls, ProxyCheck, PublicUrlCheck};
use sunnycloud_identity::{
    GoogleDriveImportCheck, IdentityAccounts, IdentityConfig, IdentityDriveConnections,
    IdentityError, IdentityProvidersCheck, IdentitySetupCheck,
};
use sunnycloud_transfer::{IdleFlush, ReceiptJanitor, SessionReaper};
use sunnycloud_tree::TreeJanitor;

use super::base::{DatabaseReady, MigrationsReady, Shutdown};
use super::data_servers::DataServers;
use super::domain::{Admin, Feed, GoogleDriveImport, Identity, Quota, Sharing, Transfer, Tree};
use super::failed;
use super::media::{Media, MediaPlanning};
use super::storage::Blobstore;
use crate::command_config::ServeSettings;
use crate::context::{ContextBuilder, ServiceContext};
use crate::database_check::DatabaseCheck;
use crate::epoch_check::EpochCheck;
use crate::error::CliError;
use crate::janitor::{AuditRetentionJanitor, JanitorMetrics, Scheduled, Scheduler};
use crate::missing_blobs_check::MissingBlobsReport;
use crate::quota_drift_check::QuotaDriftCheck;

/// A list entry with the component that registered it (`"06"`, `"07a"`); the hook and cleanup ports carry no
/// name of their own.
pub struct Registered<T: ?Sized> {
    pub owner: &'static str,
    pub item: Arc<T>,
}

impl<T: ?Sized> Registered<T> {
    fn new(owner: &'static str, item: Arc<T>) -> Self {
        Registered { owner, item }
    }
}

pub(super) fn items<T: ?Sized>(list: &[Registered<T>]) -> Vec<Arc<T>> {
    list.iter().map(|entry| Arc::clone(&entry.item)).collect()
}

/// 06 first so links stop at once, 21 next so the person's lent computers are told to erase, 20 (v1.2 builds) before
/// 02 because vault roots reference 02's nodes, then 02, 03, 08, and 05, 07a last because the tree's batches still use
/// the feed and the quota row (07 §4). Given to 07's `DeletionPurger` and to 01's account creation.
pub struct AccountHooks(pub Vec<Registered<dyn AccountLifecycleHook>>);

/// The commit effects 03 adds to its own on every commit: 08's media effect, one instance for every account (it
/// reads the account from each published entry).
pub struct CommitEffects(pub Vec<Registered<dyn CommitEffect>>);

/// 02, then 08; given to 04's GC sweeper.
pub struct BlobCleanups(pub Vec<Registered<dyn BlobOwnerCleanup>>);

/// The janitors with their owners' intervals, in the order 03, 04, 02, 07, 01, 08, then 12's audit retention.
pub struct Janitors(pub Vec<Scheduled>);

/// What 07's health aggregation runs: 04, then 08.
pub struct HealthContributors(pub Vec<Arc<dyn HealthContributor>>);

/// The owners' doctor checks: the database, 04 (key, volume, retention), the missing-blobs report, the epoch
/// check, quota drift, 08, 01 (providers, setup), then 11 (public URL, proxy).
pub struct DoctorChecks(pub Vec<Arc<dyn DoctorCheck>>);

/// The `pre-flight` checks only, built from settings with no database: `doctor --pre-flight` runs before the
/// stack is up. Every check tagged `pre-flight` is listed here as well as in [`DoctorChecks`].
pub struct PreFlightChecks(pub Vec<Arc<dyn DoctorCheck>>);

/// 01's providers check; it holds no database, so `doctor --pre-flight` runs it too. Provider clients that cannot
/// be built for want of a CA are a `Fail` of the check itself, so the other checks still run (AZ-4417); only a
/// configuration problem fails the list, and doctor reports that as configuration findings.
fn providers_check(
    settings: &ServeSettings,
    clock: Arc<dyn Clock>,
) -> Result<Arc<dyn DoctorCheck>, CliError> {
    let check = IdentityProvidersCheck::new(clock, &IdentityConfig::from_settings(settings))
        .map_err(|error| match error {
            // A key that passed `sc_config` but not the provider build (an issuer that is no URL) is a
            // configuration problem, so doctor reports it as a finding instead of aborting.
            IdentityError::Config(problems) => CliError::Config(ConfigError::Invalid(problems)),
            other => failed("the providers check", other),
        })?;
    Ok(Arc::new(check))
}

/// 01's Google Drive import check (AZ-4722): whether the import is on, and the redirect URI Google must list.
fn google_drive_check(settings: &ServeSettings) -> Result<Arc<dyn DoctorCheck>, CliError> {
    let check =
        GoogleDriveImportCheck::new(&IdentityConfig::from_settings(settings)).map_err(|error| {
            match error {
                IdentityError::Config(problems) => CliError::Config(ConfigError::Invalid(problems)),
                other => failed("the Google Drive import check", other),
            }
        })?;
    Ok(Arc::new(check))
}

/// 11's two doctor checks, sharing one TLS client that trusts what the api container trusts. Building them never
/// fails: a TLS client that cannot be built (no CA in the container) is a `public_url` finding, so the other
/// checks still run. `doctor_probe_timeout` bounds each probe (AZ-4023).
fn http_checks(settings: &ServeSettings) -> [Arc<dyn DoctorCheck>; 2] {
    let tls = ProbeTls::new(Vec::new());
    let timeout = settings.doctor_probe_timeout.get();
    [
        Arc::new(PublicUrlCheck::new(
            settings.public_url.clone(),
            tls.clone(),
            timeout,
        )),
        Arc::new(ProxyCheck::new(
            settings.public_url.clone(),
            &settings.trusted_proxies,
            tls,
            timeout,
        )),
    ]
}

/// What `/readyz` runs: the database, then `scheduler_alive` (failing until [`start_scheduler`]).
pub struct ReadinessChecks(pub Vec<Arc<dyn ReadinessCheck>>);

pub(super) fn register(builder: ContextBuilder) -> ContextBuilder {
    builder
        .register::<AccountHooks, _, _>(|services| async move {
            let hooks = account_hooks(&services).await?;
            let identity = services.get::<Identity>().await?;
            identity
                .sign_in
                .register_hooks(items(&hooks))
                .map_err(|error| failed("the account hook list", error))?;
            // Teams are made with the same hooks as a person's account (ADR-022).
            identity
                .accounts
                .register_hooks(items(&hooks))
                .map_err(|error| failed("the account hook list of teams", error))?;
            Ok(Arc::new(AccountHooks(hooks)))
        })
        .register::<CommitEffects, _, _>(|services| async move {
            let planning = services.get::<MediaPlanning>().await?;
            let media = MediaEnqueueEffect::new(planning.queue.clone(), planning.planner);
            Ok(Arc::new(CommitEffects(vec![Registered::new(
                "08",
                Arc::new(media),
            )])))
        })
        .register::<BlobCleanups, _, _>(|services| async move {
            let tree = services.get::<Tree>().await?;
            let media = services.get::<Media>().await?;
            Ok(Arc::new(BlobCleanups(vec![
                Registered::new("02", tree.lifecycle.clone()),
                Registered::new("08", media.lifecycle.clone()),
            ])))
        })
        .register::<HealthContributors, _, _>(|services| async move {
            let blobs = services.get::<Blobstore>().await?;
            let media = services.get::<Media>().await?;
            let data_servers = services.get::<DataServers>().await?;
            Ok(Arc::new(HealthContributors(vec![
                Arc::new(BlobHealthContributor::new(blobs.health.clone())),
                media.health.clone(),
                data_servers.health.clone(),
            ])))
        })
        .register::<PreFlightChecks, _, _>(|services| async move {
            let settings = services.get::<ServeSettings>().await?;
            let clock = services.get::<dyn Clock>().await?;
            let config = BlobstoreConfig::from_settings(&settings);
            Ok(Arc::new(PreFlightChecks(vec![
                Arc::new(VolumeCheck::new(&config)),
                Arc::new(KeyDoctorCheck::without_database(config)),
                providers_check(&settings, clock)?,
            ])))
        })
        .register::<DatabaseCheck, _, _>(|services| async move {
            let settings = services.get::<ServeSettings>().await?;
            let clock = services.get::<dyn Clock>().await?;
            Ok(Arc::new(DatabaseCheck::new(
                DbConfig::from_settings(&settings),
                clock,
            )))
        })
        .register::<DoctorChecks, _, _>(|services| async move {
            let database = services.get::<DatabaseCheck>().await?;
            let accounts = services.get::<IdentityAccounts>().await?;
            let tree = services.get::<Tree>().await?;
            let transfer = services.get::<Transfer>().await?;
            let quota = services.get::<Quota>().await?;
            let settings = services.get::<ServeSettings>().await?;
            let clock = services.get::<dyn Clock>().await?;
            let db = Db::clone(&*services.get::<Db>().await?);
            let blobs = services.get::<Blobstore>().await?;
            let media = services.get::<Media>().await?;
            let feed = services.get::<Feed>().await?;
            let [public_url, proxy] = http_checks(&settings);
            Ok(Arc::new(DoctorChecks(vec![
                database,
                Arc::new(KeyDoctorCheck::new(blobs.config.clone(), db.clone())),
                Arc::new(VolumeCheck::new(&blobs.config)),
                Arc::new(RetentionCheck::new(&blobs.config)),
                Arc::new(MissingBlobsReport::new(
                    blobs.inventory.clone(),
                    tree.reader.clone(),
                    blobs.batch(),
                )),
                Arc::new(EpochCheck::new(
                    feed.epoch_admin.clone(),
                    blobs.inventory.clone(),
                )),
                Arc::new(QuotaDriftCheck::new(
                    accounts,
                    tree.reader.clone(),
                    transfer.service.clone(),
                    quota.admin.clone(),
                )),
                media.health.clone(),
                providers_check(&settings, Arc::clone(&clock))?,
                google_drive_check(&settings)?,
                Arc::new(IdentitySetupCheck::new(db, clock)),
                public_url,
                proxy,
            ])))
        })
        .register::<GcSweeper, _, _>(|services| async move {
            let db = Db::clone(&*services.get::<Db>().await?);
            let clock = services.get::<dyn Clock>().await?;
            let shutdown = services.get::<Shutdown>().await?;
            let blobs = services.get::<Blobstore>().await?;
            let cleanups = services.get::<BlobCleanups>().await?;
            GcSweeper::new(
                &blobs.config,
                db,
                clock,
                blobs.registry.clone(),
                items(&cleanups.0),
                shutdown.janitors.clone(),
            )
            .map(Arc::new)
            .map_err(|error| failed("the blob GC sweeper", error))
        })
        .register::<Janitors, _, _>(
            |services| async move { janitors(&services).await.map(Arc::new) },
        )
        .register::<Scheduler, _, _>(|services| async move {
            let clock = services.get::<dyn Clock>().await?;
            let metrics = services.get::<Metrics>().await?;
            let metrics = JanitorMetrics::new(&metrics)
                .map_err(|error| failed("the janitor metrics", error))?;
            Ok(Arc::new(Scheduler::new(clock, Arc::new(metrics))))
        })
        .register::<ReadinessChecks, _, _>(|services| async move {
            let database = services.get::<DatabaseReady>().await?;
            let migrations = services.get::<MigrationsReady>().await?;
            let scheduler = services.get::<Scheduler>().await?;
            Ok(Arc::new(ReadinessChecks(vec![
                database,
                migrations,
                scheduler.readiness(),
            ])))
        })
}

/// Starts the one scheduler with the janitor list; `serve` calls it after the late lists are registered.
pub async fn start_scheduler(services: &ServiceContext) -> Result<Arc<Scheduler>, CliError> {
    let janitors = services.get::<Janitors>().await?;
    let scheduler = services.get::<Scheduler>().await?;
    let jobs = janitors
        .0
        .iter()
        .map(|job| Scheduled {
            janitor: Arc::clone(&job.janitor),
            interval: job.interval,
        })
        .collect();
    scheduler
        .start(jobs)
        .map_err(|error| failed("the janitor scheduler", error))?;
    Ok(scheduler)
}

async fn account_hooks(
    services: &ServiceContext,
) -> Result<Vec<Registered<dyn AccountLifecycleHook>>, CliError> {
    let sharing = services.get::<Sharing>().await?;
    let tree = services.get::<Tree>().await?;
    let transfer = services.get::<Transfer>().await?;
    let media = services.get::<Media>().await?;
    let feed = services.get::<super::domain::Feed>().await?;
    let quota = services.get::<Quota>().await?;
    let data_servers = services.get::<DataServers>().await?;
    let mut hooks: Vec<Registered<dyn AccountLifecycleHook>> = vec![
        Registered::new("06", sharing.lifecycle.clone()),
        Registered::new("21", data_servers.lending.clone()),
    ];
    #[cfg(feature = "vault")]
    hooks.push(Registered::new(
        "20",
        services
            .get::<super::vault::Vault>()
            .await?
            .lifecycle
            .clone(),
    ));
    hooks.extend([
        Registered::new(
            "02",
            tree.lifecycle.clone() as Arc<dyn AccountLifecycleHook>,
        ),
        Registered::new("03", transfer.lifecycle.clone()),
        Registered::new("08", media.lifecycle.clone()),
        Registered::new("05", feed.lifecycle.clone()),
        Registered::new("07a", quota.admin.clone()),
    ]);
    Ok(hooks)
}

/// D14: the outside check-in is called every minute.
const CHECK_IN_INTERVAL: Duration = Duration::from_secs(60);

async fn janitors(services: &ServiceContext) -> Result<Janitors, CliError> {
    let settings = services.get::<ServeSettings>().await?;
    let db = Db::clone(&*services.get::<Db>().await?);
    let audit = AuditWriter::clone(&*services.get::<AuditWriter>().await?);
    let clock = services.get::<dyn Clock>().await?;
    let metrics = services.get::<Metrics>().await?;
    let transfer = services.get::<Transfer>().await?;
    let drive_import = services.get::<GoogleDriveImport>().await?;
    let blobs = services.get::<Blobstore>().await?;
    let tree = services.get::<Tree>().await?;
    let identity = services.get::<Identity>().await?;
    let admin = services.get::<Admin>().await?;
    let hooks = services.get::<AccountHooks>().await?;
    let planning = services.get::<MediaPlanning>().await?;
    let blob = |error: contracts::BlobError| failed("a blobstore janitor", error);

    let gc = services.get::<GcSweeper>().await?;
    let orphans =
        OrphanSweeper::new(&blobs.config, db.clone(), Arc::clone(&clock)).map_err(blob)?;
    let purger = DeletionPurger::new(
        identity.accounts.clone(),
        items(&hooks.0),
        admin.config.clone(),
        audit,
        db.clone(),
        Arc::clone(&clock),
    )
    .with_drive_grants(services.get::<IdentityDriveConnections>().await?)
    .with_metrics(&metrics)
    .map_err(|error| failed("the deletion purger metrics", error))?;
    let media = &planning.config;
    let every = |janitor: Arc<dyn Janitor>, interval: Duration| Scheduled { janitor, interval };
    let check_in_clock = Arc::clone(&clock);
    let mut list = vec![
        every(
            Arc::new(SessionReaper::new(transfer.service.clone())),
            transfer.config.session_reap_interval,
        ),
        every(
            Arc::new(ReceiptJanitor::new(transfer.service.clone())),
            transfer.config.receipt_janitor_interval,
        ),
        every(
            Arc::new(IdleFlush::new(transfer.service.clone())),
            transfer.config.checkpoint_interval,
        ),
        every(
            drive_import.job.clone(),
            transfer.config.google_drive_import_interval,
        ),
        every(gc, blobs.config.gc_interval),
        every(Arc::new(orphans), blobs.config.orphan_sweep_interval),
        every(
            Arc::new(ScrubJanitor::new(&blobs.config, blobs.scrubber.clone())),
            blobs.config.scrub_interval,
        ),
        every(
            Arc::new(TreeJanitor::purge(
                tree.maintenance.clone(),
                &tree.config,
                Arc::clone(&clock),
            )),
            tree.config.tree_maintenance_interval,
        ),
        every(
            Arc::new(TreeJanitor::cascade(
                tree.maintenance.clone(),
                &tree.config,
                Arc::clone(&clock),
            )),
            tree.config.tree_maintenance_interval,
        ),
        every(Arc::new(purger), admin.config.account_delete_interval),
        every(
            identity.maintenance.clone(),
            settings.identity_janitor_interval.get(),
        ),
        // Looks for who is due; how often a person is due is `sign_in_check_interval`.
        every(
            identity.sign_in_checks.clone(),
            settings.identity_janitor_interval.get(),
        ),
        every(
            Arc::new(JobReaper::new(
                db.clone(),
                Arc::clone(&clock),
                planning.queue.clone(),
                media,
            )),
            media.job_reap_interval,
        ),
        every(
            Arc::new(DerivedJanitor::new(db.clone(), clock, blobs.gc.clone())),
            media.derived_janitor_interval,
        ),
        every(
            Arc::new(AuditRetentionJanitor::new(
                db,
                settings.audit_retention.get(),
            )),
            settings.audit_retention_interval.get(),
        ),
        every(
            services
                .get::<DataServers>()
                .await?
                .lent_copy_janitor
                .clone(),
            settings.lent_copies_interval.get(),
        ),
    ];
    // D14: only with a check-in address (AC-2 of AZ-4521: the list is unchanged without one).
    if let Some(address) = &settings.check_in_url {
        let check_in = CheckIn::new(Some(address.expose().as_str()), Arc::clone(&check_in_clock))
            .map_err(|error| failed("the check-in", error))?;
        let data_servers = services.get::<DataServers>().await?;
        list.push(every(
            Arc::new(MainCheckIn::new(data_servers.board.clone(), check_in)),
            CHECK_IN_INTERVAL,
        ));
    }
    Ok(Janitors(list))
}
