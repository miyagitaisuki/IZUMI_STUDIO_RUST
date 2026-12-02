//! Core hub server and GPU lease management for Izumi Studio (to be implemented in SPEC-02).

use thiserror::Error;

/// Placeholder error type for `izumi-hub`.
#[derive(Debug, Error)]
pub enum HubError {
    #[error("izumi-hub is not implemented yet")]
    NotImplemented,
}
