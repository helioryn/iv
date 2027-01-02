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
    /// The `iv` context drip executable handed to the daemon.
    pub iv_bin: Option<PathBuf>,
    pub updater_enabled: bool,
}

impl DesktopConfig {
    pub fn resolve() -> Result<Self> {
        let bind_host = env::var("IV_BIND").unwrap_or_else(|_| LOOPBACK_HOST.to_string());
        let iv_home = resolve_iv_home();
        let daemon_bin = resolve_daemon_bin()?;
        let ui_dir = resolve_ui_dir()?;
        let iv_bin = resolve_iv_bin(&daemon_bin)?;
        let cfg = Self {
            bind_host,
            iv_home,
            daemon_bin,
            ui_dir,
            iv_bin,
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
        if let Some(iv) = &self.iv_bin {
            if !is_executable(iv) {
                bail!("iv drip binary is not executable at {}", iv.display());
            }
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

    let exe = env::current_exe().ok();
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    find_ui_dir(
        exe.as_deref().and_then(Path::parent),
        &[manifest.join("../../ui/dist")],
    )
    .with_context(|| "UI bundle not found; run `npm run build` in cockpit/ui or set IV_UI_DIR")
}

/// Lookup order: beside the executable, then the bundle resource directory
/// (`resources/ui`, macOS `Resources/ui`, Linux `lib/<id>/ui`), then extra paths.
pub fn find_ui_dir(host_dir: Option<&Path>, extra: &[PathBuf]) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = host_dir {
        candidates.push(dir.join("ui"));
        candidates.push(dir.join("resources").join("ui"));
        candidates.push(dir.join("../Resources/ui"));
        candidates.push(dir.join("../lib/iv-cockpit-desktop/ui"));
        candidates.push(dir.join("../lib/org.helioryn.iv.cockpit/ui"));
    }
    candidates.extend(extra.iter().cloned());
    candidates
        .into_iter()
        .find(|p| p.join("index.html").is_file())
        .and_then(|p| std::path::absolute(p).ok())
}

/// Find the `iv` context drip executable. Without one the daemon still starts and records that
/// the drip is unavailable.
pub fn resolve_iv_bin(daemon_bin: &Path) -> Result<Option<PathBuf>> {
    if let Some(p) = env::var_os("IV_BIN") {
        let path = PathBuf::from(p);
        if is_executable(&path) {
            return Ok(Some(std::path::absolute(path)?));
        }
        bail!(
            "IV_BIN is set but not an executable file: {}",
            path.display()
        );
    }
    let exe = env::current_exe().ok();
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let checkout = manifest.ancestors().nth(3);
    Ok(find_iv_bin(
        exe.as_deref().and_then(Path::parent),
        daemon_bin.parent(),
        checkout,
        env::var_os("PATH").as_deref(),
    ))
}

/// Lookup order: beside the host, the bundle resources, beside the daemon, the `drip/` build of
/// the source checkout, then absolute `PATH` entries.
pub fn find_iv_bin(
    host_dir: Option<&Path>,
    daemon_dir: Option<&Path>,
    checkout: Option<&Path>,
    path_var: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    let name = if cfg!(windows) { "iv.exe" } else { "iv" };
    let mut candidates = Vec::new();
    if let Some(dir) = host_dir {
        candidates.push(dir.join(name));
        candidates.push(dir.join("../Resources").join(name));
        candidates.push(dir.join("../lib/iv-cockpit-desktop").join(name));
    }
    if let Some(dir) = daemon_dir {
        candidates.push(dir.join(name));
    }
    if let Some(root) = checkout.filter(|r| r.join("drip/Cargo.toml").is_file()) {
        let newest = ["release", "debug"]
            .iter()
            .map(|profile| root.join("drip/target").join(profile).join(name))
            .filter(|p| is_executable(p))
            .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok());
        candidates.extend(newest);
    }
    if let Some(path_var) = path_var {
        candidates.extend(
            env::split_paths(path_var)
                .filter(|d| d.is_absolute())
                .map(|d| d.join(name)),
        );
    }
    candidates
        .into_iter()
        .find(|p| is_executable(p))
        .and_then(|p| std::path::absolute(p).ok())
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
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
            iv_bin: None,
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
    fn finds_the_iv_drip_binary() {
        let tmp = tempdir().unwrap();
        let name = if cfg!(windows) { "iv.exe" } else { "iv" };
        let make = |dir: &Path| {
            fs::create_dir_all(dir).unwrap();
            let p = dir.join(name);
            fs::write(&p, b"iv").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
            }
            p
        };
        let root = tmp.path();
        let host = root.join("host");
        fs::create_dir_all(&host).unwrap();
        let on_path = make(&root.join("bin"));
        let path_var = env::join_paths([root.join("bin")]).unwrap();
        let find = || find_iv_bin(Some(&host), None, Some(root), Some(&path_var));
        assert_eq!(find(), Some(on_path));
        let built = make(&root.join("drip/target/debug"));
        fs::write(root.join("drip/Cargo.toml"), b"").unwrap();
        assert_eq!(find(), Some(built));
        let beside = make(&host);
        assert_eq!(find(), Some(beside));
        assert_eq!(find_iv_bin(None, None, None, None), None);
    }

    #[test]
    fn finds_the_ui_beside_the_executable_and_in_bundle_resources() {
        let tmp = tempdir().unwrap();
        let host = tmp.path().join("bin");
        fs::create_dir_all(&host).unwrap();
        let write = |dir: &Path| {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("index.html"), b"<html></html>").unwrap();
        };
        let resources = tmp.path().join("Resources/ui");
        write(&resources);
        let found = find_ui_dir(Some(&host), &[]).unwrap();
        assert!(found.ends_with("Resources/ui"), "{found:?}");
        let beside = host.join("ui");
        write(&beside);
        let found = find_ui_dir(Some(&host), &[]).unwrap();
        assert!(
            found.ends_with("bin/ui") || found.ends_with("ui"),
            "{found:?}"
        );
        assert!(!found.to_string_lossy().contains("Resources"));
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
