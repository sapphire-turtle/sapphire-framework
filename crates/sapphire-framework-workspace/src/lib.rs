pub mod app_dirs;
pub mod args;
pub mod config;
pub mod context;
pub mod embed;
pub mod indexer;
pub mod logging;
pub mod vectors;
pub mod workspace;
pub mod workspace_state;

mod error;
#[cfg(test)]
mod test_env;

pub use app_dirs::AppKind;
#[allow(deprecated)]
pub use args::WorkspaceArgs;
pub use error::{Error, Result};

// Re-exported so apps can depend on this crate alone: apps build their CLI with
// clap, and `context` resolves platform directories through
// corundum-framework-platform's `dirs` (issues #128/#129), which knows a phone's
// sandbox too. Apps that depend on this crate alone get the same clap/serde
// versions and the same directories it builds with.
pub use clap;
pub use corundum_framework_platform::dirs;
pub use serde;

pub use config::{HybridConfig, RetrieveConfig, VectorDb};
pub use context::{
    AppContext, DEFAULT_WORKSPACE_NAME, MAX_PROTOCOL_PREFIX, WORKSPACES_DIR, default_workspace_dir,
    workspaces_dir,
};
pub use embed::{EmbedProvider, EmbedSource};
pub use indexer::{
    IndexHook, SyncReport, SyncWithHookError, indexable_extensions, is_image_path,
    is_in_indexed_dir, is_indexable_path, path_to_doc_id, sync_workspace,
    sync_workspace_full_with_hook, sync_workspace_incremental, sync_workspace_with_hook,
};
pub use sapphire_bridge_api::EmbedModelInfo;
pub use workspace::Workspace;
pub use workspace::{DEFAULT_WORKSPACE_MARKER, path_uuid};
pub use workspace_state::{
    DEVICES_DIR, DbInfo, EmbedPolicy, PROTECTED_DIRS, RetrieveParams, SearchMode, WorkspaceState,
};

// Re-export sapphire-retrieve public API so callers can use a single dependency.
/// Retrieve cache schema version. Retained for API compatibility with the
/// retired SQLite backend; the pure-Rust redb backend manages its own on-disk
/// format, so this is always `0`.
pub const RETRIEVE_SCHEMA_VERSION: i32 = 0;
pub use sapphire_retrieve::{
    Document, Embedder, Error as RetrieveError, FileSearchResult, FtsQuery, HybridQuery,
    RetrieveDb, RetrieveStore, VecInfo, VectorQuery, default_hybrid, merge_rrf_files,
};
