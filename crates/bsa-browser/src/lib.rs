//! BSA Browser GUI/application library — the modules are shared between the
//! binary and integration tests.

pub mod archive_nodes;
pub mod common;
pub mod compare;
pub mod compare_entry;
pub mod dialogs;
pub mod extract;
pub mod filter;
pub mod platform;
pub mod preview;
pub mod preview_decode;
pub mod search;
pub mod settings;
pub mod sorting;

/// Port of the C# application version (`Application.ProductVersion`, the
/// repo's VERSION file) used by the About box and the update check.
pub const APP_VERSION: &str = "1.17.0";
