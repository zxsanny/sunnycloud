//! The tier-3 payload of 21's `Unexpected` errors: what failed and the data server id, never a key, a password or
//! sealed bytes. The cause, when there is one, is kept as the error source for the log.

use std::fmt;

use contracts::Fault;
use uuid::Uuid;

#[derive(Debug)]
pub(crate) struct DataServerFault {
    what: &'static str,
    data_server_id: Option<Uuid>,
    source: Option<Fault>,
}

impl fmt::Display for DataServerFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.data_server_id {
            Some(id) => write!(f, "{} (data server {id})", self.what),
            None => f.write_str(self.what),
        }
    }
}

impl std::error::Error for DataServerFault {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_deref()
            .map(|source| source as &(dyn std::error::Error + 'static))
    }
}

/// A failure with no cause of its own.
pub(crate) fn event(what: &'static str, data_server_id: Option<Uuid>) -> Fault {
    Box::new(DataServerFault {
        what,
        data_server_id,
        source: None,
    })
}

/// A failure caused by `source`, whose text carries no secret (database, audit, i/o and port errors).
pub(crate) fn caused<E>(what: &'static str, data_server_id: Option<Uuid>, source: E) -> Fault
where
    E: std::error::Error + Send + Sync + 'static,
{
    Box::new(DataServerFault {
        what,
        data_server_id,
        source: Some(Box::new(source)),
    })
}
