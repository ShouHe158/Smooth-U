//! Interactive opt-in test for the --try contract, including an optional Argus child monitor.
use smooth_platform::{taskbar, util};
use std::process::Command;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, FindWindowW, GetWindowThreadProcessId, IsWindowVisible};

#[test]
#[ignore = "shows an interactive preview on the current Windows desktop"]
fn preview_keeps_taskbar_and_monitors() {
    let exe = std::env::var_os("SMOOTH_PREVIEW_EXE").unwrap_or_else(|| env!("CARGO_BIN_EXE_smooth").into());
    let dir = std::env::temp_dir().join(format!("smooth-preview-{}-{}", std::process::id(), util::now()));
    std::fs::create_dir(&dir).unwrap();
    let snapshot = || unsafe {
        let bar = FindWindowW(w!("Shell_TrayWnd"), None).unwrap();
        let argus = FindWindowExW(Some(bar), None, w!("ArgusTaskbarMonitor"), None).ok();
        let work: Vec<_> = util::monitors().iter().map(|m| taskbar::work_area(m.id)).collect();
        (bar, IsWindowVisible(bar).as_bool(), argus.map(|h| (h, IsWindowVisible(h).as_bool())), work)
    };
    let before = snapshot();
    assert!(before.1 && !before.3.is_empty());
    eprintln!("Native bar visible. Argus monitor visible = {:?}", before.2.map(|v| v.1));
    let command = |option: &str| {
        let mut c = Command::new(&exe);
        c.arg(option).env("SMOOTH_HOME", &dir).env_remove("SMOOTH_TEST").env("CLAUDE_CONFIG_DIR", dir.join("claude")).env("CODEX_HOME", dir.join("codex"));
        c
    };
    let mut app = command("--try").spawn().unwrap();
    let mut visible = false;
    let mut unchanged = true;
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until && app.try_wait().unwrap().is_none() {
        std::thread::sleep(Duration::from_millis(100));
        unsafe {
            let mut after = None;
            while let Ok(window) = FindWindowExW(None, after, w!("SmoothShell"), None) {
                let mut pid = 0;
                GetWindowThreadProcessId(window, Some(&mut pid));
                visible |= pid == app.id() && IsWindowVisible(window).as_bool();
                after = Some(window);
            }
        }
        unchanged &= before == snapshot() && !dir.join("taskbar.txt").exists();
    }
    let was_running = app.try_wait().unwrap().is_none();
    let quit = command("--quit").status().unwrap();
    assert!(was_running && quit.success() && app.try_wait().unwrap().is_some_and(|s| s.success()));
    assert!(visible && unchanged && before == snapshot());
    assert!(!dir.join("crash.txt").exists() && !dir.join("taskbar.txt").exists());
}
