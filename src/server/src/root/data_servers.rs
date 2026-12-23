//! 21 on the main server (ADR-019, AZ-4521): enrolment, its authenticator, key delivery, the copy source, the repair
//! intake and the status board, built on every main server with or without a data server (AC-22: the admin's Data
//! servers tab and the join exchange work before the first one exists, and nothing runs until one is added).

use std::sync::Arc;

use sc_audit::AuditWriter;
use sc_clock::Clock;
use sc_db::Db;
use sc_observability::Metrics;
use sunnycloud_blobstore::{BlobVolumeSpace, FileStoredBlobs};
use sunnycloud_data_server::{
    DataServerHealth, DatabaseCertificates, EnrolmentMetrics, EnrolmentPorts, LendingMetrics,
    LentCopyJanitor, LentReadingHub, MainAuthenticator, MainCopySource, MainEnrolment,
    MainKeyDelivery, MainLending, MainLentCopies, MainLentReader, MainMachineAuthenticator,
    MainRepairIntake, MainReplication, MainStatusBoard,
};
use sunnycloud_http_api::DataServerServices;
use sunnycloud_sync_feed::PgEpochAdmin;

use super::failed;
use super::storage::Blobstore;
use crate::build_info;
use crate::command_config::ServeSettings;
use crate::context::{ContextBuilder, ServiceContext};
use crate::error::CliError;

pub struct DataServers {
    pub enrolment: Arc<MainEnrolment>,
    pub authenticator: Arc<MainAuthenticator>,
    pub key_delivery: Arc<MainKeyDelivery>,
    pub copy_source: Arc<MainCopySource>,
    pub repair_intake: Arc<MainRepairIntake>,
    pub lent_repair_intake: Arc<MainRepairIntake>,
    pub board: Arc<MainStatusBoard>,
    pub health: Arc<DataServerHealth>,
    /// Computers of family members that lend disk space (AZ-4739), and the account hook that sets who may lend.
    pub lending: Arc<MainLending>,
    pub machine_authenticator: Arc<MainMachineAuthenticator>,
    pub lent_copies: Arc<MainLentCopies>,
    pub lent_copy_janitor: Arc<LentCopyJanitor>,
    pub lent_channels: Arc<LentReadingHub>,
    /// The replication logins and slots; `serve` sweeps what a failed removal left at each start.
    pub replication: Arc<MainReplication>,
    /// `host:port` of the API's database, from `db_api_url`; empty when the URL names none (a socket path), so a
    /// replication tunnel then fails to connect and says so, and nothing else changes.
    pub database_address: String,
}

impl DataServers {
    /// What 11 receives for the data server routes.
    pub fn services(&self) -> DataServerServices {
        DataServerServices {
            enrolment: self.enrolment.clone(),
            authenticator: self.authenticator.clone(),
            key_delivery: self.key_delivery.clone(),
            copy_source: self.copy_source.clone(),
            repair_intake: self.repair_intake.clone(),
            status_board: self.board.clone(),
            database_address: self.database_address.clone(),
            release: build_info::VERSION.to_owned(),
        }
    }
}

pub(super) fn register(builder: ContextBuilder) -> ContextBuilder {
    builder
        .register::<DataServers, _, _>(|services| async move {
            data_servers(&services).await.map(Arc::new)
        })
        // Its own builder: 04's reader asks over the connections 11 puts in.
        .register::<LentReadingHub, _, _>(|_services| async move { Ok(Arc::default()) })
        .register::<MainLentReader, _, _>(|services| async move {
            let db = Db::clone(&*services.get::<Db>().await?);
            let epoch = services.get::<PgEpochAdmin>().await?;
            let hub = services.get::<LentReadingHub>().await?;
            Ok(Arc::new(MainLentReader::new(db, epoch, hub)))
        })
}

async fn data_servers(services: &ServiceContext) -> Result<DataServers, CliError> {
    let settings = services.get::<ServeSettings>().await?;
    let db = Db::clone(&*services.get::<Db>().await?);
    let audit = AuditWriter::clone(&*services.get::<AuditWriter>().await?);
    let clock = services.get::<dyn Clock>().await?;
    let metrics = services.get::<Metrics>().await?;
    let epoch = services.get::<PgEpochAdmin>().await?;
    let blobs = services.get::<Blobstore>().await?;
    let stored = FileStoredBlobs::new(&blobs.config, Arc::clone(&blobs.keyring))
        .map_err(|error| failed("the data server stored-file port", error))?
        .with_unavailable_marks(db.clone())
        .with_lent(services.get::<MainLentReader>().await?);
    let stored = Arc::new(stored);
    let replication = Arc::new(MainReplication::new(db.clone()));
    let enrolment_metrics = EnrolmentMetrics::register(&metrics)
        .map_err(|error| failed("the data server metrics", error))?;
    let lending_metrics = LendingMetrics::register(&metrics)
        .map_err(|error| failed("the storage machine metrics", error))?;
    let certificates = settings
        .db_certificate_folder
        .as_deref()
        .map(str::trim)
        .filter(|folder| !folder.is_empty())
        .map_or_else(DatabaseCertificates::none, |folder| {
            DatabaseCertificates::in_folder(folder.into())
        });
    let board = Arc::new(MainStatusBoard::new(
        db.clone(),
        Arc::clone(&clock),
        build_info::VERSION.to_owned(),
        settings.data_server_contact_limit.get(),
    ));
    let repair_intake = MainRepairIntake::new(
        db.clone(),
        stored.clone(),
        audit.clone(),
        settings.data_server_repair_root.as_ref(),
    );
    let moved = Arc::new(stored.moved_files(db.clone(), services.get::<BlobVolumeSpace>().await?));
    Ok(DataServers {
        lent_repair_intake: Arc::new(repair_intake.for_lent(stored.clone(), moved.clone())),
        repair_intake: Arc::new(repair_intake),
        lending: Arc::new(MainLending::new(
            db.clone(),
            audit.clone(),
            Arc::clone(&clock),
            epoch.clone(),
            Arc::new(lending_metrics),
        )),
        lent_copies: Arc::new(MainLentCopies::new(
            db.clone(),
            Arc::clone(&clock),
            epoch.clone(),
            (stored.clone(), moved.clone()),
            audit.clone(),
        )),
        lent_channels: services.get::<LentReadingHub>().await?,
        lent_copy_janitor: Arc::new(LentCopyJanitor::new(
            db.clone(),
            Arc::clone(&clock),
            epoch.clone(),
            stored.clone(),
            moved,
        )),
        machine_authenticator: Arc::new(MainMachineAuthenticator::new(
            db.clone(),
            Arc::clone(&clock),
            epoch.clone(),
        )),
        enrolment: Arc::new(MainEnrolment::new(
            db.clone(),
            audit.clone(),
            Arc::clone(&clock),
            EnrolmentPorts {
                transfer: blobs.keyring.clone(),
                replication: replication.clone(),
                epoch: epoch.clone(),
                metrics: Arc::new(enrolment_metrics),
                join_code_ttl: settings.join_code_ttl.get(),
            },
        )),
        authenticator: Arc::new(MainAuthenticator::new(
            db.clone(),
            Arc::clone(&clock),
            epoch.clone(),
        )),
        key_delivery: Arc::new(MainKeyDelivery::new(
            db.clone(),
            audit.clone(),
            clock,
            blobs.keyring.clone(),
            replication.clone(),
            epoch,
            certificates,
        )),
        copy_source: Arc::new(MainCopySource::new(db.clone(), stored.clone())),
        health: Arc::new(DataServerHealth(board.clone())),
        replication,
        board,
        database_address: database_address(settings.db_api_url.expose()),
    })
}

/// `host:port` of a single-host `postgres://` URL (port 5432 when none is named); empty for a URL without a host.
/// A multi-host URL is not supported for the replication tunnel.
fn database_address(url: &str) -> String {
    let Some(rest) = url
        .strip_prefix("postgres://")
        .or_else(|| url.strip_prefix("postgresql://"))
    else {
        return String::new();
    };
    let authority = rest.split(['/', '?']).next().unwrap_or_default();
    let host_port = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    if host_port.is_empty() {
        return String::new();
    }
    let has_port = host_port
        .rsplit_once(':')
        .is_some_and(|(_, port)| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()));
    if has_port {
        host_port.to_owned()
    } else {
        format!("{host_port}:5432")
    }
}

#[cfg(test)]
mod tests {
    use super::database_address;

    #[test]
    fn the_database_address_is_host_and_port_of_the_api_url() {
        // Act
        let named =
            database_address("postgres://sunnycloud:p%40ss@db:6432/sunnycloud?sslmode=require");
        let default = database_address("postgresql://u:p@db/sunnycloud");
        let v6 = database_address("postgres://u:p@[::1]/x");
        let v6_port = database_address("postgres://u:p@[::1]:7000/x");
        let socket = database_address("postgres:///sunnycloud?host=/run/postgresql");

        // Assert
        assert_eq!(named, "db:6432");
        assert_eq!(default, "db:5432");
        assert_eq!(v6, "[::1]:5432");
        assert_eq!(v6_port, "[::1]:7000");
        assert_eq!(socket, "");
    }
}
