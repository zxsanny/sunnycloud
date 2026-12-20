//! The recording stub of 01's Google Drive connection port (AZ-4722) and of 03's Google Drive run port (AZ-4723). Each
//! call is one line of the ordered log of the [`Script`]: the caller's account and session, and for the callback its
//! parameters, binding and host, for a start the choices, for an action the action, written out.

use std::sync::Arc;

use contracts::*;

use super::script::{Script, unscripted};

pub struct RecordingDrive(Script);

impl RecordingDrive {
    pub fn new(script: &Script) -> Arc<Self> {
        Arc::new(Self(script.clone()))
    }

    fn next<T: 'static>(&self, key: &'static str) -> Result<T, DriveConnectionError> {
        self.0
            .take::<Result<T, DriveConnectionError>>(key)
            .unwrap_or_else(|| Err(DriveConnectionError::Unexpected(unscripted(key))))
    }

    fn next_run<T: 'static>(&self, key: &'static str) -> Result<T, DriveImportError> {
        self.0
            .take::<Result<T, DriveImportError>>(key)
            .unwrap_or_else(|| Err(DriveImportError::Unexpected(unscripted(key))))
    }

    fn caller(principal: &Principal) -> String {
        format!(
            "{} {} {:?}",
            principal.account_id, principal.session_or_device_id, principal.kind
        )
    }
}

#[contracts::async_trait]
impl DriveConnectionService for RecordingDrive {
    async fn begin(
        &self,
        principal: &Principal,
    ) -> Result<AuthorizationRedirect, DriveConnectionError> {
        self.0.record(format!(
            "DriveConnectionService::begin {}",
            Self::caller(principal)
        ));
        self.next("DriveConnectionService::begin")
    }

    async fn complete(
        &self,
        principal: &Principal,
        callback_params: CallbackParams,
        browser_binding: &BrowserBinding,
        host: &str,
    ) -> Result<DriveConnection, DriveConnectionError> {
        let params: Vec<String> = callback_params
            .0
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        self.0.record(format!(
            "DriveConnectionService::complete {} params={} binding={} host={host}",
            Self::caller(principal),
            params.join("&"),
            browser_binding.0
        ));
        self.next("DriveConnectionService::complete")
    }

    async fn status(
        &self,
        principal: &Principal,
    ) -> Result<Option<DriveConnection>, DriveConnectionError> {
        self.0.record(format!(
            "DriveConnectionService::status {}",
            Self::caller(principal)
        ));
        self.next("DriveConnectionService::status")
    }

    async fn disconnect(&self, principal: &Principal) -> Result<(), DriveConnectionError> {
        self.0.record(format!(
            "DriveConnectionService::disconnect {}",
            Self::caller(principal)
        ));
        self.next("DriveConnectionService::disconnect")
    }
}

#[contracts::async_trait]
impl DriveImportService for RecordingDrive {
    async fn start(
        &self,
        principal: &Principal,
        choices: DriveImportChoices,
    ) -> Result<DriveRun, DriveImportError> {
        self.0.record(format!(
            "DriveImportService::start {} target={} folders={} shared={} sync={}",
            Self::caller(principal),
            choices.target,
            choices.folders.join(","),
            choices.include_shared,
            choices.keep_in_sync
        ));
        self.next_run("DriveImportService::start")
    }

    async fn act(
        &self,
        principal: &Principal,
        action: DriveRunAction,
    ) -> Result<DriveRun, DriveImportError> {
        self.0.record(format!(
            "DriveImportService::act {} {action:?}",
            Self::caller(principal)
        ));
        self.next_run("DriveImportService::act")
    }

    async fn current(&self, principal: &Principal) -> Result<Option<DriveRun>, DriveImportError> {
        self.0.record(format!(
            "DriveImportService::current {}",
            Self::caller(principal)
        ));
        self.next_run("DriveImportService::current")
    }

    async fn folders(
        &self,
        principal: &Principal,
        parent: Option<&str>,
    ) -> Result<Vec<DriveFolderEntry>, DriveImportError> {
        self.0.record(format!(
            "DriveImportService::folders {} parent={}",
            Self::caller(principal),
            parent.unwrap_or("-")
        ));
        self.next_run("DriveImportService::folders")
    }
}
