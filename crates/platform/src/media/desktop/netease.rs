//! Use the player's existing accessible controls. Launching cloudmusic.exe
//! with an Orpheus URL would restore its window and take foreground focus.
use super::{util, wins, Button, Desktop};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::core::{w, IUnknown, Interface, GUID};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{IDispatch, IServiceProvider};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::STATE_SYSTEM_UNAVAILABLE;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, OBJID_CLIENT};

// While minimized, Chromium can reparent its render window into a hidden
// top-level widget. A browser belonging to any other process must be ignored.
fn renderers(host: HWND, pid: u32) -> Vec<HWND> {
    let mut views = Vec::new();
    unsafe {
        let mut add = |widget| {
            if wins::pid(widget) == pid {
                if let Ok(view) = FindWindowExW(Some(widget), None, w!("Chrome_RenderWidgetHostHWND"), None) {
                    if wins::pid(view) == pid {
                        views.push(view);
                    }
                }
            }
        };
        if let Ok(cef) = FindWindowExW(Some(host), None, w!("CefBrowserWindow"), None) {
            if let Ok(widget) = FindWindowExW(Some(cef), None, w!("Chrome_WidgetWin_0"), None) {
                add(widget);
            }
        }
        let mut after = None;
        while let Ok(widget) = FindWindowExW(None, after, w!("Chrome_WidgetWin_0"), None) {
            add(widget);
            after = Some(widget);
        }
    }
    views
}

pub(super) fn has_renderer(host: HWND, pid: u32) -> bool {
    !renderers(host, pid).is_empty()
}

fn accessible(view: HWND, id: u32) -> Option<IAccessible> {
    let mut raw = std::ptr::null_mut();
    unsafe {
        AccessibleObjectFromWindow(view, id, &IAccessible::IID, &mut raw).ok()?;
        (!raw.is_null()).then(|| IAccessible::from_raw(raw))
    }
}

// Cold Chromium documents can expose only a stub until an accessibility
// client queries the alert object and the IAccessible2 service.
fn document(view: HWND, deadline: Instant) -> Option<IAccessible> {
    let doc = accessible(view, OBJID_CLIENT.0 as u32)?;
    if unsafe { doc.accChildCount() }.ok()? > 0 {
        return Some(doc);
    }
    let _alert = accessible(view, 1);
    let child = VARIANT::from(0i32);
    unsafe {
        let _ = doc.get_accRole(&child);
        let _ = doc.get_accState(&child);
        if let Ok(provider) = doc.cast::<IServiceProvider>() {
            const IA2: GUID = GUID::from_u128(0xe89f726e_c4f4_4c19_bb19_b647d7fa8478);
            let mut raw = std::ptr::null_mut();
            let hr = (provider.vtable().QueryService)(provider.as_raw(), &IAccessible::IID, &IA2, &mut raw);
            if hr.is_ok() && !raw.is_null() {
                // QueryService transferred one reference. No IA2 methods are needed.
                drop(IUnknown::from_raw(raw));
            }
        }
        let _ = doc.get_accName(&child);
    }
    for _ in 0..6 {
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(80));
        let current = accessible(view, OBJID_CLIENT.0 as u32)?;
        if unsafe { current.accChildCount() }.ok()? > 0 {
            return Some(current);
        }
    }
    None
}

fn children(node: &IAccessible) -> Vec<IAccessible> {
    let mut count = 0;
    unsafe {
        let size = node.accChildCount().unwrap_or_default();
        if !(1..=64).contains(&size) {
            return Vec::new();
        }
        let mut values = vec![VARIANT::default(); size as usize];
        if AccessibleChildren(node, 0, &mut values, &mut count).is_err() {
            return Vec::new();
        }
        values.iter().take(count as usize).filter_map(|v| IDispatch::try_from(v).ok()?.cast().ok()).collect()
    }
}

fn classify(label: &str) -> Option<Button> {
    match label.trim().to_ascii_lowercase().as_str() {
        "pre" | "prev" | "previous" | "上一首" | "上一曲" => Some(Button::Previous),
        "next" | "下一首" | "下一曲" => Some(Button::Next),
        "play" | "播放" => Some(Button::Play),
        "pause" | "暂停" | "暫停" => Some(Button::Pause),
        _ => None,
    }
}

fn button(node: &IAccessible) -> Option<Button> {
    let child = VARIANT::from(0i32);
    let role = unsafe { node.get_accRole(&child) }.ok()?;
    let role = u32::try_from(&role).ok()?;
    if !matches!(role, ROLE_SYSTEM_PUSHBUTTON | ROLE_SYSTEM_BUTTONMENU) {
        return None;
    }
    classify(&unsafe { node.get_accName(&child) }.ok()?.to_string())
}

// Only accept a complete transport row, never an isolated play button in
// a playlist. The centre button's name describes the action it will perform.
fn row(labels: &[Option<Button>]) -> Option<usize> {
    let mut found = labels.windows(3).enumerate().filter_map(|(i, group)| matches!(group, [Some(Button::Previous), Some(Button::Play | Button::Pause), Some(Button::Next)]).then_some(i));
    let index = found.next()?;
    found.next().is_none().then_some(index)
}

fn controls(root: IAccessible, deadline: Instant) -> Option<[IAccessible; 3]> {
    let mut todo = VecDeque::from([(root, 0)]);
    let mut remaining = 900usize;
    while let Some((node, depth)) = todo.pop_front() {
        if Instant::now() >= deadline {
            return None;
        }
        if depth > 17 {
            continue;
        }
        let kids = children(&node);
        remaining = remaining.checked_sub(kids.len())?;
        if kids.len() >= 3 {
            let labels = kids.iter().map(button).collect::<Vec<_>>();
            if let Some(i) = row(&labels) {
                return Some(std::array::from_fn(|j| kids[i + j].clone()));
            }
        }
        todo.extend(kids.into_iter().map(|n| (n, depth + 1)));
    }
    None
}

#[derive(Debug, PartialEq)]
enum Action {
    Press(usize),
    AlreadySet,
}

fn resolve(want: Button, middle: Button) -> Action {
    match want {
        Button::Previous => Action::Press(0),
        Button::Next => Action::Press(2),
        _ if want == middle => Action::Press(1),
        _ => Action::AlreadySet,
    }
}

fn invoke(player: &Desktop, want: Button, deadline: Instant) -> Option<()> {
    let host = player.target()?;
    for view in renderers(host, player.pid) {
        if Instant::now() >= deadline {
            break;
        }
        let Some(keys) = document(view, deadline).and_then(|doc| controls(doc, deadline)) else { continue };
        if player.target() != Some(host) || !renderers(host, player.pid).contains(&view) {
            return None;
        }
        let labels = keys.each_ref().map(button);
        row(&labels)?;
        let Action::Press(index) = resolve(want, labels[1]?) else { return Some(()) };
        let child = VARIANT::from(0i32);
        let state = unsafe { keys[index].get_accState(&child) }.ok()?;
        if u32::try_from(&state).ok()? & STATE_SYSTEM_UNAVAILABLE.0 != 0 || Instant::now() >= deadline {
            return None;
        }
        // Never retry after invoking a button, even if CEF disconnects the
        // proxy during a track change: a retry could skip a second track.
        return unsafe { keys[index].accDoDefaultAction(&child) }.ok();
    }
    None
}

// An unresponsive external COM provider must not stall the media loop or
// accumulate workers. The deadline also prevents stale clicks after timeout.
static BUSY: AtomicBool = AtomicBool::new(false);
struct Permit;
impl Drop for Permit {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

pub(super) fn request(player: &Desktop, want: Button) -> bool {
    if BUSY.swap(true, Ordering::Acquire) {
        return false;
    }
    let permit = Permit;
    let player = player.clone();
    let deadline = Instant::now() + Duration::from_secs(2);
    let (tx, rx) = mpsc::sync_channel(1);
    util::thread("music-buttons", move || {
        let ok = invoke(&player, want, deadline).is_some();
        drop(permit);
        let _ = tx.send(ok);
    });
    rx.recv_timeout(deadline.saturating_duration_since(Instant::now())).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_control_names_only() {
        assert_eq!(classify(" pre "), Some(Button::Previous));
        assert_eq!(classify("Play"), Some(Button::Play));
        assert_eq!(classify("pause"), Some(Button::Pause));
        assert_eq!(classify("下一首"), Some(Button::Next));
        for other in ["", "playlist", "player-mode", "play all", "preview", "next page", "播放全部"] {
            assert_eq!(classify(other), None);
        }
    }

    #[test]
    fn requires_one_contiguous_transport_row() {
        let find = |names: &[&str]| row(&names.iter().map(|s| classify(s)).collect::<Vec<_>>());
        assert_eq!(find(&["player-mode", "pre", "pause", "next", "playlist"]), Some(1));
        assert_eq!(find(&["上一首", "播放", "下一首"]), Some(0));
        assert_eq!(find(&["play"]), None);
        assert_eq!(find(&["pre", "playlist", "next"]), None);
        assert_eq!(find(&["next", "play", "pre"]), None);
        assert_eq!(find(&["pre", "play", "next", "pre", "pause", "next"]), None);
    }

    #[test]
    fn repeated_play_or_pause_must_not_toggle_back() {
        for middle in [Button::Pause, Button::Play] {
            assert_eq!(resolve(Button::Previous, middle), Action::Press(0));
            assert_eq!(resolve(Button::Next, middle), Action::Press(2));
            assert_eq!(resolve(middle, middle), Action::Press(1));
        }
        assert_eq!(resolve(Button::Play, Button::Pause), Action::AlreadySet);
        assert_eq!(resolve(Button::Pause, Button::Play), Action::AlreadySet);
    }

    #[test]
    #[ignore = "requires a running Cloud Music desktop player; discovers controls without pressing them"]
    fn finds_live_transport_without_activating_the_player() {
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
        use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsIconic, IsWindowVisible};
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().unwrap();
        let players = super::super::scan(&[]);
        let player = players.iter().find(|p| p.track.desktop_target.is_some()).expect("no NetEase window");
        let host = player.target().unwrap();
        let snapshot = || unsafe { (GetForegroundWindow(), IsIconic(host).as_bool(), IsWindowVisible(host).as_bool()) };
        let before = snapshot();
        let deadline = Instant::now() + Duration::from_secs(2);
        let found = renderers(host, player.pid).into_iter().any(|view| document(view, deadline).and_then(|doc| controls(doc, deadline)).is_some());
        let after = snapshot();
        unsafe { CoUninitialize() };
        assert!(found, "no transport row");
        assert_eq!(before, after);
    }
}
