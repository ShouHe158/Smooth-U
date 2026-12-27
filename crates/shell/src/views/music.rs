//! The independent player panel. A second scrubber is only for players without a clock.
use crate::music::{key, SCROLL_MS};
use crate::state::{Act, Slide};
use crate::ui::{g, Kind, Role, Ui};
use smooth_core::date::countdown;
use smooth_core::i18n::{language_code, tr};
use smooth_core::{rect, Rect};
use smooth_platform::media::Track;

fn label<'a>(cn: &'a str, tw: &'a str, en: &'a str) -> &'a str {
    match language_code() {
        "zh-cn" => cn,
        "zh-tw" => tw,
        _ => en,
    }
}

pub fn panel(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.track else {
        ui.p.icon(g::HEADPHONES, a.cut_top(46.).center(34., 34.), 28., c.accent);
        ui.center(tr("Music"), a.cut_top(25.), 15., 600, c.text);
        ui.center(label("开始播放后，这里会显示曲目信息", "開始播放後，這裡會顯示曲目資訊", "Start playback to see the current track"), a, 13., 400, c.dim);
        return;
    };
    super::home::media(ui, a.cut_top(116.));
    if !st.cfg.bar.show_lyrics {
        return;
    }
    let music = &st.music;
    a.cut_top(12.);
    let mut footer = a.cut_bottom(32.);
    let linked = st.cfg.bar.lyric_files.contains_key(&key(t));
    let pick = if linked { label("更换歌词", "更換歌詞", "Change LRC") } else { label("关联歌词", "關聯歌詞", "Link LRC") };
    ui.button(footer.cut_right(112.), Some(g::FOLDER), pick, Kind::Normal, Act::LinkLyrics);
    footer.cut_right(6.);
    if linked {
        ui.icon_button(footer.cut_right(32.), g::RESTART, label("取消关联，恢复自动匹配", "取消關聯，恢復自動配對", "Unlink and match automatically"), Act::UnlinkLyrics);
    }
    let status = if music.error {
        label("无法读取，请选择 UTF-8 LRC", "無法讀取，請選擇 UTF-8 LRC", "Choose a valid UTF-8 LRC")
    } else if music.lyrics.is_none() {
        label("本地歌词 · LRC", "本機歌詞 · LRC", "Local lyrics · LRC")
    } else if t.has_timeline() {
        label("跟随播放器同步", "跟隨播放器同步", "Synced to player")
    } else if music.time_ms(t).is_none() {
        label("点击歌词或拖动对齐", "點選歌詞或拖曳對齊", "Click a line or drag to sync")
    } else if music.manual {
        label("手动同步 · 可拖动校准", "手動同步 · 可拖曳校準", "Manual · drag to align")
    } else {
        label("估算进度 · 可拖动校准", "估算進度 · 可拖曳校準", "Estimated · drag to align")
    };
    ui.text(status, footer, 12.5, 400, if music.error { c.text } else { c.dim });
    a.cut_bottom(10.);
    if music.lyrics.is_none() {
        ui.card(a);
        let mut mid = a.center(a.w, 54.);
        ui.center(label("还没有匹配到歌词", "還沒有配對到歌詞", "No matching lyrics"), mid.cut_top(27.), 15., 600, c.text);
        let hint = if t.has_timeline() {
            label("选择带时间戳的 LRC 文件，歌词会随播放滚动", "選擇含時間戳的 LRC 檔案，歌詞會隨播放捲動", "Choose a timed LRC to follow playback")
        } else {
            label("播放器未提供进度，关联 LRC 后可手动对齐", "播放器未提供進度，關聯 LRC 後可手動對齊", "No player clock. Link an LRC to align it manually.")
        };
        ui.center(hint, mid, 12.5, 400, c.dim);
        return;
    }
    let time = music.time_ms(t);
    if !t.has_timeline() {
        scrubber(ui, a.cut_bottom(26.), time);
        a.cut_bottom(6.);
    }
    lines(ui, a, t, time);
}

fn lines(ui: &mut Ui, area: Rect, t: &Track, time: Option<u64>) {
    let music = &ui.st.music;
    let Some(l) = &music.lyrics else { return };
    let active = time.and_then(|ms| l.index_at(ms));
    let center = active.unwrap_or_else(|| usize::from(time.is_none() && l.lines.len() >= 3));
    let step = area.h / 3.;
    let offset = if ui.st.look.animations && t.playing {
        active.zip(time).map_or(0., |(i, ms)| {
            let age = ms - l.lines[i].at_ms;
            if i == 0 || age >= SCROLL_MS {
                0.
            } else {
                step * (1. - age as f32 / SCROLL_MS as f32).powi(2)
            }
        })
    } else {
        0.
    };
    ui.p.clip(area);
    for i in center.saturating_sub(2)..(center + 2).min(l.lines.len()) {
        let line = &l.lines[i];
        let y = area.y + (i as f32 - center as f32 + 1.) * step + offset;
        let r = rect(area.x, y, area.w, step);
        let current = active == Some(i);
        if line.text.is_empty() {
            ui.center("·  ·  ·", r, 14., 600, ui.c.dim);
        } else if current {
            ui.center(&line.text, r, 16., 600, ui.c.text);
        } else {
            ui.center(&line.text, r, 13., 400, ui.c.dim);
        }
        if !t.has_timeline() && (y + step / 2. - area.cy()).abs() < area.h / 2. {
            let top = y.max(area.y);
            let hit = rect(r.x, top, r.w, (y + step).min(area.y + area.h) - top);
            let s = ui.spot(hit, &line.text, 8., Act::AlignLyrics(music.generation, line.at_ms));
            s.detail = countdown((line.at_ms / 1000) as i64);
        }
    }
    ui.p.unclip();
}

fn scrubber(ui: &mut Ui, mut row: Rect, time: Option<u64>) {
    let music = &ui.st.music;
    let end = music.end_ms().max(1);
    let v = (time.unwrap_or(0) as f64 / end as f64).min(1.) as f32;
    let now = time.map_or_else(|| "--:--".into(), |ms| countdown((ms.min(end) / 1000) as i64));
    ui.text(&now, row.cut_left(48.), 11.5, 400, ui.c.dim);
    ui.right(&countdown((end / 1000) as i64), row.cut_right(48.), 11.5, 400, ui.c.dim);
    let track = row.center(row.w, 4.);
    let tint = super::bar::music_color(ui.st);
    ui.p.fill(track, 2., ui.c.track);
    ui.p.fill(rect(track.x, track.y, (track.w * v).max(4.), 4.), 2., tint);
    ui.p.circle(track.x + track.w * v, track.cy(), 5., tint.mix(ui.c.text, 0.3));
    let spot = ui.spot(row, label("仅调整歌词时间", "僅調整歌詞時間", "Adjust lyrics only"), 0., Act::Slide(Slide::LyricTime(music.generation)));
    spot.role = Role::Slider;
    spot.glow = None;
    spot.value = v;
}
