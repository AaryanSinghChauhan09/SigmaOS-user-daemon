#![forbid(unsafe_code)]
//! SigmaOS-user-daemon — per-user systemd unit management.
//!
//! Discovers ~/.config/systemd/user units, parses [Unit]/[Service]/
//! [Install] sections, and reports enablement/state via
//! `systemctl --user`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct Unit {
    pub name: String,
    pub description: String,
    pub after: Vec<String>,
    pub wants: Vec<String>,
    pub requires: Vec<String>,
    pub exec_start: Vec<String>,
    pub restart: Option<String>,
    pub wanted_by: Vec<String>,
    pub path: PathBuf,
}

/// Parse a .service unit file (simplified INI).
pub fn parse_unit(text: &str, path: &Path) -> Unit {
    let mut u = Unit {
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        path: path.to_path_buf(),
        ..Default::default()
    };
    let mut section = String::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].to_lowercase();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let k = k.trim().to_lowercase();
        let v = v.trim().to_string();
        match (section.as_str(), k.as_str()) {
            ("unit", "description") => u.description = v,
            ("unit", "after") => u.after = split_list(&v),
            ("unit", "wants") => u.wants = split_list(&v),
            ("unit", "requires") => u.requires = split_list(&v),
            ("service", "execstart") => u.exec_start.push(v),
            ("service", "restart") => u.restart = Some(v),
            ("install", "wantedby") => u.wanted_by = split_list(&v),
            _ => {}
        }
    }
    u
}

fn split_list(v: &str) -> Vec<String> {
    v.split_whitespace().map(str::to_string).collect()
}

/// Scan a user unit dir for .service/.timer/.socket files.
pub fn scan_dir(dir: &Path) -> Vec<Unit> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in rd.flatten() {
        let p = e.path();
        let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
        if !matches!(ext, "service" | "timer" | "socket" | "path") {
            continue;
        }
        if let Ok(t) = std::fs::read_to_string(&p) {
            out.push(parse_unit(&t, &p));
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Default user unit dirs (system + user).
pub fn unit_dirs(home: &Path) -> Vec<PathBuf> {
    vec![
        home.join(".config/systemd/user"),
        PathBuf::from("/etc/systemd/user"),
        PathBuf::from("/usr/lib/systemd/user"),
    ]
}

/// `systemctl --user is-enabled <unit>` state.
pub fn is_enabled(unit: &str) -> Option<String> {
    let out = std::process::Command::new("systemctl")
        .args(["--user", "is-enabled", unit])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// `systemctl --user is-active <unit>` state.
pub fn is_active(unit: &str) -> Option<String> {
    let out = std::process::Command::new("systemctl")
        .args(["--user", "is-active", unit])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Enablement histogram across scanned units.
pub fn enablement_map(units: &[Unit]) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for u in units {
        let st = is_enabled(&u.name).unwrap_or_else(|| "unknown".into());
        *m.entry(st).or_insert(0) += 1;
    }
    m
}

/// Units with no [Install] WantedBy (can't be enabled).
pub fn non_enableable(units: &[Unit]) -> Vec<&Unit> {
    units.iter().filter(|u| u.wanted_by.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_unit_sections() {
        let t = "[Unit]\nDescription=My Daemon\nAfter=network.target\nWants=dbus.service\n\n\
                 [Service]\nExecStart=/usr/bin/mydaemon --flag\nRestart=on-failure\n\n\
                 [Install]\nWantedBy=default.target\n";
        let d = std::env::temp_dir().join(format!("sigmaos-ud-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("mydaemon.service");
        std::fs::write(&p, t).unwrap();
        let u = parse_unit(t, &p);
        assert_eq!(u.name, "mydaemon.service");
        assert_eq!(u.description, "My Daemon");
        assert_eq!(u.after, vec!["network.target"]);
        assert_eq!(u.exec_start.len(), 1);
        assert_eq!(u.restart.as_deref(), Some("on-failure"));
        assert_eq!(u.wanted_by, vec!["default.target"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn scan_dir_finds_units() {
        let d = std::env::temp_dir().join(format!("sigmaos-ud-scan-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.service"), "[Service]\nExecStart=/bin/true\n").unwrap();
        std::fs::write(d.join("b.timer"), "[Timer]\nOnBootSec=1min\n").unwrap();
        std::fs::write(d.join("ignore.txt"), "x").unwrap();
        let v = scan_dir(&d);
        assert_eq!(v.len(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn non_enableable_detected() {
        let u = Unit {
            wanted_by: vec![],
            ..Default::default()
        };
        assert_eq!(non_enableable(&[u]).len(), 1);
    }
}
