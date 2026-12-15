use std::fs;
#[cfg(unix)]
use std::fs::OpenOptions;
#[cfg(unix)]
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

/// Resolved filesystem paths for Time's state, configuration, and OS autostart manifest.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub config_path: PathBuf,
    pub db_path: PathBuf,
    pub token_path: PathBuf,
    pub pid_path: PathBuf,
    pub log_path: PathBuf,
    pub autostart_path: PathBuf,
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

        let home = resolve_home_dir()?;
        let autostart_path = default_autostart_path(&home);

        Ok(Self {
            config_path: data_dir.join("config.toml"),
            db_path: data_dir.join("time.db"),
            token_path: data_dir.join("api_token"),
            pid_path: data_dir.join("time.pid"),
            log_path: data_dir.join("time.log"),
            data_dir,
            autostart_path,
        })
    }

    /// Ensures the data directory exists with restrictive permissions (`0700` on Unix).
    pub fn ensure_dirs(&self) -> Result<(), ConfigError> {
        ensure_secure_dir(&self.data_dir)
    }
}

fn resolve_home_dir() -> Result<PathBuf, ConfigError> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|val| !val.is_empty())
        .map(PathBuf::from)
        .ok_or(ConfigError::MissingHomeDir)
}

fn default_data_dir() -> Result<PathBuf, ConfigError> {
    let home = resolve_home_dir()?;

    if cfg!(target_os = "macos") {
        Ok(home
            .join("Library")
            .join("Application Support")
            .join("time"))
    } else if cfg!(target_os = "windows") {
        let base = std::env::var_os("LOCALAPPDATA")
            .filter(|val| !val.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData").join("Local"));
        Ok(base.join("time"))
    } else {
        let base = std::env::var_os("XDG_DATA_HOME")
            .filter(|val| !val.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local").join("share"));
        Ok(base.join("time"))
    }
}

fn default_autostart_path(home: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        home.join("Library")
            .join("LaunchAgents")
            .join("com.time.tracker.plist")
    } else if cfg!(target_os = "windows") {
        let appdata = std::env::var_os("APPDATA")
            .filter(|val| !val.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData").join("Roaming"));
        appdata
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup")
            .join("Time.cmd")
    } else {
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|val| !val.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        config_home
            .join("systemd")
            .join("user")
            .join("time.service")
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

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn resolves_explicit_data_dir_and_creates_token() {
        let dir = tempdir().expect("tempdir");
        let paths = AppPaths::resolve(Some(dir.path())).expect("paths");
        assert_eq!(paths.data_dir, dir.path());
        assert_eq!(paths.config_path, dir.path().join("config.toml"));
        assert_eq!(paths.db_path, dir.path().join("time.db"));

        let cfg = load_or_create_config(&paths).expect("config");
        assert!(cfg.is_loopback_host());
        assert_eq!(cfg.port, DEFAULT_PORT);

        let token1 = load_or_create_token(&paths).expect("token1");
        let token2 = load_or_create_token(&paths).expect("token2");
        assert_eq!(token1.len(), 64);
        assert_eq!(token1, token2);
    }

    #[test]
    fn default_config_has_expected_values_and_loopback_detection() {
        let cfg = Config::default();
        assert_eq!(cfg.host, "127.0.0.1");
        assert_eq!(cfg.port, DEFAULT_PORT);
        assert_eq!(cfg.heartbeat_interval_secs, 5);
        assert_eq!(cfg.idle_threshold_secs, 120);
        assert_eq!(cfg.max_merge_gap_secs, 30);
        assert_eq!(cfg.allowed_origins.len(), 4);
        assert!(cfg.is_loopback_host());

        let mut custom = cfg.clone();
        custom.host = "localhost".to_string();
        assert!(custom.is_loopback_host());
        custom.host = "::1".to_string();
        assert!(custom.is_loopback_host());
        custom.host = "0.0.0.0".to_string();
        assert!(!custom.is_loopback_host());
        custom.warn_if_non_loopback();
        cfg.warn_if_non_loopback();
    }

    #[test]
    fn resolve_without_explicit_dir_builds_consistent_paths() {
        let paths = AppPaths::resolve(None).expect("paths");
        assert_eq!(paths.config_path, paths.data_dir.join("config.toml"));
        assert_eq!(paths.db_path, paths.data_dir.join("time.db"));
        assert_eq!(paths.token_path, paths.data_dir.join("api_token"));
        assert_eq!(paths.pid_path, paths.data_dir.join("time.pid"));
        assert_eq!(paths.log_path, paths.data_dir.join("time.log"));
        assert!(paths.autostart_path.to_string_lossy().contains("time"));
    }

    #[test]
    fn ensure_secure_dir_creates_nested_dirs_with_restrictive_permissions() {
        let dir = tempdir().expect("tempdir");
        let nested = dir.path().join("a").join("b");
        ensure_secure_dir(&nested).expect("create nested");
        assert!(nested.is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&nested).expect("meta").permissions().mode() & 0o777;
            assert_eq!(mode, 0o700);
        }
        // Calling again on an existing directory is a no-op apart from re-applying mode.
        ensure_secure_dir(&nested).expect("existing dir");

        let paths = AppPaths {
            data_dir: nested.clone(),
            config_path: nested.join("config.toml"),
            db_path: nested.join("time.db"),
            token_path: nested.join("api_token"),
            pid_path: nested.join("time.pid"),
            log_path: nested.join("time.log"),
            autostart_path: nested.join("autostart"),
        };
        paths.ensure_dirs().expect("ensure_dirs");
    }

    #[test]
    fn write_secure_file_creates_parents_overwrites_and_sets_mode() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("nested").join("secret.txt");

        write_secure_file(&path, b"first").expect("write first");
        assert_eq!(fs::read_to_string(&path).expect("read"), "first");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).expect("meta").permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        write_secure_file(&path, b"second-longer").expect("overwrite");
        assert_eq!(fs::read_to_string(&path).expect("read"), "second-longer");

        set_file_mode_0600(&path).expect("set mode");
        set_file_mode_0600(&dir.path().join("missing.txt")).expect("missing is ok");
    }

    #[test]
    fn load_or_create_config_loads_existing_and_validates_fields() {
        let dir = tempdir().expect("tempdir");
        let paths = AppPaths::resolve(Some(dir.path())).expect("paths");
        paths.ensure_dirs().expect("dirs");

        fs::write(
            &paths.config_path,
            "host = \"0.0.0.0\"\nport = 6000\nheartbeat_interval_secs = 10\nidle_threshold_secs = 60\nmax_merge_gap_secs = 0\nallowed_origins = []\n",
        )
        .expect("write config");

        let cfg = load_or_create_config(&paths).expect("load");
        assert_eq!(cfg.host, "0.0.0.0");
        assert_eq!(cfg.port, 6000);
        assert_eq!(cfg.heartbeat_interval_secs, 10);
        assert_eq!(cfg.idle_threshold_secs, 60);
        assert_eq!(cfg.max_merge_gap_secs, 0);
        assert!(cfg.allowed_origins.is_empty());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&paths.config_path)
                .expect("meta")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
    }

    #[test]
    fn load_or_create_config_rejects_invalid_values_and_toml() {
        let dir = tempdir().expect("tempdir");
        let paths = AppPaths::resolve(Some(dir.path())).expect("paths");
        paths.ensure_dirs().expect("dirs");

        fs::write(&paths.config_path, "heartbeat_interval_secs = 0\n").expect("write");
        let err = load_or_create_config(&paths).expect_err("zero heartbeat");
        assert!(err.to_string().contains("heartbeat_interval_secs"));

        fs::write(&paths.config_path, "max_merge_gap_secs = -1\n").expect("write");
        let err = load_or_create_config(&paths).expect_err("negative gap");
        assert!(err.to_string().contains("max_merge_gap_secs"));

        fs::write(&paths.config_path, "not valid toml = [").expect("write");
        let err = load_or_create_config(&paths).expect_err("bad toml");
        assert!(err
            .to_string()
            .contains("failed to parse configuration TOML"));
    }

    #[test]
    fn token_loading_trims_existing_and_regenerates_blank_token() {
        let dir = tempdir().expect("tempdir");
        let paths = AppPaths::resolve(Some(dir.path())).expect("paths");
        paths.ensure_dirs().expect("dirs");

        fs::write(&paths.token_path, "  abc123  \n").expect("write token");
        assert_eq!(load_or_create_token(&paths).expect("load"), "abc123");

        fs::write(&paths.token_path, "   \n").expect("blank token");
        let regenerated = load_or_create_token(&paths).expect("regenerate");
        assert_eq!(regenerated.len(), 64);
        assert_eq!(
            fs::read_to_string(&paths.token_path).expect("read").trim(),
            regenerated
        );
    }

    #[test]
    fn io_error_paths_are_propagated_as_config_errors() {
        let dir = tempdir().expect("tempdir");
        let blocker = dir.path().join("blocker");
        fs::write(&blocker, "file").expect("blocker");

        let err = ensure_secure_dir(&blocker.join("child")).expect_err("dir under file");
        assert!(matches!(err, ConfigError::Io { .. }));

        let err =
            write_secure_file(&blocker.join("out.txt"), b"data").expect_err("write under file");
        assert!(matches!(err, ConfigError::Io { .. }));

        let dir_config = tempdir().expect("tempdir");
        let paths = AppPaths::resolve(Some(dir_config.path())).expect("paths");
        paths.ensure_dirs().expect("dirs");
        fs::create_dir(&paths.config_path).expect("config dir");
        let err = load_or_create_config(&paths).expect_err("config path is dir");
        assert!(matches!(err, ConfigError::Io { .. }));

        let dir_token = tempdir().expect("tempdir");
        let paths = AppPaths::resolve(Some(dir_token.path())).expect("paths");
        paths.ensure_dirs().expect("dirs");
        fs::create_dir(&paths.token_path).expect("token dir");
        let err = load_or_create_token(&paths).expect_err("token path is dir");
        assert!(matches!(err, ConfigError::Io { .. }));
    }
}
