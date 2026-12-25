//! The closed key table of `common-helpers/01_helper_config.md`, one row per key.
//!
//! A row reads `key: FieldType = spec;`. The macro turns the rows into the [`Settings`] struct,
//! the [`TABLE`] and the binding code, so a key has exactly one spelling.
//!
//! Field types: `Text` (string), `Flag` (`true`/`on`, `false`/`off`), `Count`, `Size` (`4MiB`),
//! `Dur` (`5m`), `ListenAddr`, `List` (comma separated), `Environment`, `Sec` (secret text).
//! `Opt<T>` marks a key that may be absent; a key whose row names no default and is not `Opt`
//! is required. Specs: `dflt("<default text>", readers)` or `unset(readers)`, then optionally
//! `.range(min, max)`, `.one_of(&[..])`, `.fixed()`. A row may carry `#[cfg(..)]` attributes: a
//! key of a feature build only.

use crate::bind::Binder;
use crate::spec::readers::{A, ALL, AO, AW, C, O, R, W, WR};
use crate::spec::{KeySpec, Readers};
use crate::value::{DurationSetting, Environment, ListenAddr, Secret, Size};

type Text = String;
type Flag = bool;
type Count = u64;
type Dur = DurationSetting;
type List = Vec<String>;
type Sec = Secret<String>;
type Opt<T> = Option<T>;

const fn dflt(default: &'static str, read_by: Readers) -> KeySpec {
    KeySpec::with_default(default, read_by)
}

const fn unset(read_by: Readers) -> KeySpec {
    KeySpec::without_default(read_by)
}

const LOG_LEVELS: &[&str] = &["error", "warn", "info", "debug", "trace"];

macro_rules! settings_table {
    ($( $(#[$attr:meta])* $key:ident : $ty:ty = $spec:expr; )*) => {
        /// Every key of the table as a typed field. A binary binds and validates the fields whose
        /// row lists it; the other fields hold their default, or a neutral value without one.
        #[derive(Debug)]
        pub struct Settings {
            $( $(#[$attr])* pub $key: $ty, )*
        }

        /// The key table, in documentation order.
        pub static TABLE: &[KeySpec] = &[
            $( $(#[$attr])* $spec.named::<$ty>(stringify!($key)), )*
        ];

        impl Settings {
            pub(crate) fn bind(binder: &mut Binder<'_>) -> Self {
                Settings {
                    $( $(#[$attr])* $key: binder.bind::<$ty>(&$spec.named::<$ty>(stringify!($key))), )*
                }
            }
        }
    };
}

settings_table! {
    // General (11, 12). `environment` is read by every binary: they all need it for the floors.
    environment: Environment = dflt("production", ALL);
    public_url: Text = unset(A);
    trusted_proxies: List = dflt("", A);
    public_addr: ListenAddr = dflt("0.0.0.0:8080", A);
    internal_addr: ListenAddr = dflt("0.0.0.0:8081", A);
    ops_addr: ListenAddr = dflt("0.0.0.0:9090", A);
    // The `:9091` listener of `POST /test/clock` (`http_server.md` open point 4): a row of `-test` builds only, so
    // a release binary refuses the key as unknown.
    #[cfg(feature = "test-clock")]
    test_clock_addr: ListenAddr = dflt("0.0.0.0:9091", A);
    // `log` and `log_level` are also read by the worker (AZ-3868): its logging setup takes the same two keys.
    log: Text = dflt("text", AW).one_of(&["text", "json"]);
    log_level: Text = dflt("info", AW).one_of(LOG_LEVELS);
    shutdown_grace: Dur = dflt("25s", A);
    min_client_version: Opt<Text> = unset(A);
    // Where a client below `min_client_version` is sent: the `update_url` of the 426 (`server_info.md`). Required
    // with a minimum; 11 refuses a value that is not an http(s) URL (AZ-4416).
    update_url: Opt<Text> = unset(A);
    // The web app bundle `serve` hands to 11 (AZ-3935); the api image ships it here. An absent folder means no web
    // app (the API answers /api only), as for a host-process API behind a proxy that serves the files itself.
    web_root: Text = dflt("/usr/share/sunnycloud/web", A);

    // HTTP (11)
    max_connections: Count = dflt("4096", A);
    // Writes under way per person before the next is 503 `overloaded` (11 `write_cap`, AZ-4704): a write waiting for
    // its account's lock holds one of the `db_pool_max` connections, so it protects only while below that. 16 of 50
    // is the owner's choice of 2026-12-18.
    max_writes_per_account: Count = dflt("16", A).range("1", "1000");
    h1_header_timeout: Dur = dflt("10s", A);
    h2_stream_window: Size = dflt("4MiB", A);
    h2_conn_window: Size = dflt("32MiB", A);
    h2_max_streams: Count = dflt("100", A);
    h2_max_pending_reset: Count = dflt("20", A);
    h2_max_header_list: Size = dflt("16KiB", A);
    h2_keepalive_interval: Dur = dflt("30s", A);
    h2_keepalive_timeout: Dur = dflt("20s", A);
    request_timeout: Dur = dflt("60s", A);
    body_idle_timeout: Dur = dflt("30s", A);
    download_write_idle: Dur = dflt("60s", A);
    // How long each doctor probe of 11 to the public URL may take: connection and TLS handshake, then the 3 MiB
    // request, each bounded by it (AZ-4023).
    doctor_probe_timeout: Dur = dflt("10s", A).range("1s", "60s");
    // The browser cookie names 11 reads (owner decision 2026-11-15); 11 refuses a name without `__Host-`.
    session_cookie: Text = dflt("__Host-session", A);
    binding_cookie: Text = dflt("__Host-signin-binding", A);

    // Database (07)
    db_api_url: Sec = unset(A);
    db_migrator_url: Opt<Sec> = unset(A);
    db_pool_max: Count = dflt("50", A);
    db_acquire_timeout: Dur = dflt("5s", A);
    db_idle_in_tx_timeout: Dur = dflt("15s", A);
    db_statement_timeout: Dur = dflt("30s", A);
    db_recovery_budget: Dur = dflt("60s", A);

    // Identity (01)
    access_token_ttl: Dur = dflt("15m", A);
    refresh_token_ttl: Dur = dflt("30d", A);
    refresh_reuse_grace: Dur = dflt("30s", A).range("1s", "60s");
    // Above 3s the session cache outlives the 5 s revocation bound (AC-21).
    session_cache_ttl: Dur = dflt("2s", A).range("0s", "3s");
    session_last_seen_interval: Dur = dflt("1m", A);
    device_code_ttl: Dur = dflt("10m", A).range("0s", "10m");
    device_poll_interval: Dur = dflt("5s", A);
    oauth_state_ttl: Dur = dflt("10m", A);
    login_code_ttl: Dur = dflt("2m", A);
    invite_ttl: Dur = dflt("7d", A);
    setup_token_ttl: Dur = dflt("7d", A);
    provider_timeout: Dur = dflt("10s", A).range("1s", "30s");
    // How often a person's sign-in is checked with its provider (AZ-4824, D81), and whether the OpenID provider's are:
    // unset, only when it is Google.
    sign_in_check_interval: Dur = dflt("6h", A).range("1m", "7d");
    oidc_sign_in_check: Opt<Flag> = unset(A);
    allowlist_emails: Opt<List> = unset(A);
    // Open sign-up (AZ-4709, owner 2026-12-19): an identity without an invite gets an account while fewer
    // accounts exist; 0 makes the server invite-only.
    sign_up_account_limit: Count = dflt("50", A);
    github_client_id: Opt<Text> = unset(A);
    oidc_issuer: Opt<Text> = unset(A);
    oidc_client_id: Opt<Text> = unset(A);
    // Sign in with Apple (v1.1): the Services ID, the 10-character Team ID and the key id; `apple_p8` is the key file.
    apple_client_id: Opt<Text> = unset(A);
    apple_team_id: Opt<Text> = unset(A);
    apple_key_id: Opt<Text> = unset(A);
    geoip_db_path: Opt<Text> = unset(A);
    allow_plain_http_dev: Flag = dflt("off", A);
    provider_github_client_secret: Opt<Sec> = unset(A);
    provider_oidc_client_secret: Opt<Sec> = unset(A);
    apple_p8: Opt<Sec> = unset(A);
    setup_token: Opt<Sec> = unset(A);
    // The Google OAuth client of the Drive import (AZ-4722): both files set, or the import is off.
    google_drive_client_id: Opt<Sec> = unset(A);
    google_drive_client_secret: Opt<Sec> = unset(A);
    // The operator's mail account (AZ-4758): host, user name and password set, or the server sends no mail.
    smtp_host: Opt<Text> = unset(A);
    smtp_port: Count = dflt("465", A);
    smtp_username: Opt<Text> = unset(A);
    smtp_password: Opt<Sec> = unset(A);
    // The sender's address; unset it is the user name.
    mail_from: Opt<Text> = unset(A);
    // How often 12 runs 01's `IdentityMaintenance` (owner decision 2026-11-14).
    identity_janitor_interval: Dur = dflt("5m", A);

    // Abuse limits (helper 08)
    device_grant_ip_limit: Opt<Count> = unset(A);
    invalid_token_ip_limit: Opt<Count> = unset(A);
    ratelimit_max_entries: Count = dflt("100000", A);

    // Tree and feed (02, 05)
    tombstone_horizon: Dur = dflt("90d", A).range("90d", "365d");
    listing_default_limit: Count = dflt("1000", A);
    listing_max_limit: Count = dflt("1000", A);
    cascade_batch_size: Count = dflt("5000", A);
    purge_batch_size: Opt<Count> = unset(A);
    tree_maintenance_interval: Opt<Dur> = unset(A);
    conflict_copy_time_zone: Text = dflt("UTC", A);
    longpoll_wait_max: Dur = dflt("30s", A).range("1s", "55s");
    longpoll_auth_recheck: Dur = dflt("2s", A);
    feed_safety_recheck: Dur = dflt("10s", A);
    feed_page_limit_default: Count = dflt("500", A);
    feed_page_limit_max: Opt<Count> = unset(A);
    max_holds_per_principal: Count = dflt("4", A);

    // Transfer (03)
    upload_session_ttl: Dur = dflt("24h", A).range("1m", "7d");
    max_declared_size: Size = dflt("500GiB", A);
    max_open_sessions: Count = dflt("8", A);
    max_staged: Count = dflt("1000", A);
    checkpoint_bytes: Size = dflt("8MiB", A);
    checkpoint_interval: Dur = dflt("1s", A);
    max_lanes: Count = dflt("4", A);
    batch_max_entries: Count = dflt("500", A);
    commit_receipt_ttl: Dur = dflt("48h", A);
    max_buffered_block_bytes: Size = dflt("1GiB", A);
    session_reap_interval: Dur = dflt("1m", A);
    receipt_janitor_interval: Dur = dflt("1h", A);
    google_drive_import_interval: Dur = dflt("10s", A);
    google_drive_import_cycle_budget: Dur = dflt("5m", A);
    google_drive_import_lease: Dur = dflt("10m", A);
    google_drive_sync_interval: Dur = dflt("1m", A);
    google_drive_progress_interval: Dur = dflt("1s", A);

    // Sharing (06)
    share_default_ttl: Dur = dflt("7d", A).range("1m", "365d");
    share_max_ttl: Dur = dflt("365d", A).range("1m", "3650d");
    share_lookup_cache: Dur = dflt("1s", A);
    share_grant_ttl: Dur = dflt("10m", A);
    share_wrong_password_limit: Count = dflt("10", A);
    share_wrong_password_window: Dur = dflt("10m", A);
    share_invalid_token_limit: Count = dflt("100", A);
    share_password_max_concurrency: Count = dflt("4", A);
    share_argon2_params: Opt<Text> = unset(A);
    share_grant_key: Sec = unset(A);

    // Admin and quota (07, 07a)
    account_delete_batch_size: Count = dflt("5000", A);
    account_delete_interval: Opt<Dur> = unset(A);
    account_delete_alert_after: Dur = dflt("10m", A);
    account_delete_deadline: Dur = dflt("15m", A).range("1m", "60m");
    account_delete_cycle_budget: Dur = dflt("5s", A);
    health_check_timeout: Opt<Dur> = unset(A);
    admin_list_page_size: Opt<Count> = unset(A);
    // Unset: people without a limit of their own share the free space of the blob volume (AZ-4733).
    default_quota: Opt<Size> = unset(A);
    // The own limit of an account that signed itself up (AZ-4709).
    sign_up_quota: Size = dflt("5GiB", A);
    audit_retention: Dur = dflt("365d", A);
    // How often 12 runs the audit-retention janitor (owner decision 2026-11-14).
    audit_retention_interval: Dur = dflt("1h", A);

    // Blobstore (04)
    blob_root: Opt<Text> = unset(A);
    retention: Dur = dflt("30d", A).range("0s", "90d");
    orphan_sweep_age: Dur = dflt("48h", A).range("1m", "30d");
    orphan_mode: Text = dflt("delete", A);
    orphan_sweep_interval: Dur = dflt("24h", A);
    blob_free_reserve: Size = dflt("10GiB", A);
    blob_free_reserve_percent: Count = dflt("5", A).range("0", "100");
    // Bytes the blob files of this server may take together; unset, the volume's free space is the only limit.
    gc_interval: Dur = dflt("5m", A);
    gc_batch: Count = dflt("100", A);
    gc_claim_lease: Dur = dflt("10m", A);
    gc_cycle_budget: Dur = dflt("30s", A);
    scrub_interval: Dur = dflt("7d", A);
    scrub_cycle_budget: Dur = dflt("30m", A);
    scrub_max_rate: Size = dflt("50MiB", A);
    scrub_pause_active_streams: Count = dflt("8", A);
    blob_sync_coalesce_delay: Dur = dflt("0ms", A);
    blob_preallocate: Flag = dflt("true", A);
    blob_read_ahead_chunks: Count = dflt("16", A);
    blob_io_threads: Opt<Count> = unset(A);
    master_key_file: Sec = unset(A);
    master_key_ring: Opt<Text> = unset(A);
    master_key_current: Opt<Count> = unset(A);

    // Data servers (21, ADR-019), main server side. None is needed without a data server (AC-22): the defaults serve an
    // installation that never adds one.
    join_code_ttl: Dur = dflt("15m", A).range("1m", "24h");
    // Silence after which the main server raises `no_contact` for a data server (AZ-4520).
    data_server_contact_limit: Dur = dflt("10m", A).range("2m", "24h");
    // Where a data server's repair offer is staged before 04 checks it; the main server's own, apart from the blobs.
    data_server_repair_root: Text = dflt("/var/lib/sunnycloud/data-server-repairs", A);
    // The database's TLS certificates, sealed into each key bundle; unset, bundles carry none.
    db_certificate_folder: Opt<Text> = unset(A);
    // This machine's outside check-in address (D14), main server or data server; unset, nothing is sent and no
    // check-in runs. Never logged.
    check_in_url: Opt<Sec> = unset(A);

    // The data server role (21, AZ-4521), read only by `sunnycloud data-server ...`; a main server sets none of them.
    // The main server's web address, or a private address for it (D8); required by `data-server run`.
    data_server_main_url: Opt<Text> = unset(A);
    // Everything the data server keeps outside 04's blob root, one subfolder each: credentials, key folder, state,
    // staging, owners book, the database copy and its dated copies.
    data_server_root: Text = dflt("/var/lib/sunnycloud/data-server", A);
    // PostgreSQL's programs for the standby and the dated copies (D26).
    data_server_pg_bin: Text = dflt("/usr/lib/postgresql/18/bin", A);
    // The local port of the replication tunnel the standby connects to.
    data_server_tunnel_port: Count = dflt("15432", A).range("1", "65535");
    // At least the main database's `max_connections` (a hot standby refuses to start below it).
    data_server_max_connections: Count = dflt("200", A).range("1", "100000");
    // One pass of the run loop; the check-in goes once a pass (D14: every minute).
    data_server_tick: Dur = dflt("1m", A).range("100ms", "1m");
    // How often the sealed key bundle is fetched again (D11); also at every start.
    data_server_key_refresh: Dur = dflt("10m", A).range("1m", "24h");
    // How long a file deleted on the main server is kept (AZ-4514); at least 7 days.
    data_server_removal_delay: Dur = dflt("30d", A).range("7d", "365d");
    // Bytes the held copies may take; unset, the volume's free space is the only limit.
    data_server_space_limit: Opt<Size> = unset(A);
    // Bytes that must stay free on the data server's volume.
    data_server_free_floor: Size = dflt("10GiB", A).range("0B", "1024TiB");
    // Listed files one copy or removal step looks at.
    data_server_scan_budget: Count = dflt("10000", A).range("1", "10000000");
    // Stored bytes one self-check step reads.
    data_server_check_budget: Size = dflt("512MiB", A).range("1B", "1TiB");

    // A computer that lends disk space (21, AZ-4743), read only by `sunnycloud storage-machine ...`; a main server sets
    // none of them. The address and the limit are required by `storage-machine run`.
    storage_machine_server_url: Opt<Text> = unset(A);
    // The lent folder: the encrypted files, the computer's token and, before the join, `join-code`.
    storage_machine_root: Text = dflt("/var/lib/sunnycloud/storage-machine", A);
    // The most the copies may take.
    storage_machine_limit: Opt<Size> = unset(A);
    // Bytes that stay free on that disk for its owner.
    storage_machine_free_floor: Size = dflt("10GiB", A).range("0B", "1024TiB");

    // How often the main server decides which lent computer gets, proves or erases a copy (21, AZ-4740).
    lent_copies_interval: Dur = dflt("1m", A);

    // Media jobs (08)
    job_lease: Dur = dflt("5m", A).range("5s", "1h");
    job_attempts: Count = dflt("3", A).range("1", "10");
    job_retry_backoff: Dur = dflt("30s", A);
    bulk_queue_threshold: Count = dflt("200", A);
    job_terminal_ttl: Dur = dflt("14d", A);
    job_reap_interval: Dur = dflt("1m", A);
    derived_janitor_interval: Dur = dflt("1h", A);
    derived_max_thumb: Size = dflt("5MiB", A);
    derived_max_preview: Size = dflt("20MiB", A);
    derived_max_transcode: Size = dflt("10GiB", A);
    worker_api_token: Sec = unset(AW);
    worker_api_token_next: Opt<Sec> = unset(A);

    // Worker (09)
    worker_id: Opt<Text> = unset(W);
    worker_api_url: Text = dflt("http://api:8081", W);
    worker_sock_interactive: Opt<Text> = unset(W);
    worker_sock_general: Opt<Text> = unset(W);
    worker_scratch_interactive: Opt<Text> = unset(W);
    worker_scratch_general: Opt<Text> = unset(W);
    worker_claim_poll_interval: Dur = dflt("500ms", W);
    worker_status_interval: Dur = dflt("30s", AW);
    // The supervisor adds these to a clock reading (09 section 3, step 4), so each has a ceiling far below overflow
    // (AZ-4424, bound in every environment): the widest sum, `video_job_timeout` + `decoder_cancel_grace`, is a little
    // over 7 days.
    decoder_silence_timeout: Dur = dflt("20s", W).range("100ms", "1h");
    decoder_cancel_grace: Dur = dflt("5s", W).range("100ms", "1h");
    worker_max_input_photo: Size = dflt("256MiB", W);
    worker_max_input_video: Size = dflt("10GiB", W);
    worker_scratch_general_cap: Size = dflt("24GiB", W);
    worker_shutdown_grace: Dur = dflt("30s", W);
    worker_ops_listen: Text = dflt(":9090", W);

    // Limits (09 sends, 10 clamps). A count or size has a floor of 1 in every environment (AZ-4439): a zero ceiling
    // would make every job unrunnable. The two job timeouts keep the zero refusal in the decoder, because a duration's
    // floor binds in production only.
    photo_cpu: Count = dflt("2", WR).range("1", "1024");
    photo_memory: Size = dflt("2GiB", WR).range("1B", "1TiB");
    photo_job_timeout: Dur = dflt("120s", WR).range("1s", "7d");
    video_cpu: Count = dflt("4", WR).range("1", "1024");
    video_memory: Size = dflt("4GiB", WR).range("1B", "1TiB");
    video_job_timeout: Dur = dflt("40m", WR).range("1s", "7d");
    decoder_stall_kill: Dur = dflt("90s", WR);
    nvenc: Text = dflt("off", WR).one_of(&["on", "off"]);

    // Decoder (10)
    decoder_socket_path: Text = dflt("/run/decoder/decoder.sock", R);
    decoder_gid: Opt<Count> = unset(WR);
    decoder_scratch_root: Text = dflt("/scratch", R);
    decoder_alive_interval: Dur = dflt("5s", R);
    decoder_watchdog: Dur = dflt("20s", R);
    decoder_memory_poll_interval: Dur = dflt("1s", R);
    photo_max_pixels: Count = dflt("250000000", R);
    decoder_max_output_photo: Size = dflt("32MiB", WR).range("1B", "1TiB");
    decoder_max_output_video: Size = dflt("10GiB", WR).range("1B", "1TiB");

    // Office files people edit together (ADR-009). The api without a socket opens none of them.
    office_socket: Opt<Text> = unset(AO);
    office_gid: Opt<Count> = unset(O).range("0", "4294967295");

    // Vault (20, v1.2)
    max_vault_file_bytes: Size = dflt("100MiB", A);
    max_vault_header_bytes: Opt<Size> = unset(A);

    // CLI (12)
    cli_confirm_required: Flag = dflt("on", A);
    cli_progress_interval: Dur = dflt("2s", A);

    // Sync client (13, section `sync`). The first three are set by the host build or settings and are
    // required by `SyncConfig`, not by the loader, so a client that never syncs starts without them.
    // `sync_hash_cpu_share` is a percentage of one core: the table has no fractional type.
    sync_server_url: Opt<Text> = unset(C);
    sync_client_family: Opt<Text> = unset(C).one_of(&["desktop", "android", "ios"]);
    sync_client_version: Opt<Text> = unset(C);
    sync_retry_base: Dur = dflt("500ms", C).range("10ms", "1m");
    sync_retry_max: Dur = dflt("30s", C).range("1s", "10m");
    sync_max_attempts_per_block: Count = dflt("8", C).range("1", "100");
    sync_connect_timeout: Dur = dflt("10s", C).range("1s", "2m");
    sync_request_idle_timeout: Dur = dflt("60s", C).range("5s", "10m");
    sync_longpoll_wait: Dur = dflt("30s", C).range("1s", "55s");
    sync_longpoll_client_margin: Dur = dflt("10s", C).range("1s", "1m");
    sync_h2_stream_window: Size = dflt("8MiB", C).range("64KiB", "256MiB");
    sync_h2_conn_window: Size = dflt("32MiB", C).range("64KiB", "1GiB");
    sync_keepalive_interval: Dur = dflt("20s", C).range("5s", "5m");
    sync_hash_cpu_share: Count = dflt("25", C).range("1", "100");
    sync_hash_checkpoint_blocks: Count = dflt("32", C).range("1", "1024");
    sync_batch_max_bytes_in_flight: Size = dflt("64MiB", C).range("2MiB", "1GiB");

    // Android backup (17, section `android`). The key table is flat snake case, so 17 §10's `android.catchup_interval` is
    // `android_catchup_interval` and its environment name is `SUNNYCLOUD_ANDROID_CATCHUP_INTERVAL`. The floor of the
    // catch-up interval is WorkManager's 15 minute minimum for periodic work; it binds in production only.
    android_catchup_interval: Dur = dflt("15m", C).range("15m", "24h");
    android_unmetered_only: Flag = dflt("true", C);
    android_charging_only: Flag = dflt("false", C);
    android_hash_ahead: Count = dflt("8", C).range("1", "64");

    // Client test overrides (14)
    desktop_settle: Dur = dflt("2s", C).range("200ms", "30s");
    desktop_rescan_interval: Dur = dflt("15m", C).range("10s", "24h");
    desktop_wake_gap: Dur = dflt("60s", C).range("2s", "1h");
    // macOS: how often the daemon asks whether it still may open a pair's folder (AC-67 allows 10 s).
    desktop_macos_permission_probe: Dur = dflt("5s", C).range("200ms", "8s");
    // The waits between two tries of a file another program holds open.
    desktop_lock_retry_initial: Dur = dflt("500ms", C).range("10ms", "10s");
    desktop_lock_retry_max: Dur = dflt("4s", C).range("10ms", "1m");
    // A file above this logical size is uploaded with a warning: it may be sparse (14 §7).
    desktop_sparse_warn_bytes: Size = dflt("10GiB", C).range("1MiB", "1024GiB");
    // Release value of the delete guard (14): a batch of this many deletions in one direction holds the pair.
    desktop_mass_delete_threshold: Count = dflt("200", C).range("1", "1000000");

    // Release-fixed client values (helper 01 Rules). Row names are not in the helper table.
    updater_source: Opt<Text> = unset(C).fixed();
    updater_public_key_1: Opt<Text> = unset(C).fixed();
    updater_public_key_2: Opt<Text> = unset(C).fixed();
    min_api_family: Opt<Text> = unset(C).fixed();
    https_required: Opt<Flag> = unset(C).fixed();
}
