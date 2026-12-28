use iv_cockpit_desktop::config::DesktopConfig;
use iv_cockpit_desktop::daemon::{process_is_running, DaemonSession};
use iv_cockpit_desktop::loopback::{is_loopback_host, LOOPBACK_HOST};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

fn workspace_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn daemon_bin() -> PathBuf {
    if let Ok(p) = std::env::var("IV_COCKPITD") {
        return PathBuf::from(p);
    }
    let workspace = workspace_dir();
    let debug = workspace.join("target/debug/iv-cockpitd");
    if debug.is_file() {
        return debug;
    }
    let status = Command::new("cargo")
        .args(["build", "-p", "iv-cockpitd", "--locked"])
        .current_dir(&workspace)
        .status()
        .expect("build iv-cockpitd");
    assert!(status.success(), "failed to build iv-cockpitd");
    debug
}

fn write_ui(dir: &Path) -> PathBuf {
    let ui = dir.join("ui");
    std::fs::create_dir_all(&ui).unwrap();
    std::fs::write(
        ui.join("index.html"),
        "<!doctype html><title>IV / The Drip</title>",
    )
    .unwrap();
    ui
}

fn test_config(home: &Path) -> DesktopConfig {
    DesktopConfig {
        bind_host: LOOPBACK_HOST.to_string(),
        iv_home: home.to_path_buf(),
        daemon_bin: daemon_bin(),
        ui_dir: write_ui(home),
        iv_bin: None,
        updater_enabled: false,
    }
}

#[test]
fn desktop_config_refuses_non_loopback() {
    let tmp = tempfile::tempdir().unwrap();
    let mut cfg = test_config(tmp.path());
    cfg.bind_host = "0.0.0.0".into();
    assert!(cfg.validate().is_err());
    cfg.bind_host = "192.168.1.8".into();
    assert!(cfg.validate().is_err());
}

#[test]
fn daemon_starts_on_loopback_and_stops() {
    let tmp = tempfile::tempdir().unwrap();
    let cfg = test_config(tmp.path());
    cfg.validate().unwrap();
    assert!(is_loopback_host(&cfg.bind_host));
    assert!(!cfg.updater_enabled);

    let mut session = DaemonSession::start(&cfg).expect("start daemon");
    assert_eq!(session.bind_host, "127.0.0.1");
    assert!(!session.token.is_empty());
    TcpStream::connect(("127.0.0.1", session.port)).expect("loopback listener");
    session.wait_until_healthy().unwrap();

    let pid = session.pid();
    session.shutdown().unwrap();
    assert!(session.exit_status().is_some_and(|s| s.success()));

    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && process_is_running(pid) {
        std::thread::sleep(Duration::from_millis(40));
    }
    assert!(
        !process_is_running(pid),
        "managed daemon child should exit on shutdown"
    );
    assert!(TcpStream::connect(("127.0.0.1", session.port)).is_err());
}

#[test]
fn drop_shuts_down_managed_daemon() {
    let tmp = tempfile::tempdir().unwrap();
    let cfg = test_config(tmp.path());
    let pid;
    let port;
    {
        let session = DaemonSession::start(&cfg).expect("start daemon");
        pid = session.pid();
        port = session.port;
        TcpStream::connect(("127.0.0.1", port)).unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && process_is_running(pid) {
        std::thread::sleep(Duration::from_millis(40));
    }
    assert!(!process_is_running(pid));
}

#[test]
fn source_never_enables_updater_or_remote_bind() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let conf = std::fs::read_to_string(root.join("tauri.conf.json")).unwrap();
    assert!(conf.contains("\"createUpdaterArtifacts\": false"));
    assert!(!conf.contains("tauri-plugin-updater"));
    assert!(!conf.contains("0.0.0.0"));

    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(!cargo.contains("tauri-plugin-updater"));

    let lib = std::fs::read_to_string(root.join("src/lib.rs")).unwrap();
    assert!(lib.contains("require_loopback_url"));
    assert!(lib.contains("token_init_script"));
    assert!(lib.contains("navigation_allowed"));
    assert!(!iv_cockpit_desktop::updater_enabled());

    let caps = std::fs::read_to_string(root.join("capabilities/default.json")).unwrap();
    assert!(caps.contains("\"permissions\": []"));
    assert!(!caps.contains("core:default"));
    assert!(!caps.contains("shell:"));
    assert!(!caps.contains("http:"));
    assert!(!caps.contains("fs:"));
}

#[test]
fn parent_death_stops_managed_daemon() {
    if std::env::var_os("IV_PDEATH_HELPER").is_some() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.keep();
        let cfg = test_config(&home);
        let session = DaemonSession::start(&cfg).expect("start daemon");
        println!("IV_DAEMON_PID={}", session.pid());
        std::mem::forget(session);
        loop {
            std::thread::sleep(Duration::from_secs(60));
        }
    }

    let mut helper = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "parent_death_stops_managed_daemon",
            "--nocapture",
        ])
        .env("IV_PDEATH_HELPER", "1")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn parent-death helper");

    let stdout = helper.stdout.take().unwrap();
    let reader = std::io::BufReader::new(stdout);
    let mut daemon_pid = None;
    let deadline = Instant::now() + Duration::from_secs(8);
    use std::io::BufRead;
    for line in reader.lines() {
        let line = line.unwrap_or_default();
        if let Some(rest) = line.strip_prefix("IV_DAEMON_PID=") {
            daemon_pid = rest.trim().parse().ok();
            break;
        }
        if Instant::now() > deadline {
            break;
        }
    }
    let daemon_pid = daemon_pid.expect("helper should print daemon pid");
    assert!(process_is_running(daemon_pid));

    let _ = Command::new("kill")
        .args(["-KILL", &helper.id().to_string()])
        .status();
    let _ = helper.wait();

    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline && process_is_running(daemon_pid) {
        std::thread::sleep(Duration::from_millis(40));
    }
    assert!(
        !process_is_running(daemon_pid),
        "daemon child must exit when its parent dies"
    );
}

#[cfg(unix)]
#[test]
fn desktop_passes_the_iv_drip_binary_and_closes_stdin_on_shutdown() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let mut cfg = test_config(tmp.path());
    let script = |name: &str, body: String| {
        let p = tmp.path().join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    };
    let seen = tmp.path().join("seen");
    let closed = tmp.path().join("closed");
    let iv = script("iv", "exit 0".into());
    // A stand-in daemon that ignores SIGTERM, so only the closed stdin pipe can end it.
    let wrapper = script(
        "wrapper",
        format!(
            "echo \"$IV_BIN\" > '{seen}'\ntrap '' TERM\nexec 3<&0\nenv -u IV_COCKPITD_EXIT_ON_STDIN_CLOSE '{daemon}' \"$@\" < /dev/null &\nd=$!\ncat <&3 > /dev/null\necho yes > '{closed}'\nkill -KILL $d",
            seen = seen.display(),
            closed = closed.display(),
            daemon = cfg.daemon_bin.display()
        ),
    );
    cfg.daemon_bin = wrapper;
    cfg.iv_bin = Some(iv.clone());
    let mut session = DaemonSession::start(&cfg).expect("start daemon");
    assert_eq!(
        std::fs::read_to_string(&seen).unwrap().trim(),
        iv.to_str().unwrap()
    );
    session.shutdown().unwrap();
    assert!(closed.exists());
    assert!(session.exit_status().is_some_and(|s| s.success()));
}
