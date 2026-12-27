//! Line-timed, local lyrics. A desktop window title cannot tell us the playback position.
use crate::app::App;
use crate::jobs::Msg;
use crate::views::topic;
use smooth_core::lyrics::Lyrics;
use smooth_platform::{media::Track, util};
use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::Instant;

pub const SCROLL_MS: u64 = 240;

#[derive(Default)]
pub struct Music {
    pub lyrics: Option<Lyrics>,
    pub generation: u64,
    pub error: bool,
    pub manual: bool,
    anchor: Option<(u64, Instant)>,
}

pub struct Loaded {
    generation: u64,
    lyrics: Option<Lyrics>,
    // Only an explicit, successful pick is persisted.
    chosen: Option<String>,
    error: bool,
}

fn identity(t: &Track) -> (&str, &str, &str) {
    (&t.app, t.artist.trim(), t.title.trim())
}

pub fn key(t: &Track) -> String {
    let artist = t.artist.trim();
    format!("{}:{}:{}", artist.len(), artist, t.title.trim())
}

impl Music {
    pub fn observe(&mut self, old: Option<&Track>, new: Option<&Track>) -> bool {
        if old.map(identity) != new.map(identity) {
            // Only a transition we actually observed within the same player is a useful estimate.
            self.anchor = old.zip(new).filter(|(a, b)| a.app == b.app && a.title != b.title && b.playing && !b.has_timeline()).map(|_| (0, Instant::now()));
            self.manual = false;
            return true;
        }
        if let (Some(a), Some(b)) = (old, new) {
            if b.has_timeline() || a.has_timeline() {
                self.anchor = None;
                self.manual = false;
            } else if a.playing != b.playing {
                self.rebase(a);
            }
        }
        false
    }

    pub fn rebase(&mut self, old: &Track) {
        if self.anchor.is_some() && !old.has_timeline() {
            self.anchor = self.time_ms(old).map(|ms| (ms, Instant::now()));
        }
    }

    pub fn time_ms(&self, t: &Track) -> Option<u64> {
        if t.has_timeline() {
            return Some((t.now() * 1000.0) as u64);
        }
        let (base, at) = self.anchor?;
        Some(if t.playing { base.saturating_add(at.elapsed().as_millis() as u64) } else { base })
    }

    pub fn current(&self, t: &Track) -> Option<&str> {
        let l = self.lyrics.as_ref()?;
        let line = &l.lines[l.index_at(self.time_ms(t)?)?];
        (!line.text.is_empty()).then_some(&line.text)
    }

    pub fn end_ms(&self) -> u64 {
        self.lyrics.as_ref().and_then(|l| l.lines.last()).map_or(0, |line| line.at_ms.saturating_add(5000))
    }

    // A collapsed bar wakes at the next cue. Only an open panel needs progress and scroll frames.
    pub fn next_tick(&self, t: &Track, panel: bool, animate: bool) -> Option<u64> {
        if !t.playing {
            return None;
        }
        let ms = self.time_ms(t)?;
        if t.has_timeline() && ms >= (t.duration * 1000.0) as u64 {
            return None;
        }
        let progress = panel.then_some(1000);
        let Some(l) = &self.lyrics else { return progress.filter(|_| t.has_timeline()) };
        let index = l.index_at(ms);
        if panel && animate && index.is_some_and(|i| i > 0 && ms - l.lines[i].at_ms < SCROLL_MS) {
            return Some(16);
        }
        let Some(next) = l.lines.get(index.map_or(0, |i| i + 1)) else {
            return progress.filter(|_| t.has_timeline() || ms < self.end_ms());
        };
        let rate = if t.has_timeline() { t.rate } else { 1.0 };
        let delay = ((next.at_ms - ms) as f64 / rate).ceil() as u64;
        Some(delay.clamp(1, progress.unwrap_or(60_000)))
    }

    pub fn align(&mut self, t: &Track, generation: u64, ms: u64) -> bool {
        if generation != self.generation || t.has_timeline() || self.lyrics.is_none() {
            return false;
        }
        self.manual = true;
        self.anchor = Some((ms.min(self.end_ms()), Instant::now()));
        true
    }

    fn reset(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.lyrics = None;
        self.error = false;
    }

    fn accept(&mut self, loaded: Loaded) -> Option<Option<String>> {
        if loaded.generation != self.generation {
            return None;
        }
        self.error = loaded.error;
        if let Some(lyrics) = loaded.lyrics {
            self.lyrics = Some(lyrics);
            // An automatic match can finish while a file dialog is open.
            if loaded.chosen.is_some() {
                self.generation = self.generation.wrapping_add(1);
            }
            Some(loaded.chosen)
        } else {
            Some(None)
        }
    }
}

fn candidates(dir: &Path, artist: &str, title: &str) -> Vec<PathBuf> {
    let clean = |s: &str| s.trim().replace(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c), "_");
    let (artist, title) = (clean(artist), clean(title));
    let mut names = Vec::new();
    if !artist.is_empty() {
        names.push(format!("{artist} - {title}"));
        names.push(format!("{title} - {artist}"));
    }
    names.push(title);
    names.into_iter().filter(|n| !n.is_empty() && n.encode_utf16().count() <= 251).map(|n| dir.join(format!("{n}.lrc"))).collect()
}

fn local_lrc(path: &Path) -> bool {
    if !path.is_absolute() || !matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_))) {
        return false;
    }
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lrc")) {
        return false;
    }
    path.components().all(|part| match part {
        Component::Normal(s) => {
            let name = s.to_string_lossy();
            let base = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
            !name.contains(':')
                && !matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
                && !((base.starts_with("COM") || base.starts_with("LPT")) && base[3..].chars().count() == 1 && base[3..].starts_with(['0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³']))
        }
        Component::ParentDir => false,
        _ => true,
    })
}

fn read_lyrics(path: &Path) -> Option<Lyrics> {
    if !local_lrc(path) || !path.is_file() {
        return None;
    }
    let mut text = String::new();
    File::open(path).ok()?.take(1024 * 1024 + 1).read_to_string(&mut text).ok()?;
    Lyrics::parse(&text)
}

impl App {
    pub fn align_lyrics(&mut self, generation: u64, ms: u64) {
        if let Some(t) = &self.st.track {
            if self.st.music.align(t, generation, ms) {
                self.dirty |= topic::LYRICS;
            }
        }
    }

    pub fn reload_lyrics(&mut self) {
        self.st.music.reset();
        self.dirty |= topic::LYRICS;
        let bar = &self.st.cfg.bar;
        let Some(t) = self.st.track.as_ref().filter(|t| bar.show_music && bar.show_lyrics && !t.title.trim().is_empty()) else { return };
        let generation = self.st.music.generation;
        let selected = bar.lyric_files.get(&key(t));
        let paths = match selected {
            Some(path) => vec![PathBuf::from(path)],
            None => candidates(&util::data_dir().join("Lyrics"), &t.artist, &t.title),
        };
        let linked = selected.is_some();
        let link = self.link.clone();
        util::thread("local lyrics", move || {
            let path = paths.iter().find(|p| local_lrc(p) && p.is_file());
            let lyrics = path.and_then(|p| read_lyrics(p));
            let error = lyrics.is_none() && (linked || path.is_some());
            link.send(Msg::Lyrics(Loaded { generation, lyrics, chosen: None, error }));
        });
    }

    pub fn choose_lyrics(&mut self) {
        if self.st.track.is_none() {
            return;
        }
        let generation = self.st.music.generation;
        let link = self.link.clone();
        self.close(false);
        util::thread("choose lyrics", move || {
            if let Some(path) = crate::pick::lrc() {
                let lyrics = read_lyrics(Path::new(&path));
                link.send(Msg::Lyrics(Loaded { generation, error: lyrics.is_none(), lyrics, chosen: Some(path) }));
            }
        });
    }

    pub fn lyrics_loaded(&mut self, loaded: Loaded) {
        let Some(chosen) = self.st.music.accept(loaded) else { return };
        self.dirty |= topic::LYRICS;
        if let (Some(path), Some(t)) = (chosen, &self.st.track) {
            let k = key(t);
            self.set(|c| {
                c.bar.lyric_files.insert(k, path);
            });
        }
    }

    pub fn unlink_lyrics(&mut self) {
        if let Some(t) = &self.st.track {
            let k = key(t);
            self.set(|c| {
                c.bar.lyric_files.remove(&k);
            });
            self.reload_lyrics();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn player(native: bool) -> Track {
        Track {
            app: "player".into(),
            title: "测试 · 01".into(),
            artist: "A".into(),
            desktop: (!native).then_some("测试"),
            playing: false,
            position: 0.,
            duration: if native { 90. } else { 0. },
            rate: 1.,
            at: Instant::now(),
            timeline_valid: native,
            cover: None,
            can_prev: false,
            can_next: false,
            can_seek: native,
            sources: 1,
        }
    }

    fn demo() -> Music {
        Music { lyrics: Lyrics::parse("[00:01.00]第一行\n[00:05.00]第二行\n[00:08.00]\n[00:10]第四行"), ..Default::default() }
    }

    #[test]
    fn native_uses_player_position_for_jumps_pauses_and_blanks() {
        let mut t = player(true);
        let mut m = demo();
        assert!(!m.align(&t, 0, 3000));
        for (pos, expected) in [(0., None), (1., Some("第一行")), (6.5, Some("第二行")), (10., Some("第四行")), (8.2, None), (2., Some("第一行"))] {
            t.position = pos;
            assert_eq!(m.current(&t), expected);
            assert_eq!(m.next_tick(&t, true, true), None);
        }
    }

    #[test]
    fn desktop_waits_for_alignment_and_freezes_on_pause() {
        let mut m = demo();
        let mut t = player(false);
        t.playing = true;
        assert!(m.observe(None, Some(&t)));
        assert_eq!(m.time_ms(&t), None);
        assert_eq!(m.next_tick(&t, true, true), None);
        assert!(m.align(&t, 0, 1000));
        m.anchor.as_mut().unwrap().1 -= Duration::from_secs(5);
        assert_eq!(m.current(&t), Some("第二行"));
        let paused = Track { playing: false, ..t.clone() };
        assert!(!m.observe(Some(&t), Some(&paused)));
        let frozen = m.time_ms(&paused).unwrap();
        m.anchor.as_mut().unwrap().1 -= Duration::from_secs(90);
        assert_eq!(m.time_ms(&paused), Some(frozen));
        assert!(!m.observe(Some(&paused), Some(&t)));
        assert_eq!(m.current(&t), Some("第二行"));
        assert!(m.align(&t, 0, 1000));
        assert_eq!(m.current(&t), Some("第一行"));
        let next = Track { title: "测试 · 02".into(), ..t.clone() };
        assert!(m.observe(Some(&t), Some(&next)));
        assert!(!m.manual && m.time_ms(&next).unwrap() < 1000);
        let other = Track { app: "other".into(), ..t.clone() };
        assert!(m.observe(Some(&next), Some(&other)));
        assert_eq!(m.time_ms(&other), None);
    }

    #[test]
    fn idle_bar_schedules_only_cues_and_panel_can_animate() {
        let m = demo();
        let mut t = player(true);
        t.rate = 2.;
        t.playing = true;
        t.position = 5.;
        t.at = Instant::now() + Duration::from_secs(60);
        assert_eq!(m.next_tick(&t, false, true), Some(1500));
        assert_eq!(m.next_tick(&t, true, false), Some(1000));
        assert_eq!(m.next_tick(&t, true, true), Some(16));
        t.position = 10.5;
        assert_eq!(m.next_tick(&t, false, true), None);
        t.position = t.duration;
        assert_eq!(m.next_tick(&t, true, true), None);
    }

    #[test]
    fn late_choices_never_attach_to_the_next_song() {
        let mut m = demo();
        m.reset();
        assert_eq!(m.accept(Loaded { generation: 0, lyrics: demo().lyrics, chosen: Some("old.lrc".into()), error: false }), None);
        assert!(m.lyrics.is_none());
        assert_eq!(m.accept(Loaded { generation: 1, lyrics: demo().lyrics, chosen: Some("good.lrc".into()), error: false }), Some(Some("good.lrc".into())));
        assert!(!m.align(&player(false), 1, 8000));
        assert_eq!(m.accept(Loaded { generation: 2, lyrics: None, chosen: Some("bad.lrc".into()), error: true }), Some(None));
        assert!(m.error && m.lyrics.is_some());
    }

    #[test]
    fn match_local_file_then_choose_while_lookup_is_in_flight() {
        let mut t = player(false);
        t.title = "计时样例".into();
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let path = candidates(&dir, &t.artist, &t.title).pop().unwrap();
        let mut m = Music::default();
        let generation = m.generation;
        assert_eq!(m.accept(Loaded { generation, lyrics: read_lyrics(&path), chosen: None, error: false }), Some(None));
        assert!(m.align(&t, generation, 83000));
        assert_eq!(m.current(&t), Some("当前行示例 · 01:22"));
        let chosen = Some(path.to_string_lossy().to_string());
        assert_eq!(m.accept(Loaded { generation, lyrics: demo().lyrics, chosen: chosen.clone(), error: false }), Some(chosen));
        assert_eq!(m.accept(Loaded { generation, lyrics: read_lyrics(&path), chosen: None, error: false }), None);
    }

    #[test]
    fn match_order_and_windows_paths() {
        let dir = Path::new(r"C:\Local\Lyrics");
        assert_eq!(candidates(dir, " A ", " B "), ["A - B.lrc", "B - A.lrc", "B.lrc"].map(|s| dir.join(s)));
        assert!(candidates(dir, r"X\Y", "../C:A?").iter().all(|p| p.parent() == Some(dir) && local_lrc(p)));
        assert!(local_lrc(Path::new(r"D:\音乐\测试.LRC")));
        for p in [r"\\server\share\file.lrc", r"C:track.lrc", r"C:\a\..\b.lrc", r"C:\nul.lrc", r"C:\com1.lrc", r"C:\hi:stream.lrc", r"C:\bad.txt"] {
            assert!(!local_lrc(Path::new(p)), "{p}");
        }
    }
}
