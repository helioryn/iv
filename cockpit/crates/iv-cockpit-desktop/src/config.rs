use crate::loopback::{require_loopback_host, LOOPBACK_HOST};
use anyhow::{bail, Context, Result};
use std::env;
use std::path::{Path, PathBuf};

/// Auto-updater stays deferred for P3-S6. The desktop host never checks for updates.
pub const UPDATER_ENABLED: bool = false;

#[derive(Debug, Clone)]
pub struct DesktopConfig {
    pub bind_host: String,
    pub iv_home: PathBuf,
    pub daemon_bin: PathBuf,
    pub ui_dir: PathBuf,
    pub updater_enabled: bool,
}

impl DesktopConfig {
    pub fn resolve() -> Result<Self> {
        let bind_host = env::var("IV_BIND").unwrap_or_else(|_| LOOPBACK_HOST.to_string());
        let iv_home = resolve_iv_home();
        let daemon_bin = resolve_daemon_bin()?;
        let ui_dir = resolve_ui_dir()?;
        let cfg = Self {
            bind_host,
            iv_home,
            daemon_bin,
            ui_dir,
            updater_enabled: UPDATER_ENABLED,
        };
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn validate(&self) -> Result<()> {
        require_loopback_host(&self.bind_host)?;
        if self.bind_host != LOOPBACK_HOST {
            bail!(
                "desktop daemon must bind {LOOPBACK_HOST} only, got {}",
                self.bind_host
            );
        }
        if self.updater_enabled {
            bail!("auto-updater is deferred and must stay disabled");
        }
        if !self.daemon_bin.is_file() {
            bail!(
                "iv-cockpitd binary not found at {}",
                self.daemon_bin.display()
            );
        }
        if !self.ui_dir.is_dir() {
            bail!("UI bundle directory not found at {}", self.ui_dir.display());
        }
        if !self.ui_dir.join("index.html").is_file() {
            bail!(
                "UI bundle is missing index.html in {}",
                self.ui_dir.display()
            );
        }
        Ok(())
    }
}

pub fn resolve_iv_home() -> PathBuf {
    if let Ok(p) = env::var("IV_HOME") {
        return PathBuf::from(p);
    }
    env::var("HOME")
        .or_else(|_| env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(".iv")
}

pub fn resolve_daemon_bin() -> Result<PathBuf> {
    if let Ok(p) = env::var("IV_COCKPITD") {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Ok(path);
        }
        bail!("IV_COCKPITD is set but not a file: {}", path.display());
    }

    let mut candidates = Vec::new();
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(daemon_filename()));
            candidates.push(dir.join("iv-cockpitd"));
        }
    }

    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace = manifest
        .parent()
        .and_then(Path::parent)
        .unwrap_or(manifest.as_path());
    candidates.push(workspace.join("target/debug").join(daemon_filename()));
    candidates.push(workspace.join("target/release").join(daemon_filename()));

    candidates
        .into_iter()
        .find(|p| p.is_file())
        .with_context(|| {
            "iv-cockpitd not found; build it with `cargo build -p iv-cockpitd` or set IV_COCKPITD"
        })
}

pub fn resolve_ui_dir() -> Result<PathBuf> {
    if let Ok(p) = env::var("IV_UI_DIR") {
        let path = PathBuf::from(p);
        if path.join("index.html").is_file() {
            return Ok(path);
        }
        bail!(
            "IV_UI_DIR is set but missing index.html: {}",
            path.display()
        );
    }

    let mut candidates = Vec::new();
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("ui"));
            candidates.push(dir.join("../Resources/ui"));
            candidates.push(dir.join("../lib/iv-cockpit-desktop/ui"));
        }
    }

    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    candidates.push(manifest.join("../../ui/dist"));

    candidates
        .into_iter()
        .find(|p| p.join("index.html").is_file())
        .with_context(|| "UI bundle not found; run `npm run build` in cockpit/ui or set IV_UI_DIR")
}

fn daemon_filename() -> &'static str {
    if cfg!(windows) {
        "iv-cockpitd.exe"
    } else {
        "iv-cockpitd"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn stub_config(dir: &Path) -> DesktopConfig {
        let daemon = dir.join(daemon_filename());
        fs::write(&daemon, b"stub").unwrap();
        let ui = dir.join("ui");
        fs::create_dir_all(&ui).unwrap();
        fs::write(ui.join("index.html"), b"<html></html>").unwrap();
        DesktopConfig {
            bind_host: LOOPBACK_HOST.to_string(),
            iv_home: dir.join("iv-home"),
            daemon_bin: daemon,
            ui_dir: ui,
            updater_enabled: false,
        }
    }

    #[test]
    fn default_config_is_loopback_and_updater_off() {
        let tmp = tempdir().unwrap();
        let cfg = stub_config(tmp.path());
        cfg.validate().unwrap();
        assert_eq!(cfg.bind_host, "127.0.0.1");
        assert!(!cfg.updater_enabled);
        const { assert!(!UPDATER_ENABLED) };
    }

    #[test]
    fn rejects_non_loopback_bind() {
        let tmp = tempdir().unwrap();
        let mut cfg = stub_config(tmp.path());
        cfg.bind_host = "0.0.0.0".into();
        let err = cfg.validate().unwrap_err().to_string();
        assert!(err.contains("non-loopback") || err.contains("127.0.0.1"));
    }

    #[test]
    fn rejects_enabled_updater() {
        let tmp = tempdir().unwrap();
        let mut cfg = stub_config(tmp.path());
        cfg.updater_enabled = true;
        let err = cfg.validate().unwrap_err().to_string();
        assert!(err.contains("updater"));
    }
}
