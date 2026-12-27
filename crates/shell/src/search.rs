//! What typing in Start finds.
use crate::state::*;
use crate::ui::g;
use smooth_core::i18n::tr;
use smooth_core::removal::Remove;
use smooth_core::{calc, quickadd, search};

/// Pages of Windows settings people look for, with words they might type.
const PAGES: &[(&str, &str, char)] = &[
    ("Display", "ms-settings:display", g::SCREEN),
    ("Sound", "ms-settings:sound", g::SPEAKER),
    ("Bluetooth and devices", "ms-settings:bluetooth", g::BLUETOOTH),
    ("Wi-Fi", "ms-settings:network-wifi", g::WIFI[4]),
    ("Network and internet", "ms-settings:network", g::NETWORK),
    ("Wallpaper", "ms-settings:personalization-background", g::PICTURE),
    ("Colours", "ms-settings:personalization-colors", g::BRUSH),
    ("Installed apps", "ms-settings:appsfeatures", g::APPS),
    ("Default apps", "ms-settings:defaultapps", g::APPS),
    ("Startup apps", "ms-settings:startupapps", g::APPS),
    ("Windows Update", "ms-settings:windowsupdate", g::RESTART),
    ("Power and sleep", "ms-settings:powersleep", g::POWER),
    ("Storage", "ms-settings:storagesense", g::DISK),
    ("Mouse", "ms-settings:mousetouchpad", g::SETTINGS),
    ("Keyboard", "ms-settings:easeofaccess-keyboard", g::KEYBOARD),
    ("Language and region", "ms-settings:regionlanguage", g::GLOBE),
    ("Date and time", "ms-settings:dateandtime", g::CLOCK),
    ("Printers and scanners", "ms-settings:printers", g::FILE),
    ("Accounts", "ms-settings:yourinfo", g::PERSON),
    ("Privacy and security", "ms-settings:privacy", g::SHIELD),
    ("Windows Security", "windowsdefender:", g::SHIELD),
    ("Night light", "ms-settings:nightlight", g::NIGHT),
    ("Taskbar", "ms-settings:taskbar", g::APPS),
    ("About this PC", "ms-settings:about", g::INFO),
];

fn hit(title: &str, sub: &str, icon: IconRef, kind: &'static str, act: Act, score: i32) -> Hit {
    Hit { title: title.into(), sub: sub.into(), icon, act, kind, more: vec![], score }
}

pub fn app_hit(st: &State, id: &str, score: i32) -> Hit {
    let key = st.cfg.bar.icons.get(id).cloned().unwrap_or(id.into());
    let game = id.starts_with("steam:");
    let mut h = hit(&st.app_name(id), "", IconRef::App(key), if game { tr("Game") } else { tr("App") }, Act::Launch(id.into()), score);
    h.more = with_app(st, id).concat();
    h
}
/// Where the program of an app is.
pub fn place(st: &State, id: &str) -> Option<(char, &'static str, Act)> {
    let a = st.app(id);
    let act = match a {
        // A pinned program goes by its path.
        None if id.contains(":\\") => Act::Reveal(id.into()),
        Some(a) if a.target.contains(":\\") => Act::Reveal(a.target.clone()),
        Some(a) if !a.place.is_empty() => Act::Url(a.place.clone()),
        _ => return None,
    };
    Some((g::FOLDER, tr("Open file location"), act))
}
/// What else can be done with an app: to run it, to have it at hand, to be rid of it.
pub fn with_app(st: &State, id: &str) -> [Vec<(char, &'static str, Act)>; 3] {
    let mut run = vec![];
    if !id.starts_with("steam:") {
        run.push((g::SHIELD, tr("Run as administrator"), Act::Admin(id.into())));
    }
    run.extend(place(st, id));
    if let Some((family, _)) = id.split_once('!') {
        run.push((g::SETTINGS, tr("App settings"), Act::Url(format!("ms-settings:appsfeatures-app?{family}"))));
    }
    let mut v = vec![];
    let start = crate::views::start::pinned(st).iter().any(|p| p == id);
    v.push(if start { (g::UNPIN, tr("Unpin from Start"), Act::StartPin(id.into(), false)) } else { (g::PIN, tr("Pin to Start"), Act::StartPin(id.into(), true)) });
    let bar = st.pins().iter().any(|p| p == id);
    v.push(if bar { (g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.into())) } else { (g::PIN, tr("Pin to the bar"), Act::Pin(id.into())) });
    let gone = if recycle_bin(id) {
        vec![(g::DELETE, tr("Empty Recycle Bin"), Act::EmptyRecycleBin)]
    } else {
        match st.app(id).map_or(&Remove::No, |a| &a.remove) {
            Remove::No => vec![],
            // Steam asks by itself, and the list of Windows has a button of its own.
            Remove::Steam(_) => vec![(g::DELETE, tr("Uninstall…"), Act::Uninstall(id.into()))],
            Remove::List => vec![(g::DELETE, tr("Uninstall…"), Act::Url("ms-settings:appsfeatures".into()))],
            Remove::Package(_) | Remove::Entry(_) => vec![(g::DELETE, tr("Uninstall…"), Act::Open(What::Menu(Menu::Uninstall(id.into()))))],
        }
    };
    [run, v, gone]
}
fn recycle_bin(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    matches!(id.strip_prefix("shell:").unwrap_or(&id), "::{645ff040-5081-101b-9f08-00aa002f954e}" | "recyclebinfolder")
}

/// After something was pinned or unpinned, with the results still on the screen.
pub fn pins_changed(st: &mut State) {
    let more: Vec<_> = st.results.iter().map(|h| if let Act::Launch(id) = &h.act { Some(with_app(st, id).concat()) } else { None }).collect();
    for (h, more) in st.results.iter_mut().zip(more) {
        h.more = more.unwrap_or(std::mem::take(&mut h.more));
    }
}
pub fn file_hit(f: &smooth_platform::files::Hit) -> Hit {
    let dir = std::path::Path::new(&f.path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let mut h = hit(&f.name, &dir, IconRef::File(f.path.clone()), if f.folder { tr("Folder") } else { tr("File") }, Act::Url(f.path.clone()), 60);
    h.more = vec![(g::FOLDER, tr("Show in folder"), Act::Reveal(f.path.clone())), (g::COPY, tr("Copy the path"), Act::Copy(f.path.clone()))];
    h
}

/// Even a partial or unsupported path must stay out of web searches and the file index.
pub(super) fn path_input(query: &str) -> bool {
    let s = query.trim().trim_start_matches(['"', '\'', '“', '‘']);
    if let [drive, b':', rest @ ..] = s.as_bytes() {
        // A single-letter URI scheme (x://...) is not a drive.
        return drive.is_ascii_alphabetic() && (rest.is_empty() || rest.starts_with(b"\\") || rest.starts_with(b"/") && !rest.starts_with(b"//"));
    }
    s.starts_with('\\') || s.starts_with("//")
}

fn device_name(part: &str) -> bool {
    // Windows also treats device names with an extension as devices, e.g. NUL.txt.
    let stem = part.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || matches!(stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT")), Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"))
}

/// Lexical only. A file icon or thumbnail would access the share while the user was still typing.
fn path_hit(q: &str) -> Option<Hit> {
    let path = match q.chars().next()? {
        '"' => q.strip_prefix('"')?.strip_suffix('"')?,
        '\'' => q.strip_prefix('\'')?.strip_suffix('\'')?,
        '“' => q.strip_prefix('“')?.strip_suffix('”')?,
        '‘' => q.strip_prefix('‘')?.strip_suffix('’')?,
        _ => q,
    };
    let body = if let Some(unc) = path.strip_prefix(r"\\").or_else(|| path.strip_prefix("//")) {
        let mut parts = unc.split(['\\', '/']);
        let (server, share) = (parts.next()?, parts.next()?);
        if [server, share].iter().any(|s| s.trim_matches([' ', '.']).is_empty()) || matches!(share.to_ascii_uppercase().as_str(), "PIPE" | "MAILSLOT" | "IPC$") {
            return None;
        }
        unc
    } else if matches!(path.as_bytes(), [drive, b':', b'\\' | b'/', ..] if drive.is_ascii_alphabetic()) {
        &path[3..]
    } else {
        return None;
    };
    if body.contains(['<', '>', ':', '"', '|', '?', '*']) || body.chars().any(char::is_control) || body.split(['\\', '/']).any(device_name) {
        return None;
    }
    // Reject a program followed by arguments. A quoted path must already have ended at its closing quote.
    let program = |word: &str| word.rsplit_once('.').is_some_and(|(_, ext)| matches!(ext.to_ascii_lowercase().as_str(), "exe" | "cmd" | "com" | "bat" | "ps1"));
    if q == path && body.split_whitespace().rev().skip(1).any(program) {
        return None;
    }
    let mut h = hit(path, "", IconRef::Glyph(g::FOLDER), tr("Open file location"), Act::BrowsePath(path.into()), 1000);
    h.more.push((g::COPY, tr("Copy the path"), Act::Copy(path.into())));
    Some(h)
}

/// Only a complete tool name gets priority. Matching must not touch the file system as the user types.
fn tool_alias(q: &str) -> Option<(&'static str, &'static str)> {
    use crate::system_tools as tools;
    Some(match q.to_ascii_lowercase().as_str() {
        "计算器" | "计算" | "計算器" | "計算" | "calc" | "calc.exe" | "calculator" => ("RustCalc", tools::CALC),
        "终端" | "終端" | "terminal" | "wt" | "wt.exe" | "windows terminal" => ("Rio", tools::RIO),
        "磁盘分析" | "磁碟分析" | "存储" | "儲存" | "disk analysis" | "storage" => ("SquirrelDisk", tools::DISK),
        "图片查看" | "图片查看器" | "看图" | "看圖" | "照片" | "image viewer" | "photos" => ("Simple Image Viewer", tools::VIEWER),
        "pdf" | "pdf 阅读器" | "pdf阅读器" | "pdf reader" => ("PdfCraft", tools::PDF),
        "截图" | "截圖" | "截屏" | "截图工具" | "screenshot" | "snipping tool" | "snippingtool" | "snippingtool.exe" => ("Rupix", "ms-screenclip:"),
        "平铺" | "平鋪" | "窗口管理" | "視窗管理" | "tiling" | "window manager" => ("GlazeWM", tools::GLAZE),
        _ => return None,
    })
}

/// The alias, an original Windows shortcut and a shell command may all name the same tool.
fn offer_tool(tools: &mut Vec<Hit>, name: &str, target: &str, sub: &str, score: i32) {
    use crate::system_tools;
    if let Some(old) = tools.iter_mut().find(|h| matches!(&h.act, Act::Url(url) if url == target)) {
        if old.score < score {
            old.score = score;
            old.sub = sub.into();
        }
        return;
    }
    let glyph = match target {
        system_tools::CALC => g::CALC,
        system_tools::RIO => g::CODE,
        system_tools::DISK => g::DISK,
        system_tools::VIEWER => g::PICTURE,
        system_tools::PDF => g::FILE,
        "ms-screenclip:" => g::CAMERA,
        _ => g::WINDOW,
    };
    tools.push(hit(name, sub, IconRef::Glyph(glyph), tr("App"), Act::Url(target.into()), score));
}

/// Everything that can be answered at once. Files arrive later, from `file_hit`.
pub fn results(st: &State, query: &str) -> Vec<Hit> {
    let q = query.trim();
    if q.is_empty() {
        return vec![];
    }
    if path_input(q) {
        return path_hit(q).into_iter().collect();
    }
    let mut v = vec![];
    if let Some(x) = calc::eval(q, smooth_platform::util::decimal_comma()) {
        let s = calc::show(x);
        v.push(hit(&s, q, IconRef::Glyph(g::CALC), tr("Result"), Act::Copy(s.replace(' ', "")), 1000));
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    if let Some(s) = quickadd::timer(q) {
        v.push(hit(&format!("{} {}", tr("Timer"), smooth_core::i18n::exact(s)), "", IconRef::Glyph(g::TIMER), tr("Command"), Act::Timer(s), 990));
    }
    if let Some((name, url)) = search::shortcut(q) {
        v.push(hit(&format!("{}: {}", name, words[1..].join(" ")), "", IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(url), 950));
    }
    let enabled = st.cfg.general.system_tools && !st.trial;
    let mut tools = vec![];
    if enabled {
        if let Some((name, target)) = tool_alias(q) {
            offer_tool(&mut tools, name, target, q, i32::MAX);
        }
    }
    for a in &st.apps {
        if let Some(s) = search::score(q, &a.name) {
            // Something already open or pinned is more likely to be meant.
            let known = st.tasks.iter().any(|t| t.id == a.id) as i32 * 25;
            if enabled {
                if let Some((name, target)) = crate::system_tools::replacement(&a.id, &a.target) {
                    offer_tool(&mut tools, name, target, &a.name, s + known);
                    continue;
                }
            }
            v.push(app_hit(st, &a.id, s + known));
        }
    }
    let commands: [(&'static str, char, Act); 13] = [
        ("Settings", g::SETTINGS, Act::Open(What::Settings(Page::General))),
        ("Lock", g::LOCK, Act::Session(Session::Lock)),
        ("Sleep", g::MOON, Act::Session(Session::Sleep)),
        ("Restart", g::RESTART, Act::Session(Session::Restart)),
        ("Shut down", g::POWER, Act::Session(Session::ShutDown)),
        ("Sign out", g::SIGN_OUT, Act::Session(Session::SignOut)),
        ("Focus", g::FOCUS, Act::Focus),
        ("Quick settings", g::SETTINGS, Act::Open(What::Quick(Quick::Main))),
        ("Screenshot", g::PICTURE, Act::Url("ms-screenclip:".into())),
        ("Clipboard", g::STASH, Act::Open(What::Clips)),
        ("Colour picker", g::PICKER, Act::ColorPicker),
        ("Task Manager", g::SPEED, Act::Url("taskmgr.exe".into())),
        ("Weather", g::SUN, Act::Open(What::Weather)),
    ];
    for (name, glyph, act) in commands {
        if name == "Weather" && st.weather.is_none() {
            continue;
        }
        if let Some(s) = search::score(q, tr(name)).max(search::score(q, name)) {
            if enabled && name == "Screenshot" {
                offer_tool(&mut tools, "Rupix", "ms-screenclip:", tr(name), s - 30);
            } else {
                v.push(hit(tr(name), smooth_core::APP, IconRef::Glyph(glyph), tr("Command"), act, s - 30));
            }
        }
    }
    for (name, url, glyph) in PAGES {
        if let Some(s) = search::score(q, tr(name)).max(search::score(q, name)) {
            if enabled && *url == "ms-settings:storagesense" {
                offer_tool(&mut tools, "SquirrelDisk", crate::system_tools::DISK, tr(name), s - 45);
            } else {
                v.push(hit(tr(name), tr("Windows settings"), IconRef::Glyph(*glyph), tr("Settings"), Act::Url(url.to_string()), s - 45));
            }
        }
    }
    if !tools.is_empty() {
        // A shortcut for the replacement may have appeared before or after the original.
        v.retain(|h| {
            let Act::Launch(id) = &h.act else { return true };
            let app = st.app(id);
            !tools.iter().any(|tool| {
                let Act::Url(target) = &tool.act else { return false };
                let path = if target == "ms-screenclip:" { crate::system_tools::RUPIX } else { target.as_str() };
                h.title.eq_ignore_ascii_case(&tool.title) || id.eq_ignore_ascii_case(path) || app.is_some_and(|a| a.target.eq_ignore_ascii_case(path))
            })
        });
        v.extend(tools);
    }
    for w in &st.wins {
        if q.chars().count() >= 3 {
            if let Some(s) = search::score(q, &w.title).filter(|s| *s > 100) {
                let id = st.owner.get(&w.hwnd).cloned().unwrap_or_default();
                v.push(hit(&w.title, &st.app_name(&id), IconRef::App(id), tr("Open window"), Act::Window(w.hwnd), s - 70));
            }
        }
    }
    if let Some(u) = search::as_url(q) {
        v.push(hit(q, tr("Open in the browser"), IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(u), 940));
    }
    let e = st.cfg.search.engine;
    v.push(hit(q, &tr("Search with {}").replace("{}", e.name()), IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(e.url(q)), 40));
    sort(&mut v);
    v
}
pub fn sort(v: &mut [Hit]) {
    v.sort_by(|a, b| b.score.cmp(&a.score).then(a.title.len().cmp(&b.title.len())));
}
/// Recompute search results after the app list changed, keeping file hits that arrived earlier.
pub fn refresh(st: &State, query: &str, previous: &[Hit]) -> Vec<Hit> {
    let mut v = results(st, query);
    if !v.is_empty() && !path_input(query) {
        v.extend(previous.iter().filter(|h| matches!(h.icon, IconRef::File(_))).cloned());
        sort(&mut v);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> State {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        st.apps = ["Notepad", "Notion", "Steam", "Calculator"].iter().map(|n| smooth_platform::apps::App { id: n.to_lowercase(), name: n.to_string(), ..Default::default() }).collect();
        st
    }
    #[test]
    fn original_apps_and_aliases_share_one_replacement() {
        use crate::system_tools as tools;
        let mut st = state();
        st.cfg.general.system_tools = true;
        let native = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
        st.apps[3].id = native.into();
        st.apps.push(smooth_platform::apps::App { id: "rustcalc".into(), name: "RustCalc".into(), target: tools::CALC.to_ascii_uppercase(), ..Default::default() });
        for (query, target) in [
            ("计算器", tools::CALC),
            ("  CaLc  ", tools::CALC),
            ("计算", tools::CALC),
            ("终端", tools::RIO),
            ("Terminal", tools::RIO),
            ("wt.exe", tools::RIO),
            ("calc.exe", tools::CALC),
            ("snippingtool", "ms-screenclip:"),
            ("磁盘分析", tools::DISK),
            ("storage", tools::DISK),
            ("看图", tools::VIEWER),
            ("image viewer", tools::VIEWER),
            ("PDF", tools::PDF),
            ("截图", "ms-screenclip:"),
            ("screenshot", "ms-screenclip:"),
            ("平铺", tools::GLAZE),
            ("窗口管理", tools::GLAZE),
        ] {
            let hits = results(&st, query);
            assert!(matches!(&hits[0].act, Act::Url(url) if url == target), "{query}");
            assert!(!hits[1..].iter().any(|h| matches!(&h.act, Act::Url(url) if url == target)), "{query}");
        }
        for query in ["calc", "calculator", "cal"] {
            let hits = results(&st, query);
            assert_eq!(hits[0].title, "RustCalc");
            assert_eq!(hits.iter().filter(|h| matches!(&h.act, Act::Url(url) if url == tools::CALC)).count(), 1);
            assert!(!hits.iter().any(|h| matches!(&h.act, Act::Launch(id) if id == native || id == "rustcalc")));
            st.apps.reverse();
        }
        assert!(!results(&st, "storage").iter().any(|h| matches!(&h.act, Act::Url(url) if url == "ms-settings:storagesense")));
        assert!(matches!(&results(&st, "RustCalc")[0].act, Act::Launch(id) if id == "rustcalc"));
    }
    #[test]
    fn aliases_leave_partial_queries_math_trial_and_opt_out_alone() {
        let mut st = state();
        st.cfg.general.system_tools = true;
        for query in ["cal", "calc.exe /args", "calc 12", "计算机", "terminal settings", "report.pdf"] {
            assert!(tool_alias(query).is_none(), "{query}");
        }
        assert!(matches!(&results(&st, "2+2*3")[0].act, Act::Copy(s) if s == "8"));
        let native = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
        st.apps[3].id = native.into();
        for (enabled, trial) in [(false, false), (true, true)] {
            st.cfg.general.system_tools = enabled;
            st.trial = trial;
            assert!(matches!(&results(&st, "calculator")[0].act, Act::Launch(id) if id == native));
        }
    }
    #[test]
    fn pasted_paths_only_offer_browsing_and_copying() {
        let mut st = state();
        st.cfg.search.files = false;
        let old = file_hit(&smooth_platform::files::Hit { name: "old.txt".into(), path: r"C:\old.txt".into(), folder: false });
        for (q, expected) in [
            (r"D:\", r"D:\"),
            (r#"  "d:\项目 A\说明 文档.txt"  "#, r"d:\项目 A\说明 文档.txt"),
            (r"'E:\Program Files\app.exe'", r"E:\Program Files\app.exe"),
            (r"“\\服务器\共享 资料\新项目”", r"\\服务器\共享 资料\新项目"),
            (r"\\nas\share", r"\\nas\share"),
            (r"\\192.0.2.3\Folder\用户's 文件.lnk", r"\\192.0.2.3\Folder\用户's 文件.lnk"),
            ("//nas/共享/abc", "//nas/共享/abc"),
            ("c:/Users/中文/报告.pdf", "c:/Users/中文/报告.pdf"),
        ] {
            assert!(path_input(q), "{q}");
            for hits in [results(&st, q), refresh(&st, q, std::slice::from_ref(&old))] {
                assert_eq!(hits.len(), 1, "{q}");
                assert!(matches!(hits[0].icon, IconRef::Glyph(_)));
                assert!(matches!(&hits[0].act, Act::BrowsePath(p) if p == expected), "{q}");
                assert!(matches!(hits[0].more.as_slice(), [(_, _, Act::Copy(p))] if p == expected), "{q}");
            }
        }
    }
    #[test]
    fn incomplete_and_device_paths_never_become_web_searches() {
        let st = state();
        for q in [
            "D:",
            r#"“D:\临时文件"#,
            r#""C:\Users\me"#,
            r#" "C:\Run.exe" /arg "#,
            r"C:\Program Files\Run.exe --help",
            r"\\",
            r"\\nas\",
            r"\\.\PhysicalDrive0",
            r"\\?\UNC\host\share",
            r"\??\C:\private",
            r"\\nas\pipe\name",
            r"\\nas\IPC$",
            r"C:\nul.txt",
            r"D:\private\Com1",
            r"D:\private\LPT².txt",
            r"D:\private\a.txt:stream",
            r"D:\abc*",
            "D:\\a\nD:\\b",
        ] {
            assert!(path_input(q), "{q}");
            assert!(results(&st, q).is_empty(), "{q}");
        }
    }
    #[test]
    fn path_detection_leaves_protocols_and_search_commands_alone() {
        let st = state();
        for q in ["https://example.org", "x://host", "file:///C:/notes", "shell:Downloads", "ms-settings:display", "gh windows", "timer 10", "cmd /c dir", "example.com"] {
            assert!(!path_input(q), "{q}");
            assert!(results(&st, q).iter().all(|h| !matches!(h.act, Act::BrowsePath(_))), "{q}");
        }
    }
    #[test]
    fn empty_bin_is_only_for_the_shell_folder() {
        let st = state();
        for id in ["::{645FF040-5081-101B-9F08-00AA002F954E}", "shell:RecycleBinFolder", "shell:::{645ff040-5081-101b-9f08-00aa002f954e}"] {
            assert!(with_app(&st, id)[2].iter().any(|x| matches!(x.2, Act::EmptyRecycleBin)));
        }
        for id in ["Recycle Bin", "回收站", "notepad", r"C:\回收站.exe"] {
            assert!(!with_app(&st, id)[2].iter().any(|x| matches!(x.2, Act::EmptyRecycleBin)));
        }
    }
    #[test]
    fn the_obvious_answer_comes_first() {
        let st = state();
        let first = |q: &str| results(&st, q)[0].title.clone();
        assert_eq!(first("notep"), "Notepad");
        assert_eq!(first("2+2*3"), "8");
        assert_eq!(first("timer 10"), "Timer 10m");
        assert!(matches!(results(&st, "计时10分钟")[0].act, Act::Timer(600)));
        assert_eq!(first("таймер 10"), "Timer 10m");
        assert_eq!(first("таймер 1ч 30м"), "Timer 1h 30m");
        assert_eq!(first("yt lofi beats"), "YouTube: lofi beats");
        assert_eq!(first("rust-lang.org"), "rust-lang.org");
        assert_eq!(first("shut"), "Shut down");
        assert_eq!(first("how tall is the eiffel tower"), "how tall is the eiffel tower");
        assert!(results(&st, "  ").is_empty());
    }
    #[test]
    fn pinning_from_the_results_can_be_taken_back() {
        let mut st = state();
        st.results = results(&st, "notep");
        let can = |st: &State, on: bool| st.results[0].more.iter().any(|m| matches!(&m.2, Act::StartPin(id, x) if id == "notepad" && *x == on));
        assert!(can(&st, true) && !can(&st, false));
        st.cfg.bar.start_pins = Some(vec!["notepad".into()]);
        pins_changed(&mut st);
        assert!(can(&st, false) && !can(&st, true));
        assert!(st.results.iter().filter(|h| !matches!(h.act, Act::Launch(_))).all(|h| h.more.is_empty()));
    }
    #[test]
    fn an_app_can_be_found_and_removed() {
        let mut st = state();
        let what = |st: &State, id: &str| with_app(st, id).concat().iter().map(|m| m.1).collect::<Vec<_>>();
        let (at, off) = ("Open file location", "Uninstall…");
        assert!(![at, off].iter().any(|t| what(&st, "notepad").contains(t)));
        (st.apps[0].target, st.apps[0].remove) = (r"C:\Notes\n.exe".into(), Remove::Entry(Default::default()));
        assert!([at, off].iter().all(|t| what(&st, "notepad").contains(t)));
        // Nothing goes without a question.
        assert!(with_app(&st, "notepad")[2].iter().all(|m| matches!(&m.2, Act::Open(What::Menu(Menu::Uninstall(id))) if id == "notepad")));
        (st.apps[1].id, st.apps[1].place) = ("Notion_x!App".into(), r"C:\Apps\Notion".into());
        assert!([at, "App settings"].iter().all(|t| what(&st, "Notion_x!App").contains(t)));
        assert!(what(&st, r"D:\tool.exe").contains(&at));
    }
    /// Reads the sources, so that no text of the interface is forgotten.
    #[test]
    fn everything_has_a_translation() {
        fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
            for f in std::fs::read_dir(dir).unwrap().flatten() {
                if f.path().is_dir() {
                    walk(&f.path(), out);
                } else if f.path().extension().is_some_and(|e| e == "rs") {
                    let s = std::fs::read_to_string(f.path()).unwrap();
                    out.extend(s.split("tr(\"").skip(1).filter_map(|t| Some(t[..t.find("\")")?].to_string())));
                }
            }
        }
        let mut all: Vec<String> = PAGES.iter().map(|p| p.0.to_string()).collect();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        all.retain(|t| !t.contains("\").skip"));
        assert!(all.len() > 300);
        let missing: Vec<_> = all.iter().filter(|t| !smooth_core::i18n::known(t)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
    #[test]
    fn the_web_is_an_option_for_regular_queries() {
        assert!(results(&state(), "zzzz").iter().any(|h| matches!(&h.act, Act::Url(u) if u.contains("zzzz"))));
    }
    #[test]
    fn refresh_drops_uninstalled_apps_and_keeps_files() {
        let mut st = state();
        let mut prev = results(&st, "notep");
        prev.push(file_hit(&smooth_platform::files::Hit { name: "notes.txt".into(), path: r"C:\notes.txt".into(), folder: false }));
        st.apps.retain(|a| a.id != "notepad");
        let after = refresh(&st, "notep", &prev);
        assert!(!after.iter().any(|h| matches!(&h.act, Act::Launch(id) if id == "notepad")));
        assert!(after.iter().any(|h| matches!(&h.icon, IconRef::File(p) if p == r"C:\notes.txt")));
    }
}
