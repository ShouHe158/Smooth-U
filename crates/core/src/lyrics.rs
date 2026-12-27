//! Local, line-timed LRC. The playback clock can move in either direction.

const MAX_INPUT: usize = 1024 * 1024;
const MAX_CUES: usize = 8192;
const MAX_CHARS: usize = 512;
// A single row can carry thousands of timestamps for the same text.
const MAX_EXPANDED: usize = 2 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub at_ms: u64,
    /// Empty at the start of an instrumental break.
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lyrics {
    /// Strictly increasing timestamps, with the file's offset already applied.
    pub lines: Vec<Line>,
}

/// Minutes may exceed 59. Fractions are decimal seconds, truncated to millisecond precision.
fn timestamp(tag: &str) -> Option<u64> {
    let (minutes, rest) = tag.split_once(':')?;
    let (seconds, fraction) = rest.split_once(['.', ',']).map_or((rest, None), |(s, f)| (s, Some(f)));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(minutes) || !digits(seconds) || seconds.len() > 2 {
        return None;
    }
    let seconds = seconds.parse::<u64>().ok()?;
    if seconds >= 60 {
        return None;
    }
    let ms = match fraction {
        None => 0,
        Some(f) if digits(f) => f.bytes().zip([100, 10, 1]).map(|(b, scale)| u64::from(b - b'0') * scale).sum::<u64>(),
        _ => return None,
    };
    minutes.parse::<u64>().ok()?.checked_mul(60_000)?.checked_add(seconds * 1000 + ms)
}

impl Lyrics {
    /// Skip metadata and undated rows. A positive LRC offset advances the display.
    pub fn parse(text: &str) -> Option<Self> {
        if text.len() > MAX_INPUT {
            return None;
        }
        let mut offset = 0i32;
        let mut cues = Vec::new();
        for row in text.trim_start_matches('\u{feff}').lines() {
            let mut rest = row.trim();
            let first = cues.len();
            while let Some((tag, tail)) = rest.strip_prefix('[').and_then(|s| s.split_once(']')) {
                let tag = tag.trim();
                if let Some(at) = timestamp(tag) {
                    if cues.len() == MAX_CUES {
                        return None;
                    }
                    cues.push((at, ""));
                } else if let Some((_, value)) = tag.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("offset")) {
                    if let Ok(ms) = value.trim().parse::<i32>() {
                        offset = ms;
                    }
                } else if cues.len() != first {
                    // A bracketed label following a timestamp belongs to the text.
                    break;
                }
                rest = tail.trim_start();
            }
            if first < cues.len() {
                let short = rest.char_indices().nth(MAX_CHARS).map_or(rest, |(i, _)| &rest[..i]);
                for (_, text) in &mut cues[first..] {
                    *text = short;
                }
            }
        }

        // Stable ordering keeps the first nonempty line for each time.
        cues.sort_by_key(|(at, text)| (*at, text.is_empty()));
        cues.dedup_by_key(|(at, _)| *at);
        // If several lines have already started at time zero, only the last is current.
        let skip = cues.partition_point(|(at, _)| *at <= offset.max(0) as u64).saturating_sub(1);
        let mut remaining = MAX_EXPANDED;
        let mut lines = Vec::with_capacity(cues.len() - skip);
        for (at, text) in cues.into_iter().skip(skip) {
            remaining = remaining.checked_sub(text.len())?;
            let at_ms = if offset < 0 { at.checked_add(u64::from(offset.unsigned_abs()))? } else { at.saturating_sub(offset as u64) };
            lines.push(Line { at_ms, text: text.to_owned() });
        }
        lines.iter().any(|line| !line.text.is_empty()).then_some(Self { lines })
    }

    /// Before the first cue there is no current line. A timed blank clears the previous line.
    pub fn index_at(&self, time_ms: u64) -> Option<usize> {
        self.lines.partition_point(|line| line.at_ms <= time_ms).checked_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiple_stamps_bom_and_decimal_precision() {
        let l = Lyrics::parse("\u{feff}[ar:测试]\r\n[80:00][0:03.5] [00:02.35]  已登记 \r\n[00:01.007]开始\r\n[00:07,1928]结束").unwrap();
        let rows: Vec<_> = l.lines.iter().map(|line| (line.at_ms, line.text.as_str())).collect();
        assert_eq!(rows, [(1007, "开始"), (2350, "已登记"), (3500, "已登记"), (7192, "结束"), (4_800_000, "已登记")]);
    }

    #[test]
    fn seeking_and_timed_breaks() {
        let l = Lyrics::parse("[00:02]准备\n\n[00:05]  \n[00:10][记录] 完成").unwrap();
        assert_eq!(l.index_at(1999), None);
        assert_eq!(l.index_at(2000), Some(0));
        assert_eq!(l.index_at(u64::MAX), Some(2));
        assert_eq!(l.lines[2].text, "[记录] 完成");
        assert_eq!(l.index_at(5000), Some(1));
        assert_eq!(l.lines[1].text, "");
        assert_eq!(l.index_at(4999), Some(0));
    }

    #[test]
    fn offset_applies_to_the_whole_file_without_underflow() {
        let l = Lyrics::parse("[00:00]第一批\n[00:00.2]第二批\n[00:01]第三批\n[Offset: +250]").unwrap();
        assert_eq!(l.lines, [Line { at_ms: 0, text: "第二批".into() }, Line { at_ms: 750, text: "第三批".into() }]);
        let late = Lyrics::parse("[offset:-150]\n[offset:oops]\n[00:01.01]文件已保存").unwrap();
        assert_eq!(late.lines[0].at_ms, 1160);
        assert_eq!(late.index_at(1159), None);
    }

    #[test]
    fn same_time_prefers_first_nonempty_text() {
        let l = Lyrics::parse("[00:03]\n[00:03.0][0:03.00]项目一\n[00:03.000]项目二").unwrap();
        assert_eq!(l.lines, [Line { at_ms: 3000, text: "项目一".into() }]);
    }

    #[test]
    fn malformed_and_empty_files() {
        for input in ["", "[ar:资料]\n未标记", "[00:01]\n[00:02] ", "[00:60]a\n[00:01.]b\n[-1:00]c\n[0:02.数字]d", "[18446744073709551615:00]x"] {
            assert_eq!(Lyrics::parse(input), None);
        }
        let l = Lyrics::parse("无效行\n[00:78]无效时间\n[02:18]有效记录").unwrap();
        assert_eq!(l.lines.len(), 1);
        let huge = format!("[offset:-60000]\n[{}:00]溢出", u64::MAX / 60_000);
        assert!(Lyrics::parse(&huge).is_none());
    }

    #[test]
    fn limits_include_expanded_rows_and_respect_utf8() {
        let long = "字".repeat(MAX_CHARS + 1);
        let l = Lyrics::parse(&format!("[00:00]{long}")).unwrap();
        assert_eq!(l.lines[0].text.chars().count(), MAX_CHARS);
        assert!(Lyrics::parse(&format!("[00:00]{}", "a".repeat(MAX_INPUT))).is_none());
        assert!(Lyrics::parse(&format!("{}记录", "[0:00]".repeat(MAX_CUES + 1))).is_none());
        let many: String = (0..2000).map(|i| format!("[{i}:00]")).collect();
        assert!(Lyrics::parse(&format!("{many}{long}")).is_none());
    }
}
