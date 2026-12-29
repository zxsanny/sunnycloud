use std::ops::Deref;

use crate::error::KeyProblem;
use crate::spec::Reader;
use crate::table::Settings;
use crate::value::Environment;

/// A typed view for one binary. `load` binds and validates the keys the reader reads.
pub trait ConfigSection: Sized + Send + Sync + 'static {
    const READER: Reader;

    fn from_settings(settings: Settings) -> Self;

    /// Cross-field checks owned by the section's owner; per-key types and ranges are already checked. The
    /// sections of this crate have none: the rules between keys (the sign-in provider, the public URL) belong
    /// to the component that reads them and run in the server's own section.
    fn validate(&self, _environment: Environment) -> Vec<KeyProblem> {
        Vec::new()
    }
}

macro_rules! section {
    ($(#[$doc:meta])* $name:ident, $reader:expr) => {
        $(#[$doc])*
        #[derive(Debug)]
        pub struct $name(Settings);

        impl Deref for $name {
            type Target = Settings;

            fn deref(&self) -> &Settings {
                &self.0
            }
        }

        impl ConfigSection for $name {
            const READER: Reader = $reader;

            fn from_settings(settings: Settings) -> Self {
                Self(settings)
            }
        }
    };
}

section!(
    /// Settings of `sunnycloud` (api and CLI).
    ApiSettings,
    Reader::Api
);
section!(
    /// Settings of `sunnycloud-worker`.
    WorkerSettings,
    Reader::Worker
);
section!(
    /// Settings of `decoder-runner`.
    DecoderSettings,
    Reader::Decoder
);
section!(
    /// Settings of `office-runner`.
    OfficeSettings,
    Reader::Office
);
section!(
    /// Settings of the desktop daemon and the mobile backup crate.
    ClientSettings,
    Reader::Clients
);
