//! 21 data_server (ADR-019): optional data servers that keep verified copies of every stored file. The ports
//! it implements are declared in `contracts::data_server`; the rules arrive with tasks AZ-4511 to AZ-4521.
//! It imports `contracts` and helpers only, and no component imports it (ADR-015).
//!
//! Contracts: `_docs/02_document/contracts/21_data_server/`.
