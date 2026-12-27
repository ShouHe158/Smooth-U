//! Integration for the locally installed desktop tools. Only the opted-in shell
//! calls handle, on a worker thread. A missing tool leaves the original action available.
use smooth_platform::{util, wins};
use std::path::Path;
use std::time::Duration;
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, PostMessageW, HWND_MESSAGE, WM_HOTKEY};

pub const RUPIX: &str = r"D:\系统工具\Rupix\rupix.exe";
pub const CALC: &str = r"D:\系统工具\RustCalc\rustcalc-windows-x86_64.exe";
pub const RIO: &str = r"D:\系统工具\Rio\rio.exe";
pub const DISK: &str = r"D:\系统工具\SquirrelDisk\SquirrelDisk.exe";
pub const VIEWER: &str = r"D:\系统工具\Simple Image Viewer\SimpleImageViewer.exe";
pub const PDF: &str = r"D:\系统工具\PdfCraft\pdfcraft.exe";
pub const GLAZE: &str = r"D:\系统工具\GlazeWM\启动 GlazeWM.lnk";

type Tool = (&'static str, &'static str);
const CALCULATOR: Tool = ("RustCalc", CALC);
const SNIP: Tool = ("Rupix", "ms-screenclip:");
const TERMINAL: Tool = ("Rio", RIO);
const PHOTOS: Tool = ("Simple Image Viewer", VIEWER);

/// Match a complete shell identifier, shortcut target or unparameterized launch request.
/// This also runs on the search path. Never resolve files or inspect shortcut arguments here.
pub fn replacement(id: &str, target: &str) -> Option<(&'static str, &'static str)> {
    fn identify(value: &str) -> Option<Tool> {
        let value = value.trim();
        let value = value.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(value);
        if value.is_empty() {
            return None;
        }
        let lower = value.to_ascii_lowercase();
        let packaged = lower.strip_prefix(r"shell:appsfolder\").unwrap_or(&lower);
        match packaged {
            "microsoft.windowscalculator_8wekyb3d8bbwe!app" => return Some(CALCULATOR),
            "microsoft.screensketch_8wekyb3d8bbwe!app" => return Some(SNIP),
            "microsoft.windowsterminal_8wekyb3d8bbwe!app" => return Some(TERMINAL),
            "microsoft.windows.photos_8wekyb3d8bbwe!app" => return Some(PHOTOS),
            _ => {}
        }
        match lower.as_str() {
            "calc" | "calc.exe" | "calculator:" | "ms-calculator:" => Some(CALCULATOR),
            "snippingtool" | "snippingtool.exe" | "ms-screenclip:" | "ms-screensketch:" => Some(SNIP),
            "wt" | "wt.exe" => Some(TERMINAL),
            "ms-photos:" => Some(PHOTOS),
            r"d:\系统工具\glazewm\glazewm.exe" => Some(("GlazeWM", GLAZE)),
            _ => {
                // Only exact Windows locations count. A private copy or a path with arguments
                // must keep its own behavior, even if the final component is calc.exe or wt.exe.
                static ROOTS: std::sync::LazyLock<[(String, Tool); 5]> = std::sync::LazyLock::new(|| {
                    let root = std::env::var("SystemRoot").unwrap_or_default();
                    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
                    [
                        (format!(r"{root}\System32\calc.exe"), CALCULATOR),
                        (format!(r"{root}\System32\SnippingTool.exe"), SNIP),
                        (format!(r"{root}\SysWOW64\calc.exe"), CALCULATOR),
                        (format!(r"{local}\Microsoft\WindowsApps\SnippingTool.exe"), SNIP),
                        (format!(r"{local}\Microsoft\WindowsApps\wt.exe"), TERMINAL),
                    ]
                });
                ROOTS.iter().find_map(|(path, tool)| (Path::new(path).is_absolute() && path.eq_ignore_ascii_case(value)).then_some(*tool))
            }
        }
    }
    identify(id).or_else(|| identify(target))
}

/// Rupix 0.3.0 uses rgpui-windows 1.7.0. The message-only window handles
/// WM_HOTKEY id 1 as interactive region selection and id 2 as full screen. Other GPUI apps have the
/// same class. Check the entire executable path, never just the window class.
/// Do not synthesize keyboard input or take an automatic screenshot.
fn rupix_window() -> Option<HWND> {
    let mut after = None;
    for _ in 0..128 {
        let hwnd = unsafe { FindWindowExW(Some(HWND_MESSAGE), after, w!("Zed::PlatformWindow"), None) }.ok()?;
        if util::process_path(wins::pid(hwnd)).is_some_and(|p| p.eq_ignore_ascii_case(RUPIX)) {
            return Some(hwnd);
        }
        after = Some(hwnd);
    }
    None
}

pub fn full_screen() -> bool {
    rupix_action(2)
}

fn rupix_action(id: usize) -> bool {
    if !Path::new(RUPIX).is_file() {
        return false;
    }
    let mut target = rupix_window();
    if target.is_none() && util::open(RUPIX) {
        for _ in 0..35 {
            std::thread::sleep(Duration::from_millis(100));
            target = rupix_window();
            if target.is_some() {
                std::thread::sleep(Duration::from_millis(300));
                break;
            }
        }
    }
    target.is_some_and(|hwnd| {
        // Re-check the owner in case the app restarted during launch.
        util::process_path(wins::pid(hwnd)).is_some_and(|p| p.eq_ignore_ascii_case(RUPIX)) && unsafe { PostMessageW(Some(hwnd), WM_HOTKEY, WPARAM(id), LPARAM(0)).is_ok() }
    })
}

pub fn handle(target: &str) -> bool {
    // Resolve once: ms-screenclip: is both a Windows URI and our region action.
    let target = replacement("", target).map_or(target, |(_, action)| action);
    match target {
        "ms-screenclip:" => rupix_action(1),
        "ms-settings:storagesense" | DISK => Path::new(DISK).is_file() && util::open(DISK),
        VIEWER | GLAZE => Path::new(target).is_file() && util::open(target),
        CALC => (Path::new(CALC).is_file() && util::open(CALC)) || util::open("calc.exe"),
        RIO => {
            let home = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from).filter(|dir| dir.is_dir());
            let mut command = std::process::Command::new(RIO);
            if let Some(dir) = home {
                command.current_dir(dir);
            }
            command.spawn().is_ok()
        }
        _ => {
            // Only ordinary local documents in search results. Directories, links and
            // commands remain with the original handlers. Never turn a URL into a path.
            let path = Path::new(target);
            if !matches!(path.components().next(), Some(std::path::Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_))) || !path.is_absolute() {
                return false;
            }
            let Some(tool) = viewer(path) else { return false };
            path.is_file() && std::process::Command::new(tool).arg(path).spawn().is_ok()
        }
    }
}

fn viewer(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" | "jpe" | "jfif" | "png" | "bmp" | "gif" | "webp" | "avif" | "ico" | "tiff" | "tif" | "heic" | "heif" | "hif" | "jxl" => Some(VIEWER),
        "pdf" => Some(PDF),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_documents_keep_their_file_type() {
        assert_eq!(viewer(Path::new(r"D:\文件 名.Jfif")), Some(VIEWER));
        assert_eq!(viewer(Path::new(r"D:\文件.PdF")), Some(PDF));
        for name in [r"D:\a.jpg.exe", r"D:\a.pdf.lnk", r"D:\a.psd", ""] {
            assert_eq!(viewer(Path::new(name)), None);
        }
    }
    #[test]
    fn exact_packages_and_bare_launches() {
        for (id, expected) in [
            ("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", CALCULATOR),
            (r"shell:AppsFolder\Microsoft.ScreenSketch_8wekyb3d8bbwe!App", SNIP),
            ("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", TERMINAL),
            ("Microsoft.Windows.Photos_8wekyb3d8bbwe!App", PHOTOS),
            ("CaLc.ExE", CALCULATOR),
            ("ms-calculator:", CALCULATOR),
            ("calculator:", CALCULATOR),
            ("ms-photos:", PHOTOS),
            ("ms-screenclip:", SNIP),
            ("ms-screensketch:", SNIP),
            ("wt.exe", TERMINAL),
            (r"D:\系统工具\GlazeWM\glazewm.exe", ("GlazeWM", GLAZE)),
        ] {
            assert_eq!(replacement(id, ""), Some(expected));
            assert_eq!(replacement("", id), Some(expected));
        }
        let root = std::env::var("SystemRoot").unwrap();
        let local = std::env::var("LOCALAPPDATA").unwrap();
        assert_eq!(replacement("", &format!(r#""{root}\System32\CALC.EXE""#)), Some(CALCULATOR));
        assert_eq!(replacement("", &format!(r"{local}\Microsoft\WindowsApps\wt.exe")), Some(TERMINAL));
    }
    #[test]
    fn no_filename_matching_or_argument_loss() {
        for other in [
            r"D:\Portable\calc.exe",
            r"C:\temp\WindowsTerminal.exe",
            r"D:\apps\GlazeWM\glazewm.exe",
            r"D:\系统工具\GlazeWM\glazewm.exe start -c other.yaml",
            "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App2",
            "wt.exe -d .",
            "ms-calculator:?snapshot=123",
            "ms-photos:viewer?fileName=one.jpg",
            "ms-screenclip://capture/video",
            "ms-screensketch:edit?source=test",
            "ms-settings:",
            "https://example.org/calc.exe",
            CALC,
            RIO,
            VIEWER,
            RUPIX,
            GLAZE,
        ] {
            assert_eq!(replacement(other, ""), None, "{other}");
            assert_eq!(replacement("", other), None, "{other}");
        }
    }
    #[test]
    fn ordinary_urls_and_settings_are_untouched() {
        for s in ["ms-settings:", "ms-settings:display", "ms-screenclip:?other", "https://example.org/", "calc.exe /unrelated", r"D:\a.pdf.lnk"] {
            assert!(!handle(s));
        }
    }
    #[test]
    #[ignore = "read-only check on a desktop where Rupix 0.3.0 is running"]
    fn finds_only_the_installed_rupix() {
        let hwnd = rupix_window().expect("Rupix integration endpoint");
        assert!(util::process_path(wins::pid(hwnd)).unwrap().eq_ignore_ascii_case(RUPIX));
    }
}
