use super::*;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{COLORREF, POINT};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;

#[test]
fn no_focus_steal() {
    let a = StartOrigin { window: 5, pid: 1, input: 7, may_retry: true };
    assert!(a.can_return(7));
    assert!(a.can_return(0));
    assert!(!a.can_return(9));
}

// A separate process is essential: the fullscreen detector ignores our own
// windows. Use only the fixture's own HWNDs. No system-wide key presses.
#[test]
#[ignore = "interactive Windows desktop, run alone with an empty SMOOTH_HOME"]
fn borderless_start() -> Result<()> {
    use windows::Win32::UI::HiDpi::*;
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    if std::env::var_os("SMOOTH_GAME_FIXTURE").is_some() {
        let name = HSTRING::from(format!("Smooth borderless test {}", std::process::id()));
        let m = util::monitors().remove(0);
        unsafe {
            let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_LAYERED, w!("STATIC"), &name, WS_POPUP, m.x, m.y, m.w, m.h, None, None, None, None)?;
            SetLayeredWindowAttributes(h, COLORREF(0), 1, LWA_ALPHA)?;
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(6) && IsWindow(Some(h)).as_bool() {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        return Ok(());
    }
    assert!(std::env::var_os("SMOOTH_HOME").is_some() && !util::data_dir().exists());
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
    }
    let _queue =
        unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })? };
    unsafe {
        windows::Win32::System::Ole::OleInitialize(None)?;
    }
    let mut app = App::new(Run { hands_off: true, screens: 1, ..Run::default() })?;
    app.st.cfg.general.replace_taskbar = false;
    // Drive the handler directly without installing global keyboard hooks.
    app.st.cfg.general.win_key = false;
    app.st.cfg.general.alt_tab = false;
    app.st.cfg.general.media_keys = false;
    app.st.cfg.general.clips_key = false;
    app.st.cfg.games.step_aside = true;
    let mut child =
        std::process::Command::new(std::env::current_exe().unwrap()).env("SMOOTH_GAME_FIXTURE", "1").args(["--exact", "app::fullscreen_tests::borderless_start", "--ignored"]).spawn().unwrap();
    let name = HSTRING::from(format!("Smooth borderless test {}", child.id()));
    let start = Instant::now();
    let h = loop {
        if let Ok(h) = unsafe { FindWindowW(w!("STATIC"), &name) } {
            if wins::pid(h) == child.id() && wins::fullscreen(util::id(h)).is_some() {
                break util::id(h);
            }
        }
        assert!(start.elapsed() < Duration::from_secs(3), "borderless window not detected");
        std::thread::sleep(Duration::from_millis(10));
    };
    let input = app.screens[0].input;
    let pt = POINT { x: app.screens[0].m.x + 15, y: app.screens[0].m.y + 15 };
    wins::front(h);
    std::thread::sleep(Duration::from_millis(60));
    app.st.cfg.games.exes.push(std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned());
    for mode in ["outside click", "escape", "win"] {
        assert_eq!(wins::foreground(), h, "fixture must have focus");
        app.windows();
        app.look_around();
        assert!(app.game && !keys::WIN_ONLY.load(Relaxed));
        assert!(!unsafe { IsWindowVisible(util::hwnd(input)).as_bool() });
        app.run.hands_off = false;
        app.key(keys::Key::Win);
        app.settle();
        app.check_start_focus();
        assert!(app.panel() == Some(&What::Start));
        assert!(unsafe { IsWindowVisible(util::hwnd(input)).as_bool() });
        assert_eq!(wins::foreground(), input, "Start needs keyboard focus");
        assert_eq!(unsafe { util::id(WindowFromPoint(pt)) }, input);
        match mode {
            "outside click" => {
                app.event(Ev::Press(input, win::Button::Left, pt.x, pt.y));
                assert!(app.panel().is_some());
                app.event(Ev::Release(input, win::Button::Left, pt.x, pt.y));
            }
            "escape" => app.event(Ev::Key(VK_ESCAPE.0)),
            _ => app.key(keys::Key::Win),
        }
        app.run.hands_off = true;
        app.settle();
        assert!(app.panel().is_none() && app.start_origin.is_none() && !app.screens[0].dismiss_outside);
        std::thread::sleep(Duration::from_millis(45));
        assert_eq!(wins::foreground(), h, "focus after {mode}");
        assert_ne!(unsafe { util::id(WindowFromPoint(pt)) }, input);
        assert!(!unsafe { IsIconic(util::hwnd(h)).as_bool() });
        println!("{mode}: returned to borderless fixture without minimizing");
    }
    wins::close(h);
    assert!(child.wait().unwrap().success());
    Ok(())
}
