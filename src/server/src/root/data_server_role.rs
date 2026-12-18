//! 21 on a data server (ADR-019, AZ-4521): the parts of `sunnycloud data-server ...`, built from the data server
//! keys and 04's blob volume keys only (no main database, no master key file). Nothing connects while it is built:
//! the replica is a pool that connects on first use, once the standby runs.

use std::path::PathBuf;
use std::sync::Arc;

use contracts::{KeyringTransfer, StoredBlobs};
use sc_audit::AuditWriter;
use sc_clock::Clock;
use sc_config::Secret;
use sc_config::Settings;
use sc_db::{Db, DbConfig};
use sunnycloud_blobstore::{BlobstoreConfig, FileStoredBlobs, MasterKeyring, OrphanSweeper};
use sunnycloud_data_server::{
    CopyEngine, CopyPorts, DATABASE, DataServerConfig, DataServerCredentials, DataServerRole,
    DatedCopyKeeper, DatedCopyPorts, DatedCopySettings, KeyBundleReceiver, LagWatch, MainLink,
    PgDatedCopies, PgStandby, RemovalKeeper, RemovalPorts, ReplicationTunnelClient, RoleParts,
    RoleSettings, StandbyKeeper, StandbyPorts, StatusBook, StatusSettings, StoredSpace,
};
use uuid::Uuid;

use super::failed;
use crate::build_info;
use crate::command_config::ServeSettings;
use crate::context::{ContextBuilder, ServiceContext};
use crate::error::CliError;
use crate::exit::Exit;

/// What a data server builds before it knows its enrolment: the configuration, the credentials and the link.
pub struct DataServerMachine {
    pub config: DataServerConfig,
    pub credentials: Arc<DataServerCredentials>,
    pub link: Arc<MainLink>,
    blobs: BlobstoreConfig,
    keyring: Arc<MasterKeyring>,
    replica: Db,
    clock: Arc<dyn Clock>,
}

pub(super) fn register(builder: ContextBuilder) -> ContextBuilder {
    builder.register::<DataServerMachine, _, _>(|services| async move {
        machine(&services).await.map(Arc::new)
    })
}

async fn machine(services: &ServiceContext) -> Result<DataServerMachine, CliError> {
    let settings = services.get::<ServeSettings>().await?;
    let clock = services.get::<dyn Clock>().await?;
    DataServerMachine::from_settings(&settings, clock)
}

/// The parts that run PostgreSQL's own programs (D26): the standby, the dated copies, and the replica they serve.
pub struct LocalDatabase {
    pub standby: Arc<dyn StandbyPorts>,
    pub dated: Arc<dyn DatedCopyPorts>,
    /// The read-only copy of the main database the steps read.
    pub replica: Db,
}

impl DataServerMachine {
    /// Built from the data server keys and 04's volume keys; nothing connects.
    pub fn from_settings(settings: &Settings, clock: Arc<dyn Clock>) -> Result<Self, CliError> {
        let config = DataServerConfig::from_settings(settings);
        let blobs = BlobstoreConfig::from_settings(settings);
        let replica = Db::replica(&DbConfig {
            db_api_url: Secret::new(config.replica_url()),
            ..DbConfig::from_settings(settings)
        })
        .map_err(|error| failed("the database copy's pool", error))?;
        // The keyring's database and audit writer serve only operator paths a data server never takes.
        let keyring = Arc::new(MasterKeyring::with_key_folder(
            blobs.clone(),
            config.key_folder(),
            replica.clone(),
            AuditWriter::new(replica.clone(), Arc::clone(&clock)),
        ));
        let transfer: Arc<dyn KeyringTransfer> = keyring.clone();
        let credentials = Arc::new(DataServerCredentials::new(
            config.credentials_folder(),
            transfer,
        ));
        let link = MainLink::new(config.main_url(), credentials.clone(), Arc::clone(&clock))
            .map_err(|error| failed("the link to the main server", error))?;
        Ok(DataServerMachine {
            config,
            credentials,
            link: Arc::new(link),
            blobs,
            keyring,
            replica,
            clock,
        })
    }

    /// The role of enrolment `id`, with its standby and dated copies run by PostgreSQL's programs.
    pub async fn role(&self, id: Uuid) -> Result<DataServerRole, CliError> {
        let state_folder = self.config.state_root().join(id.to_string());
        let local = LocalDatabase {
            standby: Arc::new(PgStandby::new(self.config.standby(&state_folder))),
            dated: Arc::new(PgDatedCopies::new(
                self.config.pg_bin.clone(),
                self.config.run_dir(),
                DATABASE.to_owned(),
                self.config.dated_folder(),
            )),
            replica: self.replica.clone(),
        };
        self.role_with(id, local).await
    }

    /// The role of enrolment `id` over `local`; [`DataServerMachine::role`] gives the production one.
    pub async fn role_with(
        &self,
        id: Uuid,
        local: LocalDatabase,
    ) -> Result<DataServerRole, CliError> {
        let config = &self.config;
        let clock = &self.clock;
        let secret = self
            .credentials
            .secret()
            .await
            .map_err(|error| failed("the data server's key pair", error))?
            .ok_or_else(|| CliError::Operator {
                code: "not_enrolled",
                detail: "this data server's key pair is missing; run its setup again with a new join code"
                    .to_owned(),
                exit: Exit::Failed,
            })?;
        let transfer: Arc<dyn KeyringTransfer> = self.keyring.clone();
        let receiver = KeyBundleReceiver::new(id, secret, transfer, &config.state_root());
        let stored: Arc<dyn StoredBlobs> = Arc::new(
            FileStoredBlobs::new(&self.blobs, Arc::clone(&self.keyring))
                .map_err(|error| failed("the data server's volume", error))?,
        );
        let space = Arc::new(StoredSpace(Arc::clone(&stored)));
        let lag = Arc::new(LagWatch::new(Arc::clone(clock), config.lag_limit()));
        let postgres = local.standby;
        let standby = StandbyKeeper::new(
            Arc::clone(&postgres),
            lag.clone(),
            Arc::clone(clock),
            config.quiet_limit(),
        );
        let engine = CopyEngine::new(
            id,
            &config.staging_root(),
            &config.book_root(),
            CopyPorts {
                link: self.link.clone(),
                stored: Arc::clone(&stored),
                replica: local.replica.clone(),
                space: space.clone(),
                clock: Arc::clone(clock),
            },
            config.copy(),
        );
        let removal = RemovalKeeper::new(
            id,
            &config.book_root(),
            RemovalPorts {
                stored,
                replica: local.replica.clone(),
                lag: lag.clone(),
                main_clock: self.link.clone(),
                clock: Arc::clone(clock),
            },
            config.removal(),
        )
        .map_err(|error| failed("the removal keeper", error))?;
        let dated_settings = DatedCopySettings::for_delay(config.removal_delay);
        dated_settings
            .check(config.removal_delay)
            .map_err(|error| failed("the dated database copies", error))?;
        let dated = DatedCopyKeeper::new(local.dated, Arc::clone(clock), dated_settings);
        let tunnel = ReplicationTunnelClient::new(config.main_url(), self.credentials.clone())
            .map_err(|error| failed("the replication tunnel", error))?;
        let check_in = sunnycloud_data_server::CheckIn::new(
            config
                .check_in_url
                .as_ref()
                .map(|url| url.expose().as_str()),
            Arc::clone(clock),
        )
        .map_err(|error| failed("the check-in", error))?;
        let stage_sweeper =
            OrphanSweeper::new(&self.blobs, local.replica.clone(), Arc::clone(clock))
                .map_err(|error| failed("the stale stage sweep", error))?
                .stages_only();
        Ok(DataServerRole::new(RoleParts {
            id,
            link: self.link.clone(),
            receiver,
            keyring: self.keyring.clone(),
            engine,
            removal,
            dated,
            standby,
            postgres,
            lag,
            tunnel: Arc::new(tunnel),
            space,
            stage_sweeper: Arc::new(stage_sweeper),
            book: StatusBook::new(id, StatusSettings::default(), clock.now_utc()),
            check_in,
            clock: Arc::clone(clock),
            release: build_info::VERSION.to_owned(),
            settings: RoleSettings {
                stage_sweep: self.blobs.orphan_sweep_interval,
                ..config.role()
            },
        }))
    }

    /// The folders cleared of other enrolments after a join.
    pub fn enrolment_roots(&self) -> [PathBuf; 3] {
        self.config.enrolment_roots()
    }
}
