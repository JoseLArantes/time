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
    let autostart_name = paths
        .autostart_path
        .file_name()
        .expect("autostart file name")
        .to_string_lossy();
    assert!(autostart_name.to_ascii_lowercase().contains("time"));
    assert!(paths.autostart_path.parent().is_some());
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

    let err = write_secure_file(&blocker.join("out.txt"), b"data").expect_err("write under file");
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
