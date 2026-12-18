//! 21 data server: the main server's side of the data server routes. Always wired, even without data servers
//! configured: the admin Data servers tab and the join exchange must work before the first data server exists
//! (AZ-4521 review note). Only the data server role of a machine is optional.

use std::sync::Arc;

use contracts::{EpochAdmin, ReplicationAccess};
use sc_audit::AuditWriter;
use sc_clock::Clock;
use sc_db::Db;
use sc_observability::Metrics;
use sunnycloud_blobstore::{BlobstoreConfig, FileStoredBlobs, MasterKeyring};
use sunnycloud_data_server::{
    DEFAULT_JOIN_CODE_TTL, EnrolmentMetrics, EnrolmentPorts, MainAuthenticator, MainCopySource,
    MainEnrolment, MainKeyDelivery, MainRepairIntake, MainReplication,
};
use sunnycloud_http_api::DataServerServices;
use sunnycloud_sync_feed::PgEpochAdmin;

use super::failed;
use super::storage::Blobstore;
use crate::command_config::ServeSettings;
use crate::context::ServiceContext;
use crate::error::CliError;

/// Builds `DataServerServices` from the real 21 implementations.
pub async fn data_server_services(
    services: &ServiceContext,
) -> Result<DataServerServices, CliError> {
    let settings = services.get::<ServeSettings>().await?;
    let db = Db::clone(&*services.get::<Db>().await?);
    let audit = AuditWriter::clone(&*services.get::<AuditWriter>().await?);
    let clock = services.get::<dyn Clock>().await?;
    let metrics = services.get::<Metrics>().await?;
    let blobs = services.get::<Blobstore>().await?;
    let epoch = services.get::<PgEpochAdmin>().await?;
    let epoch_admin: Arc<dyn EpochAdmin> = epoch;

    let replication: Arc<dyn ReplicationAccess> = Arc::new(MainReplication::new(db.clone()));

    let enrolment_metrics = EnrolmentMetrics::register(&metrics)
        .map_err(|error| failed("the data server enrolment metrics", error))?;

    let transfer: Arc<dyn contracts::KeyringTransfer> = services.get::<MasterKeyring>().await?;

    let enrolment = Arc::new(MainEnrolment::new(
        db.clone(),
        audit.clone(),
        Arc::clone(&clock),
        EnrolmentPorts {
            transfer: Arc::clone(&transfer),
            replication: Arc::clone(&replication),
            epoch: Arc::clone(&epoch_admin),
            metrics: Arc::new(enrolment_metrics),
            join_code_ttl: DEFAULT_JOIN_CODE_TTL,
        },
    ));

    let authenticator = Arc::new(MainAuthenticator::new(
        db.clone(),
        Arc::clone(&clock),
        Arc::clone(&epoch_admin),
    ));

    let key_delivery = Arc::new(MainKeyDelivery::new(
        db.clone(),
        audit.clone(),
        Arc::clone(&clock),
        Arc::clone(&transfer),
        Arc::clone(&replication),
        Arc::clone(&epoch_admin),
        None,
    ));

    let stored: Arc<dyn contracts::StoredBlobs> = Arc::new(
        FileStoredBlobs::new(&blobs.config, Arc::clone(&blobs.keyring))
            .map_err(|error| failed("the data server stored-form port", error))?
            .with_unavailable_marks(db.clone()),
    );

    let copy_source = Arc::new(MainCopySource::new(db.clone(), Arc::clone(&stored)));

    let staging_root = repair_staging_root(&blobs.config);
    let repair_intake = Arc::new(MainRepairIntake::new(db, stored, audit, &staging_root));

    let replication_db_addr = db_host_port(&settings)?;

    Ok(DataServerServices {
        enrolment,
        authenticator,
        key_delivery,
        copy_source,
        repair_intake,
        replication_db_addr,
    })
}

/// The repair intake stages candidates apart from every blob volume; use `<blob_root>/repair-staging/`.
fn repair_staging_root(config: &BlobstoreConfig) -> std::path::PathBuf {
    let root = config
        .blob_root
        .as_deref()
        .unwrap_or("/var/lib/sunnycloud/blobs");
    std::path::Path::new(root).join("repair-staging")
}

/// Extracts `host:port` from `db_api_url` for the replication tunnel. The URL has the form
/// `postgres://user[:password]@host[:port]/database[?params]`; when the port is absent PostgreSQL defaults to 5432.
fn db_host_port(settings: &ServeSettings) -> Result<String, CliError> {
    Ok(parse_host_port(settings.db_api_url.expose()))
}

fn parse_host_port(url: &str) -> String {
    let after_scheme = url.find("://").map(|i| &url[i + 3..]).unwrap_or(url);
    let after_auth = match after_scheme.rfind('@') {
        Some(i) => &after_scheme[i + 1..],
        None => after_scheme,
    };
    let host_port = after_auth
        .split_once('/')
        .map(|(hp, _)| hp)
        .unwrap_or(after_auth);
    let host_port = host_port
        .split_once('?')
        .map(|(hp, _)| hp)
        .unwrap_or(host_port);
    if host_port.contains(':') {
        host_port.to_owned()
    } else if host_port.is_empty() {
        "127.0.0.1:5432".to_owned()
    } else {
        format!("{host_port}:5432")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_port_from_full_url() {
        assert_eq!(
            parse_host_port("postgres://api@10.0.0.5:5432/sunnycloud"),
            "10.0.0.5:5432"
        );
    }

    #[test]
    fn host_port_with_password() {
        assert_eq!(
            parse_host_port("postgres://api:secret@db.local:5433/sunnycloud"),
            "db.local:5433"
        );
    }

    #[test]
    fn host_port_defaults_port() {
        assert_eq!(
            parse_host_port("postgres://api@myhost/sunnycloud"),
            "myhost:5432"
        );
    }

    #[test]
    fn host_port_with_params() {
        assert_eq!(
            parse_host_port("postgres://api@db:5432/sunnycloud?sslmode=disable"),
            "db:5432"
        );
    }

    #[test]
    fn host_port_no_database() {
        assert_eq!(parse_host_port("postgres://api@db:5432"), "db:5432");
    }

    #[test]
    fn host_port_localhost_default() {
        assert_eq!(
            parse_host_port("postgres://api@127.0.0.1:57432/postgres"),
            "127.0.0.1:57432"
        );
    }
}
