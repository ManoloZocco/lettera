/// Where the releases live: installers, updater manifests and the ambient
/// sounds share the code's repo.
pub(crate) const RELEASES_DOWNLOAD_URL: &str = "https://github.com/ManoloZocco/Lettera/releases/download";
pub(crate) const RELEASES_API_URL: &str = "https://api.github.com/repos/ManoloZocco/Lettera/releases";

pub mod ambient;
pub mod clipboard;
pub mod compile;
pub mod diagnostics;
pub mod export;
pub mod files;
pub mod fonts;
pub mod images;
pub mod import;
pub mod menu;
pub mod print;
pub mod search;
pub mod settings;
pub mod text_codec;
pub mod thesaurus;
pub mod updates;

