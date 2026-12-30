//! Opt-in integration check. The caller supplies a disposable fixture and owns the resulting tab.
use smooth_platform::arke::Arke;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

#[test]
#[ignore = "requires the installed Arke to be pinned and running on this desktop"]
fn running_arke_groups_with_inherited_pin() {
    use smooth_core::tasks;
    use smooth_platform::{apps, wins};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() };
    let arke = Arke::detect().expect("Arke installation");
    let shortcuts = apps::taskbar_pins();
    let installed = apps::installed();
    let windows = wins::Lister::default().list(false);
    unsafe { CoUninitialize() };
    let apps: Vec<_> = installed.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
    let shared: Vec<_> = installed.iter().map(|a| if a.shared { a.name.as_str() } else { "" }).collect();
    let inherited: Vec<_> = shortcuts.iter().map(|s| s.id.clone()).collect();
    let live: Vec<_> = windows.iter().filter(|(_, aside)| aside.is_none()).map(|(w, _)| w).filter(|w| arke.path().as_os_str().eq_ignore_ascii_case(&w.exe)).collect();
    assert!(!live.is_empty(), "open a normal Arke window first");
    for phase in [&[][..], apps.as_slice()] {
        let mut pins = tasks::mend(&inherited, &shortcuts, phase, &shared[..phase.len()]);
        arke.inherited_pins(&mut pins, phase);
        let pairs: Vec<_> = live.iter().map(|w| (w.hwnd, arke.window_id(&w.aumid, &w.exe, phase).unwrap().to_owned())).collect();
        let tasks = tasks::arrange(&mut vec![], &pins, &pairs, &[]);
        let active: Vec<_> = tasks.iter().filter(|t| !t.windows.is_empty()).collect();
        assert_eq!(active.len(), 1);
        assert!(active[0].pinned && active[0].windows.len() == live.len());
        assert!(!pins.iter().any(|p| p.eq_ignore_ascii_case(tasks::EXPLORER)));
    }
}

#[test]
#[ignore = "opens a real tab in the user's running Arke"]
fn installed_arke_opens_or_selects_the_fixture() {
    let arke = Arke::detect().expect("Arke installation");
    let target = PathBuf::from(std::env::var_os("SMOOTH_ARKE_FIXTURE").expect("provide an absolute test path"));
    let select = std::env::var_os("SMOOTH_ARKE_SELECT").is_some();
    assert!(target.is_absolute() && target.exists() && (target.is_dir() || select));
    let folder = if select { target.parent().unwrap() } else { &target };
    assert!(arke.browse(&target, select), "Arke did not accept the request");
    let end = Instant::now() + Duration::from_secs(6);
    loop {
        let out = Command::new(arke.path()).args(["--api", r#"{"v":1,"cmd":"state"}"#]).output().unwrap();
        assert!(out.status.success());
        let state: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let panes = state["windows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|w| w["active"] == true)
            .flat_map(|w| w["tabs"].as_array().unwrap())
            .filter(|t| t["active"] == true)
            .flat_map(|t| t["panes"].as_array().unwrap())
            .filter(|p| p["active"] == true);
        for p in panes {
            if p["location"]["path"] == folder.to_str().unwrap() && (!select || p["selection"].as_array().is_some_and(|s| s.iter().any(|item| item == target.to_str().unwrap()))) {
                return;
            }
        }
        assert!(Instant::now() < end, "active folder or selection did not match the fixture");
        std::thread::sleep(Duration::from_millis(100));
    }
}
