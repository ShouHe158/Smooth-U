//! File-manager actions only. Explorer still owns the desktop, taskbar and shell namespaces.
//! See Koimsurai/Arke docs/integration.md (v1). Run blocking commands on a worker.
use crate::util;
use serde_json::{json, Value};
use smooth_core::tasks::EXPLORER;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::{Command, Stdio};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

const APP_ID: &str = "Koimsurai.Arke";
const INSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{3593FF9D-559F-4CAF-98F5-21A310C846D4}_is1";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Arke(PathBuf);

/// Only normal filesystem paths. In particular do not navigate to a device or a shell URI.
pub fn filesystem(path: &Path) -> bool {
    path.is_absolute() && matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_) | Prefix::UNC(_, _)))
}

fn request(path: &Path, reveal: bool) -> Option<Value> {
    if !filesystem(path) {
        return None;
    }
    // An ordinary file argument to arke.exe may execute it. Select the leaf in its
    // parent instead, including for archives, shortcuts and subdirectories.
    if reveal {
        if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
            return Some(json!({"v":1, "cmd":"open", "path":parent.to_str()?, "new_tab":true, "select":[name.to_str()?]}));
        }
    }
    Some(json!({"v":1, "cmd":"open", "path":path.to_str()?, "new_tab":true}))
}

impl Arke {
    /// The installer's location avoids guessing a drive or searching PATH for an executable.
    pub fn detect() -> Option<Self> {
        [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER].into_iter().find_map(|root| {
            let dir = util::reg_text(root, INSTALL, "InstallLocation")?;
            let exe = Path::new(dir.trim_matches('"')).join("arke.exe");
            let local = matches!(exe.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)));
            (local && exe.is_absolute() && exe.is_file()).then_some(Self(exe))
        })
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    fn owns(&self, id: &str) -> bool {
        id.eq_ignore_ascii_case(APP_ID) || self.0.as_os_str().eq_ignore_ascii_case(id)
    }

    // Windows may return pins before AppsFolder is ready. Both pins and live windows
    // must use the same ID in either phase, even with a renamed Start shortcut.
    fn app_id<'a>(&'a self, apps: &[(&'a str, &str)]) -> &'a str {
        apps.iter().find(|a| a.0.eq_ignore_ascii_case(APP_ID)).or_else(|| apps.iter().find(|a| self.owns(a.0) || self.owns(a.1))).map_or_else(|| self.path().to_str().unwrap_or(APP_ID), |a| a.0)
    }

    pub fn window_id<'a>(&'a self, aumid: &str, exe: &str, apps: &[(&'a str, &str)]) -> Option<&'a str> {
        (self.owns(exe) || (exe.is_empty() && self.owns(aumid))).then(|| self.app_id(apps))
    }

    /// Only transform the inherited list. Custom pins and Explorer windows keep their identities.
    pub fn inherited_pins(&self, pins: &mut Vec<String>, apps: &[(&str, &str)]) {
        let id = self.app_id(apps);
        let mut seen = false;
        pins.retain_mut(|pin| {
            if pin.eq_ignore_ascii_case(EXPLORER) || pin.eq_ignore_ascii_case(id) || self.owns(pin) {
                if seen {
                    return false;
                }
                seen = true;
                *pin = id.to_owned();
            }
            true
        });
    }

    pub fn home(&self, new_window: bool) -> bool {
        let mut cmd = Command::new(&self.0);
        if new_window {
            cmd.arg("--new-window");
        }
        cmd.spawn().is_ok()
    }

    /// Original Explorer maintenance and elevated launches deliberately bypass this helper.
    pub fn launch(&self, id: &str, target: &str, new_window: bool) -> bool {
        if self.owns(id) || self.owns(target) || id.eq_ignore_ascii_case(EXPLORER) {
            self.home(new_window)
        } else {
            let path = Path::new(id);
            filesystem(path) && path.is_dir() && navigate(Some(self), id, false)
        }
    }

    pub fn browse(&self, path: &Path, reveal: bool) -> bool {
        request(path, reveal).is_some_and(|q| self.send(&q).unwrap_or(false))
    }

    fn send(&self, query: &Value) -> std::io::Result<bool> {
        let mut child = Command::new(&self.0).args(["--api", "-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).spawn()?;
        // Drop the pipe before waiting. No shell quoting, and no personal paths in the command line.
        let written = child.stdin.take().unwrap().write_all(query.to_string().as_bytes());
        let output = child.wait_with_output()?;
        written?;
        let accepted = serde_json::from_slice::<Value>(&output.stdout).is_ok_and(|r| r["v"] == 1 && r["ok"] == true);
        Ok(output.status.success() && accepted)
    }
}

/// For a pasted path, the caller checks metadata first and never opens a file as a program.
pub fn navigate(arke: Option<&Arke>, path: &str, reveal: bool) -> bool {
    let p = Path::new(path);
    if !filesystem(p) || path.contains(['"', '\0']) {
        return false;
    }
    if arke.is_some_and(|a| a.browse(p, reveal)) {
        return true;
    }
    if reveal && p.file_name().is_some() {
        util::reveal(path)
    } else if arke.is_some() {
        // An unavailable Arke might still be registered as the default folder handler.
        std::env::var_os("SystemRoot").is_some_and(|root| Command::new(PathBuf::from(root).join("explorer.exe")).arg(path).spawn().is_ok())
    } else {
        util::open(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reveal_selects_a_leaf_in_a_new_tab() {
        for leaf in ["运行 我.exe", "链接.lnk", "a & b.zip", "子目录", "a,#'%.txt"] {
            let path = Path::new(r"C:\测试 folder").join(leaf);
            assert_eq!(request(&path, true).unwrap(), json!({"v":1,"cmd":"open","path":r"C:\测试 folder","new_tab":true,"select":[leaf]}));
        }
        assert_eq!(request(Path::new(r"\\host\share\dir\测试.txt"), true).unwrap()["path"], r"\\host\share\dir");
    }

    #[test]
    fn roots_and_directories_open_without_select() {
        for root in [r"C:\", r"\\host\share\"] {
            assert_eq!(request(Path::new(root), true).unwrap(), json!({"v":1,"cmd":"open","path":root,"new_tab":true}));
        }
        assert_eq!(request(Path::new(r"D:\测试"), false).unwrap()["path"], r"D:\测试");
        for s in ["", "C:", "C:relative", r"\relative", "taskmgr.exe", "ms-settings:", "https://example.org", r"\\.\COM1", r"\\?\GLOBALROOT\Device"] {
            assert!(request(Path::new(s), false).is_none(), "{s}");
        }
    }

    #[test]
    fn pin_and_window_share_the_same_id_before_and_after_app_discovery() {
        let exe = r"C:\Apps\Arke\arke.exe";
        let arke = Arke(exe.into());
        for (apps, expected) in [(vec![], exe), (vec![("Alias", exe)], "Alias"), (vec![("Alias", exe), (APP_ID, exe)], APP_ID)] {
            let mut pins = vec![EXPLORER.to_owned(), APP_ID.to_owned(), exe.to_owned()];
            arke.inherited_pins(&mut pins, &apps);
            assert_eq!(pins, [expected]);
            assert_eq!(arke.window_id("", r"c:\apps\arke\ARKE.EXE", &apps), Some(expected));
            assert_eq!(arke.window_id(APP_ID, "", &apps), Some(expected));
            assert_eq!(arke.window_id(EXPLORER, r"C:\Windows\explorer.exe", &apps), None);
        }
    }

    #[test]
    fn inherited_pins_use_one_arke_icon() {
        let a = Arke(r"C:\Apps\Arke\arke.exe".into());
        let mut pins = [EXPLORER, "another", APP_ID, r"c:\apps\arke\ARKE.EXE", "ExplorerTool"].map(String::from).to_vec();
        a.inherited_pins(&mut pins, &[(APP_ID, "")]);
        assert_eq!(pins, [APP_ID, "another", "ExplorerTool"]);
        assert!(!a.owns(r"C:\Other\arke.exe"));
        assert!(!a.owns("ArkeTools"));
    }
}
