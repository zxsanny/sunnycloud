//! The loop of the data server role. One pass at a time, each step after the one before, so the removal step never
//! runs beside a copy step (an account's owners file is read and removed by one, appended by the other) and the
//! self-check is spaced by the tick. Steps that read the replica run only while the standby runs. A refusal of this
//! data server's credential (revoked) ends the loop; every other failure is logged and the next pass tries again.

use std::future::Future;
use std::sync::Arc;

use contracts::{DataServerRun, DataServerRunError};
use sc_observability::{log_info, log_warn};
use tokio::net::TcpListener;
use tokio::time::Instant;

use super::DataServerRole;
use crate::fault;
use crate::standby::StandbyStep;
use crate::status::StatusInputs;

impl DataServerRole {
    /// Runs until `stop` completes, then stops the standby. `Err(Revoked)` when the main server refused this data
    /// server's credential; the standby is stopped then too.
    pub async fn run(&self, stop: impl Future<Output = ()>) -> Result<(), DataServerRunError> {
        let settings = self.parts.settings;
        let listener = TcpListener::bind(("127.0.0.1", settings.tunnel_port))
            .await
            .map_err(|error| {
                DataServerRunError::Unexpected(fault::caused("tunnel port not bound", None, error))
            })?;
        let serving = Arc::clone(&self.parts.tunnel).serve(listener);
        let tunnel = tokio::spawn(async move {
            let error = serving.await;
            log_warn!(
                "replication tunnel listener stopped",
                err_code = "tunnel_listener_stopped",
                err = &error
            );
        });
        tokio::pin!(stop);
        let mut keys_at: Option<Instant> = None;
        let mut swept_at: Option<Instant> = None;
        let ended = loop {
            if keys_at.is_none_or(|at| at.elapsed() >= settings.key_refresh) {
                match self.refresh_keys().await {
                    Ok(refresh) => {
                        keys_at = Some(Instant::now());
                        if refresh.password_live {
                            log_info!("key bundle confirmed");
                        }
                    }
                    Err(error) => {
                        if let Some(ended) = noted("key refresh", error) {
                            break ended;
                        }
                    }
                }
            }
            if swept_at.is_none_or(|at| at.elapsed() >= settings.stage_sweep) {
                swept_at = Some(Instant::now());
                let now = self.parts.clock.now_utc();
                if let Err(error) = self.parts.stage_sweeper.run_cycle(now).await {
                    log_warn!(
                        "stale stages not swept",
                        err_code = "stage_sweep_failed",
                        err = &error
                    );
                }
            }
            if let Err(ended) = self.pass().await {
                break Err(ended);
            }
            tokio::select! {
                () = &mut stop => break Ok(()),
                () = tokio::time::sleep(settings.tick) => {}
            }
        };
        tunnel.abort();
        if let Err(error) = self.parts.postgres.shutdown().await {
            log_warn!(
                "standby not stopped",
                err_code = "standby_not_stopped",
                err = &error
            );
        }
        ended
    }

    /// One pass; `Err` only for a revoked credential.
    async fn pass(&self) -> Result<(), DataServerRunError> {
        let parts = &self.parts;
        let replica = match parts.standby.step().await {
            Ok(StandbyStep::Nothing) => true,
            Ok(_) => false,
            Err(error) => {
                log_warn!(
                    "standby step failed",
                    err_code = "standby_step_failed",
                    err = &error
                );
                false
            }
        };
        if replica {
            self.replica_steps().await?;
        }
        let inputs = self.inputs().await;
        let item = parts.book.evaluate(parts.clock.now_utc(), &inputs);
        self.memory.lock().await.last_status = Some(item.clone());
        if let Err(error) = parts.link.report_status(&item).await
            && let Some(Err(ended)) = noted("status report", crate::main_link::run_error(error))
        {
            return Err(ended);
        }
        self.check_in().await?;
        Ok(())
    }

    async fn replica_steps(&self) -> Result<(), DataServerRunError> {
        let parts = &self.parts;
        let settings = parts.settings;
        if let Err(error) = self.copy_step(settings.step_files).await {
            stop_if_revoked("copy step", error)?;
        }
        if let Err(error) = self.removal_step().await {
            stop_if_revoked("removal step", error)?;
        }
        if let Err(error) = self.repair_step(settings.step_files).await {
            stop_if_revoked("repair step", error)?;
        }
        if let Err(error) = self.self_check_step(settings.check_files).await {
            stop_if_revoked("self-check step", error)?;
        }
        match parts.engine.tally_step().await {
            Ok(Some(tally)) => self.memory.lock().await.tally = Some(tally),
            Ok(None) => {}
            Err(error) => stop_if_revoked("tally step", error)?,
        }
        let held = !matches!(parts.removal.stop().await, Ok(None));
        let dated = parts.dated.step(held).await;
        self.memory.lock().await.dated_copy_failed = dated.alarm;
        Ok(())
    }

    async fn inputs(&self) -> StatusInputs {
        let parts = &self.parts;
        let settings = parts.settings;
        let memory = self.memory.lock().await;
        StatusInputs {
            tally: memory.tally,
            lag: Some(parts.lag.state()),
            space: parts.space.usage().await.ok(),
            space_limit: parts.engine.space_limit(),
            space_full: memory.space_full,
            freeze: parts.removal.stop().await.ok().flatten(),
            unrepaired: parts.engine.unrepaired().await,
            dated_copy_failed: memory.dated_copy_failed,
            key_bundle_rejected: memory.key_bundle_rejected,
            clock_skew: crate::removal::MainClockSkew::skew(parts.link.as_ref())
                .await
                .is_some_and(|skew| skew > settings.clock_limit),
            last_contact: parts.link.last_contact(),
            release: parts.release.clone(),
        }
    }
}

/// Logs a failed step; `Some(Err(Revoked))` ends the loop.
fn noted(what: &'static str, error: DataServerRunError) -> Option<Result<(), DataServerRunError>> {
    match error {
        DataServerRunError::Revoked => {
            log_warn!(
                "main server refused this data server",
                err_code = "data_server_revoked"
            );
            Some(Err(DataServerRunError::Revoked))
        }
        // The copy engine backs off by itself; the next pass tries again.
        DataServerRunError::MainUnreachable => None,
        error => {
            log_warn!(
                "data server step failed",
                err_code = "data_server_step_failed",
                kind = what,
                err = &error
            );
            None
        }
    }
}

fn stop_if_revoked(
    what: &'static str,
    error: DataServerRunError,
) -> Result<(), DataServerRunError> {
    match noted(what, error) {
        Some(Err(ended)) => Err(ended),
        _ => Ok(()),
    }
}
