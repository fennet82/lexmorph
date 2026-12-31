//! One handler per subcommand; each delegates to the `scan` and `plan` crates and writes through `io::Output`.
pub mod config;
pub mod init;
pub mod languages;
pub mod rename;

use crate::error::Error;
use ::config::Config;
use std::path::{Path, PathBuf};

/// The config's file name, in the project root.
const CONFIG_FILE: &str = "lexmorph.toml";

/// Loads the config at `path`, or the one in the folder `root`; returns where it was too.
///
/// # Errors
///
/// [`Error::Config`] when `root` is not a folder, or the config is missing or invalid.
fn load(root: &Path, path: Option<&Path>) -> Result<(Config, PathBuf), Error> {
    if !root.is_dir() {
        let message = anyhow::anyhow!("{}: not a folder", root.display());
        return Err(Error::Config(message));
    }
    let config_path = path.map_or_else(|| root.join(CONFIG_FILE), Path::to_path_buf);
    if path.is_none() && !config_path.exists() {
        return Err(Error::Config(anyhow::anyhow!(
            "no {CONFIG_FILE} in {}; create one with `lexmorph init --from <word> --to <word>`",
            root.display()
        )));
    }
    let config = Config::load(&config_path).map_err(Error::Config)?;
    Ok((config, config_path))
}
