//! The statements the standby keeper's adapter runs: one read of the local standby's replication state (over its
//! private socket), and the two replication commands about this data server's slot on the main server (over the
//! tunnel, through `psql` with `replication=true`, since sqlx has no replication connections).

use std::path::Path;
use std::process::Stdio;

use sqlx::ConnectOptions;
use sqlx::postgres::PgConnectOptions;
use tokio::process::Command;

use super::keeper::{SlotProbe, StandbyError};
use super::lag::StandbySample;
use sc_clock::Timestamp;

/// One row always; the receiver's columns are NULL while no WAL receiver runs.
const LOCAL: &str = "SELECT r.status = 'streaming', \
     (extract(epoch FROM r.last_msg_receipt_time) * 1000000)::bigint, \
     (r.latest_end_lsn - '0/0'::pg_lsn)::bigint, \
     (pg_last_wal_replay_lsn() - '0/0'::pg_lsn)::bigint \
     FROM (SELECT 1) AS one LEFT JOIN pg_stat_wal_receiver AS r ON true";

/// `streaming`, `last_msg_receipt_time` (µs), `latest_end_lsn`, replay position.
type LocalRow = (Option<bool>, Option<i64>, Option<i64>, Option<i64>);

/// The standby's replication state over its socket folder, as the cluster's superuser (`postgres`, trusted on the
/// socket only); `None` when it cannot be read.
pub(super) async fn local_sample(socket_dir: &Path) -> Option<StandbySample> {
    let options = PgConnectOptions::new()
        .socket(socket_dir)
        .username("postgres")
        .database("postgres")
        .disable_statement_logging();
    let mut connection = options.connect().await.ok()?;
    let (streaming, receipt, main_end, replayed): LocalRow = sqlx::query_as(LOCAL)
        .fetch_one(&mut connection)
        .await
        .ok()?;
    Some(StandbySample {
        streaming: streaming.unwrap_or(false),
        last_message_at: receipt.map(Timestamp::from_unix_micros),
        main_end: main_end.and_then(|value| u64::try_from(value).ok()),
        replayed: replayed.and_then(|value| u64::try_from(value).ok()),
    })
}

/// `READ_REPLICATION_SLOT` (PostgreSQL 15+): a slot that does not exist answers a row of NULLs; an invalidated one has
/// no `restart_lsn` (checked in AC-4's manual run, D26).
pub(super) async fn probe_slot(psql: &Path, conninfo: &str, slot: &str) -> SlotProbe {
    let command = format!("READ_REPLICATION_SLOT {slot}");
    let Ok(out) = replication_command(psql, conninfo, &command).await else {
        return SlotProbe::Unreachable;
    };
    let fields: Vec<&str> = out.trim_end().split('|').collect();
    match fields.as_slice() {
        ["", "", _] => SlotProbe::Absent,
        [_, "", _] => SlotProbe::Lost,
        [_, _, _] => SlotProbe::Present,
        _ => SlotProbe::Unreachable,
    }
}

/// `DROP_REPLICATION_SLOT ... WAIT`; a slot that does not exist is not an error.
pub(super) async fn drop_slot(psql: &Path, conninfo: &str, slot: &str) -> Result<(), StandbyError> {
    let command = format!("DROP_REPLICATION_SLOT {slot} WAIT");
    match replication_command(psql, conninfo, &command).await {
        Ok(_) => Ok(()),
        Err(failed) if failed.contains("does not exist") => Ok(()),
        Err(failed) => Err(StandbyError {
            what: "replication slot not dropped",
            source: Some(failed.into()),
        }),
    }
}

/// Runs one replication command; the unaligned, tuples-only output, or the error text.
async fn replication_command(psql: &Path, conninfo: &str, command: &str) -> Result<String, String> {
    let output = Command::new(psql)
        .args(["-X", "-A", "-t", "-v", "ON_ERROR_STOP=1", "-d"])
        .arg(format!("{conninfo} replication=true"))
        .args(["-c", command])
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}
