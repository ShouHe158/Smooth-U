//! Desktop players without Windows media metadata. Only inspect titles of
//! known player processes with their own audio session, including tray windows.
use super::Track;
use crate::{util, wins};
use std::time::Instant;
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::EnumWindows;

fn brand(exe: &str) -> Option<&'static str> {
    match exe.rsplit(['\\', '/']).next()?.to_ascii_lowercase().as_str() {
        "cloudmusic.exe" => Some("网易云音乐"),
        "qqmusic.exe" => Some("QQ音乐"),
        "kugou.exe" | "kugoumusic.exe" => Some("酷狗音乐"),
        "kwmusic.exe" | "kuwo.exe" => Some("酷我音乐"),
        "spotify.exe" => Some("Spotify"),
        "foobar2000.exe" => Some("foobar2000"),
        _ => None,
    }
}

fn metadata(brand: &str, raw: &str) -> Option<(String, String)> {
    let mut text = raw.trim();
    for suffix in ["[foobar2000]", brand] {
        if let Some(rest) = text.strip_suffix(suffix) {
            text = rest.trim_end_matches([' ', '-', '–', '|']);
            break;
        }
    }
    let (a, b) = [" - ", " – ", " — "].into_iter().find_map(|sep| text.rsplit_once(sep))?;
    let (a, b) = (a.trim(), b.trim());
    if a.is_empty() || b.is_empty() || [a, b].contains(&brand) {
        return None;
    }
    let (title, artist) = match brand {
        "Spotify" | "酷狗音乐" | "酷我音乐" | "foobar2000" => (b, a),
        _ => (a, b),
    };
    Some((title.into(), artist.into()))
}

fn track(exe: &str, title: String, artist: String, playing: bool) -> Track {
    Track {
        app: exe.to_owned(),
        desktop: brand(exe),
        title,
        artist,
        playing,
        cover: None,
        rate: 1.0,
        position: 0.,
        duration: 0.,
        timeline_valid: false,
        at: Instant::now(),
        can_next: false,
        can_prev: false,
        can_seek: false,
        sources: 1,
    }
}

#[derive(Clone)]
pub(super) struct Desktop {
    pub track: Track,
    pid: u32,
    window: isize,
}
pub(super) fn scan(previous: &[Desktop]) -> Vec<Desktop> {
    let Ok(mut audio) = crate::audio::music_outputs(|path| brand(path).is_some()) else { return previous.to_vec() };
    // Keep paused sources until the window or its process goes away.
    for x in previous {
        if !audio.iter().any(|(pid, _, _)| *pid == x.pid) && wins::exists(x.window) && util::process_path(x.pid).as_ref() == Some(&x.track.app) {
            audio.push((x.pid, x.track.app.clone(), false));
        }
    }
    if audio.is_empty() {
        return Vec::new();
    }
    struct Scan<'a> {
        audio: &'a [(u32, String, bool)],
        found: Vec<Desktop>,
    }
    unsafe extern "system" fn visit(h: HWND, l: LPARAM) -> BOOL {
        let scan = unsafe { &mut *(l.0 as *mut Scan<'_>) };
        let pid = wins::pid(h);
        if let Some((_, exe, _)) = scan.audio.iter().find(|(p, _, _)| *p == pid) {
            if !scan.found.iter().any(|d| &d.track.app == exe) {
                let window = util::id(h);
                if let Some((title, artist)) = brand(exe).and_then(|b| metadata(b, &wins::title(window))) {
                    let playing = scan.audio.iter().any(|(_, e, on)| e == exe && *on);
                    let track = track(exe, title, artist, playing);
                    scan.found.push(Desktop { track, pid, window });
                }
            }
        }
        true.into()
    }
    let mut scan = Scan { audio: &audio, found: Vec::new() };
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut scan as *mut _ as isize));
    }
    // Some clients render audio in another process of the same executable.
    if audio.iter().any(|(_, exe, on)| *on && !scan.found.iter().any(|d| &d.track.app == exe)) {
        for win in wins::Lister::default().list() {
            let Some((_, exe, _)) = audio.iter().find(|(_, e, on)| *on && win.exe.eq_ignore_ascii_case(e)) else { continue };
            if scan.found.iter().any(|d| &d.track.app == exe) {
                continue;
            }
            if let Some((title, artist)) = brand(exe).and_then(|b| metadata(b, &win.title)) {
                scan.found.push(Desktop { track: track(exe, title, artist, true), pid: win.pid, window: win.hwnd });
            }
        }
    }
    scan.found.sort_by(|a, b| a.track.app.cmp(&b.track.app));
    scan.found
}

pub(super) fn matches(exe: &str, source: &str) -> bool {
    let stem = util::file_stem(exe).to_ascii_lowercase();
    let id = source.to_ascii_lowercase();
    id.contains(&stem) || (stem == "cloudmusic" && id.contains("netease")) || (stem == "kwmusic" && id.contains("kuwo"))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_activity_is_not_a_timeline() {
        let local = track("cloudmusic.exe", "Song".into(), "Artist".into(), true);
        assert_eq!(local.rate, 1.0);
        assert!(!local.has_timeline());
        assert_eq!(local.position_at(local.at + std::time::Duration::from_secs(5)), 0.0);
    }

    #[test]
    fn native_clock_advances_at_rate_and_reports_resyncs() {
        let mut t = track("Browser", "Song".into(), "Artist".into(), true);
        t.position = 10.0;
        t.duration = 60.0;
        t.rate = 1.5;
        let later = t.at + std::time::Duration::from_secs(4);
        assert!(!t.has_timeline());
        assert_eq!(t.position_at(later), 10.0);
        t.timeline_valid = true;
        assert!(t.has_timeline());
        assert_eq!(t.position_at(later), 16.0);
        assert_eq!(t.position_at(t.at + std::time::Duration::from_secs(100)), 60.0);
        t.playing = false;
        assert_eq!(t.position_at(later), 10.0);
        assert_eq!(t, Track { position: 10.01, ..t.clone() });
        assert_ne!(t, Track { position: 10.15, ..t.clone() });
        assert_ne!(t, Track { rate: 1.0, ..t.clone() });
        assert_ne!(t, Track { timeline_valid: false, ..t.clone() });
    }

    #[test]
    fn source_selection() {
        use super::super::select;
        let mut local = Desktop { track: track("cloudmusic.exe", "Song".into(), "Artist".into(), true), pid: 1, window: 1 };
        let web = track("Chrome", "Video".into(), String::new(), true);
        let choose = |d: &Desktop, p| select(Some(web.clone()), &[d], p, 2, None).unwrap();
        assert_eq!(choose(&local, None).title, "Song");
        assert_eq!(choose(&local, Some("Chrome")).title, "Video");
        local.track.playing = false;
        let paused_web = Track { playing: false, ..web.clone() };
        assert_eq!(select(Some(paused_web), &[&local], None, 2, Some(&local.track)).unwrap().title, "Song");
        assert_eq!(choose(&local, None).title, "Video");
        assert_eq!(choose(&local, Some("cloudmusic.exe")).sources, 2);
        assert_eq!(choose(&local, Some("cloudmusic.exe")).title, "Song");
        local.track.playing = true;
        let mut native = track("NetEase.CloudMusic", "Native".into(), "Singer".into(), true);
        native.desktop = None;
        assert_eq!(select(Some(native), &[&local], None, 1, None).unwrap().title, "Native");
        assert!(select(None, &[], None, 0, None).is_none());
    }

    #[test]
    fn desktop_titles() {
        assert_eq!(brand(r"D:\音乐\CloudMusic.EXE"), Some("网易云音乐"));
        assert_eq!(brand("msedge.exe"), None);
        assert_eq!(metadata("网易云音乐", "Song - Live - Artist - 网易云音乐"), Some(("Song - Live".into(), "Artist".into())));
        assert_eq!(metadata("QQ音乐", "歌名 - 歌手"), Some(("歌名".into(), "歌手".into())));
        assert_eq!(metadata("酷狗音乐", "歌手 - 歌名 - 酷狗音乐"), Some(("歌名".into(), "歌手".into())));
        assert!(metadata("网易云音乐", "网易云音乐").is_none());
        assert!(metadata("QQ音乐", "设置 - QQ音乐").is_none());
        assert!(matches("cloudmusic.exe", "NetEase.CloudMusic"));
        assert!(!matches("cloudmusic.exe", "Chrome"));
    }
}
