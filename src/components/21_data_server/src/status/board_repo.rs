//! The statements of the status board (AZ-4520) on the main server: keep a data server's last report, and read every
//! enrolled data server's. Times travel as microseconds since the epoch, the alarms as three arrays of the same length.
//! `data_servers` is installation-level, so both run in system scope, each one short statement.

use sc_clock::Timestamp;
use sc_db::{Db, DbError, RunError};
use uuid::Uuid;

/// Microseconds to `timestamptz`, element by element in order.
const REPORT: &str = "UPDATE data_servers SET status_reported_at = 'epoch'::timestamptz + $2::bigint * interval '1 microsecond', \
     status_as_of = 'epoch'::timestamptz + $3::bigint * interval '1 microsecond', \
     status_files_missing = $4, status_bytes_missing = $5, status_waiting_for_key = $6, status_lag_seconds = $7, \
     status_space_used = $8, status_space_limit = $9, status_release = $10, status_alarm_codes = $11, \
     status_alarm_since = ARRAY(SELECT 'epoch'::timestamptz + u.us * interval '1 microsecond' \
         FROM unnest($12::bigint[]) WITH ORDINALITY AS u(us, n) ORDER BY u.n), \
     status_alarm_counts = $13, \
     status_release_differs_since = CASE WHEN $10 IS NULL OR $10 = $14 THEN NULL \
         ELSE coalesce(status_release_differs_since, 'epoch'::timestamptz + $2::bigint * interval '1 microsecond') END \
     WHERE id = $1 AND state = 'enrolled'";

const SITE: &str = "SELECT id, (extract(epoch FROM coalesce(last_contact_at, enrolled_at)) * 1000000)::bigint, \
     last_contact_at IS NOT NULL, (extract(epoch FROM status_reported_at) * 1000000)::bigint, \
     (extract(epoch FROM status_as_of) * 1000000)::bigint, status_files_missing, status_bytes_missing, \
     status_waiting_for_key, status_lag_seconds, status_space_used, status_space_limit, status_release, \
     (extract(epoch FROM status_release_differs_since) * 1000000)::bigint, status_alarm_codes, ARRAY(SELECT (extract(epoch FROM u.t) * 1000000)::bigint \
         FROM unnest(status_alarm_since) WITH ORDINALITY AS u(t, n) ORDER BY u.n), status_alarm_counts \
     FROM data_servers WHERE state = 'enrolled' ORDER BY added_at, id";

/// A report as stored; every count already fits a bigint.
pub(super) struct StoredReport {
    pub reported_at: Timestamp,
    pub as_of: Option<Timestamp>,
    pub figures: [Option<i64>; 6],
    pub release: Option<String>,
    /// Read back only: when the release first differed from the main server's.
    pub release_differs_since: Option<Timestamp>,
    pub codes: Vec<String>,
    pub since: Vec<i64>,
    pub counts: Vec<i64>,
}

/// One enrolled data server: its last contact (its enrolment when none yet) and its last report, if any.
pub(super) struct SiteRow {
    pub id: Uuid,
    pub contact_or_enrolment: Timestamp,
    pub contacted: bool,
    pub report: Option<StoredReport>,
}

type Row = (
    Uuid,
    i64,
    bool,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<String>,
    Option<i64>,
    Vec<String>,
    Vec<i64>,
    Vec<i64>,
);

/// False when no enrolled data server has this id.
/// `main_release` is the main server's, against which the start of a release difference is kept.
pub(super) async fn report(
    db: &Db,
    id: Uuid,
    report: &StoredReport,
    main_release: &str,
) -> Result<bool, RunError<DbError>> {
    let [files, bytes, waiting, lag, used, limit] = report.figures;
    let updated = db
        .run_system("data_server_status_report", async |tx| {
            sqlx::query(REPORT)
                .bind(id)
                .bind(report.reported_at.as_unix_micros())
                .bind(report.as_of.map(Timestamp::as_unix_micros))
                .bind(files)
                .bind(bytes)
                .bind(waiting)
                .bind(lag)
                .bind(used)
                .bind(limit)
                .bind(report.release.as_deref())
                .bind(&report.codes)
                .bind(&report.since)
                .bind(&report.counts)
                .bind(main_release)
                .execute(tx.conn())
                .await
                .map_err(DbError::from)
        })
        .await?;
    Ok(updated.rows_affected() == 1)
}

pub(super) async fn site(db: &Db) -> Result<Vec<SiteRow>, RunError<DbError>> {
    let rows: Vec<Row> = db
        .run_system("data_server_status_site", async |tx| {
            sqlx::query_as(SITE)
                .fetch_all(tx.conn())
                .await
                .map_err(DbError::from)
        })
        .await?;
    Ok(rows.into_iter().map(site_row).collect())
}

fn site_row(row: Row) -> SiteRow {
    let (
        id,
        contact,
        contacted,
        reported_at,
        as_of,
        files,
        bytes,
        waiting,
        lag,
        used,
        limit,
        release,
        differs,
        codes,
        since,
        counts,
    ) = row;
    SiteRow {
        id,
        contact_or_enrolment: Timestamp::from_unix_micros(contact),
        contacted,
        report: reported_at.map(|reported_at| StoredReport {
            reported_at: Timestamp::from_unix_micros(reported_at),
            as_of: as_of.map(Timestamp::from_unix_micros),
            figures: [files, bytes, waiting, lag, used, limit],
            release,
            release_differs_since: differs.map(Timestamp::from_unix_micros),
            codes,
            since,
            counts,
        }),
    }
}
