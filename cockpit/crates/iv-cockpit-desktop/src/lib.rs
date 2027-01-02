pub mod config;
pub mod daemon;
pub mod loopback;

use anyhow::{Context, Result};
use config::DesktopConfig;
use daemon::DaemonSession;
use loopback::{navigation_allowed, require_loopback_url, token_init_script};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use tauri::{RunEvent, WebviewUrl, WebviewWindowBuilder};

static DAEMON: OnceLock<Mutex<Option<DaemonSession>>> = OnceLock::new();
static STOP: AtomicBool = AtomicBool::new(false);

pub fn run() {
    if let Err(e) = run_app() {
        eprintln!("iv-cockpit-desktop: {e:#}");
        shutdown_global_daemon();
        std::process::exit(1);
    }
}

fn run_app() -> Result<()> {
    install_unix_signal_watch();
    let cfg = DesktopConfig::resolve()?;
    let session = DaemonSession::start(&cfg)?;
    let ui_url = session.ui_url();
    require_loopback_url(&ui_url)?;
    let origin = session.origin();
    let token = session.token.clone();
    let init_script = token_init_script(&origin, &token);
    daemon_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .replace(session);

    let allowed_origin = origin.clone();
    let built = tauri::Builder::default()
        .setup(move |app| {
            let parsed = ui_url
                .parse()
                .with_context(|| format!("parse loopback ui url {ui_url}"))?;
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(parsed))
                .title("IV / The Drip")
                .inner_size(1280.0, 840.0)
                .initialization_script(&init_script)
                .on_navigation(move |url| navigation_allowed(url.as_str(), &allowed_origin))
                .build()?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .context("build tauri app");

    match built {
        Ok(app) => {
            app.run(|_app, event| {
                if matches!(event, RunEvent::Exit | RunEvent::ExitRequested { .. }) {
                    shutdown_global_daemon();
                }
            });
            shutdown_global_daemon();
            Ok(())
        }
        Err(e) => {
            shutdown_global_daemon();
            Err(e)
        }
    }
}

fn daemon_slot() -> &'static Mutex<Option<DaemonSession>> {
    DAEMON.get_or_init(|| Mutex::new(None))
}

fn shutdown_global_daemon() {
    // Hold the slot while shutting down so a concurrent exit waits for the graceful stop.
    let mut guard = daemon_slot().lock().unwrap_or_else(|e| e.into_inner());
    match guard.take() {
        Some(mut session) => {
            let _ = session.shutdown();
        }
        None => daemon::kill_managed_child(),
    }
}

fn install_unix_signal_watch() {
    #[cfg(unix)]
    {
        unsafe {
            libc::signal(libc::SIGTERM, handle_stop_signal as *const () as usize);
            libc::signal(libc::SIGINT, handle_stop_signal as *const () as usize);
        }
        thread::spawn(|| loop {
            if STOP.load(Ordering::SeqCst) {
                shutdown_global_daemon();
                std::process::exit(0);
            }
            thread::sleep(Duration::from_millis(50));
        });
    }
}

#[cfg(unix)]
extern "C" fn handle_stop_signal(_: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

pub fn updater_enabled() -> bool {
    config::UPDATER_ENABLED
}
