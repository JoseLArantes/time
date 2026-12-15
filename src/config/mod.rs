use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::error::ConfigError;

/// Default local REST API port.
pub const DEFAULT_PORT: u16 = 5600;

/// Runtime configuration for the Time daemon and CLI.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub heartbeat_interval_secs: u64,
    pub idle_threshold_secs: u64,
    pub max_merge_gap_secs: i64,
    pub allowed_origins: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: DEFAULT_PORT,
            heartbeat_interval_secs: 5,
            idle_threshold_secs: 120,
            max_merge_gap_secs: 30,
            allowed_origins: vec![
                "http://localhost:3000".to_string(),
                "http://127.0.0.1:3000".to_string(),
                "http://localhost:5173".to_string(),
                "http://127.0.0.1:5173".to_string(),
            ],
        }
    }
}

impl Config {
    /// Returns true when the configured host is a loopback address.
    pub fn is_loopback_host(&self) -> bool {
        matches!(self.host.as_str(), "127.0.0.1" | "::1" | "localhost")
    }

    /// Emits a warning if the server is configured to bind outside localhost.
    pub fn warn_if_non_loopback(&self) {
        if !self.is_loopback_host() {
            warn!(
                host = %self.host,
                "API server is configured to bind outside loopback; activity data may be exposed on the network"
            );
        }
    }
}

/// Resolved filesystem paths for Time's state, configuration, and launchd plist.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub config_path: PathBuf,
    pub db_path: PathBuf,
    pub token_path: PathBuf,
    pub pid_path: PathBuf,
    pub log_path: PathBuf,
    pub launchd_plist_path: PathBuf,
}

impl AppPaths {
    /// Resolves application paths from an explicit data directory, `TIME_DATA_DIR`, or OS defaults.
    pub fn resolve(explicit_data_dir: Option<&Path>) -> Result<Self, ConfigError> {
        let data_dir = match explicit_data_dir {
            Some(dir) => dir.to_path_buf(),
            None => match std::env::var_os("TIME_DATA_DIR") {
                Some(val) if !val.is_empty() => PathBuf::from(val),
                _ => default_data_dir()?,
            },
        };

        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or(ConfigError::MissingHomeDir)?;

        let launchd_plist_path = home
            .join("Library")
            .join("LaunchAgents")
            .join("com.time.tracker.plist");

        Ok(Self {
            config_path: data_dir.join("config.toml"),
            db_path: data_dir.join("time.db"),
            token_path: data_dir.join("api_token"),
            pid_path: data_dir.join("time.pid"),
            log_path: data_dir.join("time.log"),
            data_dir,
            launchd_plist_path,
        })
    }

    /// Ensures the data directory exists with `0700` permissions.
    pub fn ensure_dirs(&self) -> Result<(), ConfigError> {
        ensure_secure_dir(&self.data_dir)
    }
}

fn default_data_dir() -> Result<PathBuf, ConfigError> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or(ConfigError::MissingHomeDir)?;

    if cfg!(target_os = "macos") {
        Ok(home
            .join("Library")
            .join("Application Support")
            .join("time"))
    } else {
        Ok(home.join(".local").join("share").join("time"))
    }
}

/// Creates a directory (if missing) and sets its permissions to `0700` on Unix.
pub fn ensure_secure_dir(path: &Path) -> Result<(), ConfigError> {
    if !path.exists() {
        fs::create_dir_all(path).map_err(|source| ConfigError::Io {
            path: path.display().to_string(),
            source,
        })?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o700);
        fs::set_permissions(path, perms).map_err(|source| ConfigError::Io {
            path: path.display().to_string(),
            source,
        })?;
    }
    Ok(())
}

/// Writes a file atomically/directly with `0600` permissions on Unix.
pub fn write_secure_file(path: &Path, contents: &[u8]) -> Result<(), ConfigError> {
    if let Some(parent) = path.parent() {
        ensure_secure_dir(parent)?;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
            .map_err(|source| ConfigError::Io {
                path: path.display().to_string(),
                source,
            })?;
        file.write_all(contents).map_err(|source| ConfigError::Io {
            path: path.display().to_string(),
            source,
        })?;
    }

    #[cfg(not(unix))]
    {
        fs::write(path, contents).map_err(|source| ConfigError::Io {
            path: path.display().to_string(),
            source,
        })?;
    }

    set_file_mode_0600(path)?;
    Ok(())
}

/// Enforces `0600` permissions on an existing file on Unix.
pub fn set_file_mode_0600(path: &Path) -> Result<(), ConfigError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if path.exists() {
            let perms = fs::Permissions::from_mode(0o600);
            fs::set_permissions(path, perms).map_err(|source| ConfigError::Io {
                path: path.display().to_string(),
                source,
            })?;
        }
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Loads `config.toml` or writes a default configuration file with `0600` permissions.
pub fn load_or_create_config(paths: &AppPaths) -> Result<Config, ConfigError> {
    paths.ensure_dirs()?;

    if paths.config_path.exists() {
        set_file_mode_0600(&paths.config_path)?;
        let raw = fs::read_to_string(&paths.config_path).map_err(|source| ConfigError::Io {
            path: paths.config_path.display().to_string(),
            source,
        })?;
        let cfg: Config = toml::from_str(&raw)?;
        if cfg.heartbeat_interval_secs == 0 {
            return Err(ConfigError::Invalid(
                "heartbeat_interval_secs must be greater than 0".to_string(),
            ));
        }
        if cfg.max_merge_gap_secs < 0 {
            return Err(ConfigError::Invalid(
                "max_merge_gap_secs must be non-negative".to_string(),
            ));
        }
        cfg.warn_if_non_loopback();
        Ok(cfg)
    } else {
        let cfg = Config::default();
        let serialized = toml::to_string_pretty(&cfg)?;
        write_secure_file(&paths.config_path, serialized.as_bytes())?;
        Ok(cfg)
    }
}

/// Loads the per-installation bearer token or generates a new 256-bit random hex token (`0600`).
pub fn load_or_create_token(paths: &AppPaths) -> Result<String, ConfigError> {
    paths.ensure_dirs()?;

    if paths.token_path.exists() {
        set_file_mode_0600(&paths.token_path)?;
        let raw = fs::read_to_string(&paths.token_path).map_err(|source| ConfigError::Io {
            path: paths.token_path.display().to_string(),
            source,
        })?;
        let token = raw.trim().to_string();
        if !token.is_empty() {
            return Ok(token);
        }
    }

    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    let token = hex::encode(bytes);
    write_secure_file(&paths.token_path, format!("{token}\n").as_bytes())?;
    Ok(token)
}
