//! The domain components behind their ports: 01 identity, 07a quota, 05 sync feed, 02 tree, 03 transfer,
//! 06 sharing and 07 admin. Each builder asks the context for the ports it consumes, so a component built by
//! several consumers is still built once.

use std::sync::Arc;

use contracts::{
    AccountDeletionService, AdminService, DriveAccess, DriveImportNotifier, EpochAdmin,
    ErasedNodesHook, FolderImport, InviteService, OperatorIdentityOps, SecretSealer, ThumbNotifier,
    TreeRestore,
};
use sc_audit::AuditWriter;
use sc_clock::Clock;
use sc_config::ConfigError;
use sc_db::Db;
use sc_observability::{Metrics, NoLabels};
use sc_ratelimit::AbuseLimiter;
use sunnycloud_admin::{
    AccountDeletionServiceImpl, AccountServiceImpl, AdminConfig, AdminServiceImpl,
};
use sunnycloud_blobstore::{
    BlobVolumeSpace, FileEpochMarker, MasterKeyring, PgSpaceLimits, SharedBlobSpace,
};
use sunnycloud_data_server::LentSharedSpace;
use sunnycloud_identity::{
    IdentityAccounts, IdentityAuthenticator, IdentityConfig, IdentityDeviceGrants,
    IdentityDriveConnections, IdentityInvites, IdentityMaintenance, IdentitySessions,
    IdentitySignIn, IdentitySignInChecks, MaxmindGeoLookup,
};
use sunnycloud_quota::{PgQuotaAdmin, PgQuotaLedger, QuotaConfig};
use sunnycloud_sharing::{
    MailConfig, PgShareGuard, PgShareLifecycle, PgShareService, PgUploadLinkGuard,
    PgUserShareService, ShareConfig, ShareMail, SmtpMailer,
};
use sunnycloud_sync_feed::{
    FeedConfig, InProcessDriveImportNotifier, InProcessNotifier, InProcessThumbNotifier,
    PgChangeFeed, PgEpochAdmin, PgFeedHorizon, PgFeedLifecycle, PgFeedReader, PgFeedStamp,
};
use sunnycloud_transfer::{
    DriveImportJob, PgDriveImport, PgFolderImport, PgLinkUploads, PgSharedUploads,
    PgTransferLifecycle, PgUploadLinkSessions, PgUploadService, TransferConfig, UploadPorts,
    google_drive_import,
};
use sunnycloud_tree::{
    PgSharedTree, PgTreeLifecycle, PgTreeMaintenance, PgTreeReader, PgTreeRestore, PgTreeService,
    TreeConfig,
};

use super::base::Shutdown;
use super::failed;
use super::lists::{CommitEffects, HealthContributors, items};
use super::media::MediaPlanning;
use super::storage::Blobstore;
use crate::command_config::ServeSettings;
use crate::context::{ContextBuilder, ServiceContext};
use crate::error::CliError;

pub struct Identity {
    pub config: IdentityConfig,
    pub accounts: Arc<IdentityAccounts>,
    pub authenticator: Arc<IdentityAuthenticator>,
    pub sign_in: Arc<IdentitySignIn>,
    pub sessions: Arc<IdentitySessions>,
    pub device_grants: Arc<IdentityDeviceGrants>,
    pub invites: Arc<IdentityInvites>,
    pub maintenance: Arc<IdentityMaintenance>,
    pub sign_in_checks: Arc<IdentitySignInChecks>,
}

pub struct Quota {
    pub ledger: Arc<PgQuotaLedger>,
    pub admin: Arc<PgQuotaAdmin>,
}

pub struct Feed {
    pub notifier: Arc<InProcessNotifier>,
    pub stamp: Arc<PgFeedStamp>,
    pub horizon: Arc<PgFeedHorizon>,
    pub change_feed: Arc<PgChangeFeed>,
    pub lifecycle: Arc<PgFeedLifecycle>,
    pub epoch_admin: Arc<PgEpochAdmin>,
}

pub struct Tree {
    pub config: TreeConfig,
    pub service: Arc<PgTreeService>,
    pub reader: Arc<PgTreeReader>,
    pub maintenance: Arc<PgTreeMaintenance>,
    pub restore: Arc<PgTreeRestore>,
    pub lifecycle: Arc<PgTreeLifecycle>,
}

pub struct Transfer {
    pub config: TransferConfig,
    pub service: Arc<PgUploadService>,
    pub lifecycle: Arc<PgTransferLifecycle>,
}

/// The Google Drive import (AZ-4723): the service 11 serves and the job on the janitor list.
pub struct GoogleDriveImport {
    pub service: Arc<PgDriveImport>,
    pub job: Arc<DriveImportJob>,
}

pub struct Sharing {
    pub service: Arc<PgShareService>,
    pub users: Arc<PgUserShareService>,
    pub shared_tree: Arc<PgSharedTree>,
    pub shared_uploads: Arc<PgSharedUploads>,
    pub link_uploads: Arc<PgLinkUploads>,
    pub lifecycle: Arc<PgShareLifecycle>,
}

pub struct Admin {
    pub config: AdminConfig,
    pub accounts: Arc<AccountServiceImpl>,
    pub deletion: Arc<AccountDeletionServiceImpl>,
    pub admin: Arc<AdminServiceImpl>,
}

/// The pieces every builder below reads.
struct Base {
    settings: Arc<ServeSettings>,
    db: Db,
    audit: AuditWriter,
    clock: Arc<dyn Clock>,
}

impl Base {
    async fn get(services: &ServiceContext) -> Result<Base, CliError> {
        Ok(Base {
            settings: services.get::<ServeSettings>().await?,
            db: Db::clone(&*services.get::<Db>().await?),
            audit: AuditWriter::clone(&*services.get::<AuditWriter>().await?),
            clock: services.get::<dyn Clock>().await?,
        })
    }
}

pub(super) fn register(builder: ContextBuilder) -> ContextBuilder {
    builder
        .register::<Identity, _, _>(
            |services| async move { identity(&services).await.map(Arc::new) },
        )
        // Its own builder, so the components that only read accounts, and `doctor`, build no sign-in service
        // (whose provider clients need a CA): with none loadable, full `doctor` still lists every check.
        .register::<IdentityAccounts, _, _>(|services| async move {
            let db = Db::clone(&*services.get::<Db>().await?);
            let clock = services.get::<dyn Clock>().await?;
            Ok(Arc::new(IdentityAccounts::new(db, clock)))
        })
        .register::<Quota, _, _>(|services| async move {
            let base = Base::get(&services).await?;
            let config = QuotaConfig::from_settings(&base.settings);
            // Not from `Blobstore`: a command that reads quotas needs no key ring.
            let main = SharedBlobSpace(services.get::<BlobVolumeSpace>().await?);
            let space = LentSharedSpace::new(
                base.db.clone(),
                services.get::<dyn Clock>().await?,
                services.get::<PgEpochAdmin>().await?,
                Arc::new(main),
            );
            Ok(Arc::new(Quota {
                ledger: Arc::new(PgQuotaLedger::new(config)),
                admin: Arc::new(
                    PgQuotaAdmin::new(base.db, config).with_shared_space(Arc::new(space)),
                ),
            }))
        })
        // The one wake of previews: 08 announces into it, 11's realtime sockets subscribe to it.
        .register::<dyn ThumbNotifier, _, _>(|_services| async move {
            let notifier: Arc<dyn ThumbNotifier> = InProcessThumbNotifier::new();
            Ok(notifier)
        })
        // The one wake of the Google Drive import's progress: 03 announces, 11's sockets subscribe (AZ-4725).
        .register::<dyn DriveImportNotifier, _, _>(|_services| async move {
            let notifier: Arc<dyn DriveImportNotifier> = InProcessDriveImportNotifier::new();
            Ok(notifier)
        })
        .register::<PgEpochAdmin, _, _>(|services| async move {
            let db = Db::clone(&*services.get::<Db>().await?);
            let marker = services.get::<FileEpochMarker>().await?;
            Ok(Arc::new(PgEpochAdmin::new(db, marker)))
        })
        .register::<dyn AdminService, _, _>(|services| async move {
            let admin: Arc<dyn AdminService> = services.get::<Admin>().await?.admin.clone();
            Ok(admin)
        })
        .register::<dyn AccountDeletionService, _, _>(|services| async move {
            let deletion: Arc<dyn AccountDeletionService> =
                services.get::<Admin>().await?.deletion.clone();
            Ok(deletion)
        })
        // Its own builder, so only `serve` builds it: it seals the Google token with 04's keyring, which `serve`
        // loads and verifies before it serves (AZ-4722).
        .register::<IdentityDriveConnections, _, _>(|services| async move {
            let base = Base::get(&services).await?;
            let config = IdentityConfig::from_settings(&base.settings);
            let sealer: Arc<dyn SecretSealer> = services.get::<MasterKeyring>().await?;
            let drive =
                IdentityDriveConnections::new(base.db, base.clock, &config, sealer, base.audit)
                    .map_err(|error| failed("the Google Drive connection", error))?;
            Ok(Arc::new(drive))
        })
        // Its own builder, so the operator commands of 01 build no sign-in service (which needs a provider).
        .register::<IdentityInvites, _, _>(|services| async move {
            let base = Base::get(&services).await?;
            let config = IdentityConfig::from_settings(&base.settings);
            Ok(Arc::new(IdentityInvites::new(
                base.db, base.clock, &config, base.audit,
            )))
        })
        .register::<dyn OperatorIdentityOps, _, _>(|services| async move {
            let ops: Arc<dyn OperatorIdentityOps> = services.get::<IdentityInvites>().await?;
            Ok(ops)
        })
        .register::<dyn InviteService, _, _>(|services| async move {
            let invites: Arc<dyn InviteService> = services.get::<IdentityInvites>().await?;
            Ok(invites)
        })
        .register::<dyn EpochAdmin, _, _>(|services| async move {
            let admin: Arc<dyn EpochAdmin> = services.get::<PgEpochAdmin>().await?;
            Ok(admin)
        })
        .register::<Feed, _, _>(|services| async move { feed(&services).await.map(Arc::new) })
        .register::<Tree, _, _>(|services| async move { tree(&services).await.map(Arc::new) })
        .register::<dyn TreeRestore, _, _>(|services| async move {
            let restore: Arc<dyn TreeRestore> = services.get::<Tree>().await?.restore.clone();
            Ok(restore)
        })
        .register::<Transfer, _, _>(
            |services| async move { transfer(&services).await.map(Arc::new) },
        )
        // The folder import (AZ-4718): 03's uploads and commits, with the tree's folders and the space view; `admin
        // import` reads a server folder through it, the Google Drive import its Drive.
        .register::<PgFolderImport, _, _>(|services| async move {
            let base = Base::get(&services).await?;
            let tree = services.get::<Tree>().await?;
            let transfer = services.get::<Transfer>().await?;
            let quota = services.get::<Quota>().await?;
            Ok(Arc::new(PgFolderImport::new(
                transfer.service.clone(),
                tree.reader.clone(),
                tree.service.clone(),
                quota.admin.clone(),
                base.clock,
            )))
        })
        .register::<dyn FolderImport, _, _>(|services| async move {
            let import: Arc<dyn FolderImport> = services.get::<PgFolderImport>().await?;
            Ok(import)
        })
        // After 01's Drive connection, whose tokens it asks for, so only `serve` builds it too (AZ-4723).
        .register::<GoogleDriveImport, _, _>(|services| async move {
            let transfer = services.get::<Transfer>().await?;
            let folders = services.get::<PgFolderImport>().await?;
            let access: Arc<dyn DriveAccess> = services.get::<IdentityDriveConnections>().await?;
            let progress = services.get::<dyn DriveImportNotifier>().await?;
            let (service, job) = google_drive_import(folders, access, progress, &transfer.config)
                .map_err(|error| failed("the Google Drive import", error))?;
            Ok(Arc::new(GoogleDriveImport {
                service: Arc::new(service),
                job: Arc::new(job),
            }))
        })
        .register::<Sharing, _, _>(|services| async move {
            let base = Base::get(&services).await?;
            let tree = services.get::<Tree>().await?;
            let transfer = services.get::<Transfer>().await?;
            let limiter = services.get::<AbuseLimiter>().await?;
            let config = ShareConfig::from_settings(&base.settings);
            let accounts = services.get::<IdentityAccounts>().await?;
            let shared_tree = Arc::new(PgSharedTree::new(
                tree.reader.clone(),
                tree.service.clone(),
                Arc::new(PgShareGuard),
            ));
            let shared_uploads = PgSharedUploads::new(
                transfer.service.clone(),
                shared_tree.clone(),
                Arc::new(PgShareGuard),
            );
            let users = PgUserShareService::new(
                base.db.clone(),
                Arc::clone(&base.clock),
                accounts.clone(),
                accounts,
                tree.reader.clone(),
                shared_tree.clone(),
                base.audit.clone(),
            )
            .with_mail(share_mail(&base.settings, &limiter)?);
            let link_uploads = PgLinkUploads::new(
                transfer.service.clone(),
                Arc::new(PgUploadLinkGuard::new(
                    Arc::clone(&base.clock),
                    base.audit.clone(),
                )),
            );
            let service = PgShareService::new(
                base.db.clone(),
                base.clock,
                tree.reader.clone(),
                base.audit,
                limiter,
                Arc::new(PgUploadLinkSessions),
                &config,
            )
            .map_err(|problem| CliError::Config(ConfigError::Invalid(vec![problem])))?;
            Ok(Arc::new(Sharing {
                service: Arc::new(service),
                users: Arc::new(users),
                shared_tree,
                shared_uploads: Arc::new(shared_uploads),
                link_uploads: Arc::new(link_uploads),
                lifecycle: Arc::new(PgShareLifecycle::new(base.db)),
            }))
        })
        .register::<Admin, _, _>(|services| async move { admin(&services).await.map(Arc::new) })
}

/// The mail account of the settings `smtp_*`, or `None` while they are unset (AZ-4758).
fn share_mail(
    settings: &ServeSettings,
    limiter: &Arc<AbuseLimiter>,
) -> Result<Option<ShareMail>, CliError> {
    let config = MailConfig::from_settings(settings)
        .map_err(|problems| CliError::Config(ConfigError::Invalid(problems)))?;
    let Some(config) = config else {
        return Ok(None);
    };
    let mailer = SmtpMailer::new(&config).map_err(|error| failed("the mail account", error))?;
    Ok(Some(ShareMail::new(
        Arc::new(mailer),
        Arc::clone(limiter),
        &settings.public_url,
    )))
}

async fn identity(services: &ServiceContext) -> Result<Identity, CliError> {
    let Base {
        settings,
        db,
        audit,
        clock,
    } = Base::get(services).await?;
    let limiter = services.get::<AbuseLimiter>().await?;
    let config = IdentityConfig::from_settings(&settings);
    let geo = Arc::new(MaxmindGeoLookup::open(config.geoip_db_path.as_deref()));
    let sealer: Arc<dyn SecretSealer> = services.get::<MasterKeyring>().await?;
    let sign_in_checks = IdentitySignInChecks::new(
        db.clone(),
        Arc::clone(&clock),
        &config,
        Arc::clone(&sealer),
        audit.clone(),
    )
    .map_err(|error| failed("the sign-in checks", error))?;
    let sign_in = IdentitySignIn::new(
        db.clone(),
        Arc::clone(&clock),
        &config,
        audit.clone(),
        Arc::clone(&limiter),
    )
    .map_err(|error| failed("the identity sign-in service", error))?
    .with_sign_in_checks(&config, sealer);
    Ok(Identity {
        accounts: services.get::<IdentityAccounts>().await?,
        authenticator: Arc::new(IdentityAuthenticator::new(
            db.clone(),
            Arc::clone(&clock),
            &config,
        )),
        sign_in: Arc::new(sign_in),
        sessions: Arc::new(IdentitySessions::new(
            db.clone(),
            Arc::clone(&clock),
            &config,
            audit.clone(),
        )),
        device_grants: Arc::new(IdentityDeviceGrants::new(
            db.clone(),
            Arc::clone(&clock),
            geo,
            &config,
            limiter,
            audit.clone(),
        )),
        invites: services.get::<IdentityInvites>().await?,
        maintenance: Arc::new(IdentityMaintenance::new(db)),
        sign_in_checks: Arc::new(sign_in_checks),
        config,
    })
}

async fn feed(services: &ServiceContext) -> Result<Feed, CliError> {
    let base = Base::get(services).await?;
    let blobs = services.get::<Blobstore>().await?;
    let metrics = services.get::<Metrics>().await?;
    let shutdown = services.get::<Shutdown>().await?;
    let config = FeedConfig::from_settings(&base.settings);
    let counter = |name| {
        metrics
            .counter::<NoLabels>(name)
            .map(Arc::new)
            .map_err(|error| failed("the feed metrics", error))
    };
    let notifier = InProcessNotifier::new();
    let change_feed = PgChangeFeed::new(
        PgFeedReader::new(base.db.clone(), &config),
        Arc::clone(&notifier),
        Arc::clone(&base.clock),
        shutdown.feed.clone(),
        counter("feed_missed_wake_total")?,
        counter("feed_resync_required_total")?,
        &config,
    );
    Ok(Feed {
        notifier,
        stamp: Arc::new(PgFeedStamp),
        horizon: Arc::new(PgFeedHorizon),
        change_feed: Arc::new(change_feed),
        lifecycle: Arc::new(PgFeedLifecycle::new(
            base.db,
            base.clock,
            blobs.epoch_marker.clone(),
        )),
        epoch_admin: services.get::<PgEpochAdmin>().await?,
    })
}

async fn tree(services: &ServiceContext) -> Result<Tree, CliError> {
    let base = Base::get(services).await?;
    let accounts = services.get::<IdentityAccounts>().await?;
    let quota = services.get::<Quota>().await?;
    let blobs = services.get::<Blobstore>().await?;
    let feed = services.get::<Feed>().await?;
    let media = services.get::<MediaPlanning>().await?;
    let config = TreeConfig::from_settings(&base.settings);
    let service = Arc::new(PgTreeService::new(
        base.db.clone(),
        accounts,
        quota.ledger.clone(),
        blobs.gc.clone(),
        feed.stamp.clone(),
        feed.notifier.clone(),
        Arc::clone(&base.clock),
    ));
    let reader =
        PgTreeReader::new(base.db.clone(), &config).with_thumbnails(media.thumbnails.clone());
    Ok(Tree {
        reader: Arc::new(reader),
        maintenance: Arc::new(PgTreeMaintenance::new(
            base.db.clone(),
            blobs.gc.clone(),
            quota.ledger.clone(),
            feed.horizon.clone(),
            &config,
        )),
        restore: Arc::new(
            PgTreeRestore::new(
                Arc::clone(&service),
                blobs.registry.clone(),
                blobs.config.retention,
                Arc::new(PgShareGuard),
            )
            .with_erase_hooks(erase_hooks(&base.db)),
        ),
        lifecycle: Arc::new(PgTreeLifecycle::new(base.db, blobs.gc.clone(), base.clock)),
        service,
        config,
    })
}

async fn transfer(services: &ServiceContext) -> Result<Transfer, CliError> {
    let base = Base::get(services).await?;
    let accounts = services.get::<IdentityAccounts>().await?;
    let quota = services.get::<Quota>().await?;
    let blobs = services.get::<Blobstore>().await?;
    let tree = services.get::<Tree>().await?;
    let metrics = services.get::<Metrics>().await?;
    let effects = services.get::<CommitEffects>().await?;
    let config = TransferConfig::from_settings(&base.settings);
    let ports = UploadPorts {
        guard: accounts,
        tree: tree.reader.clone(),
        commit: tree.service.clone(),
        reader: blobs.reader.clone(),
        commit_effects: items(&effects.0),
        quota: quota.ledger.clone(),
        quota_admin: quota.admin.clone(),
        writer: blobs.writer.clone(),
        registry: blobs.registry.clone(),
        catalog: blobs.catalog.clone(),
    };
    let service = PgUploadService::new(base.db, config.clone(), ports, base.clock)
        .with_metrics(&metrics)
        .map_err(|error| failed("the upload metrics", error))?;
    let service = Arc::new(service);
    Ok(Transfer {
        lifecycle: Arc::new(PgTransferLifecycle::new(
            Arc::clone(&service),
            blobs.gc.clone(),
        )),
        service,
        config,
    })
}

async fn admin(services: &ServiceContext) -> Result<Admin, CliError> {
    let base = Base::get(services).await?;
    let accounts = services.get::<IdentityAccounts>().await?;
    let quota = services.get::<Quota>().await?;
    let tree = services.get::<Tree>().await?;
    let health = services.get::<HealthContributors>().await?;
    let config = AdminConfig::from_settings(&base.settings);
    Ok(Admin {
        accounts: Arc::new(AccountServiceImpl::new(
            accounts.clone(),
            quota.admin.clone(),
            tree.reader.clone(),
            base.settings.audit_retention.get(),
        )),
        deletion: Arc::new(AccountDeletionServiceImpl::new(
            accounts.clone(),
            config.clone(),
            base.audit.clone(),
            base.db.clone(),
            base.clock,
        )),
        admin: Arc::new(AdminServiceImpl::new(
            accounts.clone(),
            quota.admin.clone(),
            services.get::<PgSpaceLimits>().await?,
            health.0.clone(),
            config.clone(),
            base.audit,
            base.db,
        )),
        config,
    })
}

/// What 06 and 20 keep on a node the user erases from the trash. Built from the database alone, so the tree does not
/// wait for the sharing and vault services that depend on it.
fn erase_hooks(db: &Db) -> Vec<Arc<dyn ErasedNodesHook>> {
    let hooks: Vec<Arc<dyn ErasedNodesHook>> = vec![Arc::new(PgShareLifecycle::new(db.clone()))];
    #[cfg(feature = "vault")]
    let hooks = {
        let mut hooks = hooks;
        hooks.push(Arc::new(sunnycloud_vault_service::PgVaultLifecycle::new(
            db.clone(),
        )));
        hooks
    };
    hooks
}
