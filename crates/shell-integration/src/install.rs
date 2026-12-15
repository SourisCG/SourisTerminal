//! Temporary wrapper installation with restrictive permissions (expanded in Phase 3).

use std::path::PathBuf;

/// Handle to a temporary shell-integration directory.
#[derive(Debug, Clone)]
pub struct IntegrationInstall {
    pub root: PathBuf,
}
