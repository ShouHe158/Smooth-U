//! Match album artwork locally first. A single worker drops superseded
//! requests, and the UI checks the song again before displaying a result.
use super::Track;
use crate::{
    image::{self, Pixels},
    sqlite::Db,
    web, Post,
};
use serde_json::Value;
use std::{
    path::Path,
    sync::{
        mpsc::{channel, Sender},
        Arc,
    },
    time::Duration,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    app: String,
    title: String,
    artist: String,
    online: bool,
}
impl Request {
    pub fn for_track(t: &Track, online: bool) -> Option<Self> {
        if t.cover.is_some() || t.artist.trim().is_empty() || t.title.trim().is_empty() {
            return None;
        }
        let id = t.app.to_lowercase();
        if t.desktop.is_none() && !["cloudmusic", "netease", "qqmusic", "kugou", "kuwo", "kwmusic", "spotify", "foobar2000", "applemusic", "zunemusic"].iter().any(|s| id.contains(s)) {
            return None;
        }
        Some(Self { app: id, title: t.title.clone(), artist: t.artist.clone(), online })
    }
    fn netease(&self) -> bool {
        self.app.contains("cloudmusic") || self.app.contains("netease")
    }
}

fn fold(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}
fn artist_matches(actual: &str, credit: &str) -> bool {
    let a = fold(actual);
    !a.is_empty() && (fold(credit) == a || credit.split(['/', ',', '、', '&', ';']).any(|x| fold(x) == a))
}
fn picture_id(json: &str, req: &Request) -> Option<i64> {
    let obj: Value = serde_json::from_str(json).ok()?;
    if fold(obj["name"].as_str()?) != fold(&req.title) {
        return None;
    }
    let artists = obj["artists"].as_array()?;
    if !artists.iter().any(|v| v["name"].as_str().is_some_and(|name| artist_matches(name, &req.artist))) {
        return None;
    }
    let url = obj["album"]["picUrl"].as_str().or_else(|| obj["album"]["cover"].as_str())?;
    let id = url.split('?').next()?.rsplit('/').next()?.split('.').next()?.parse::<i64>().ok()?;
    (id > 0).then_some(id)
}
fn netease(root: &Path, req: &Request) -> Option<Pixels> {
    let id = Db::open(&root.join("Library/webdb.dat"))?
        .rows(c"SELECT jsonStr FROM historyTracks WHERE length(jsonStr)<131072 ORDER BY playtime DESC LIMIT 48", 0)?
        .iter()
        .find_map(|r| picture_id(r.first()?, req))?;
    let dir = root.join("Statics");
    let rows = Db::open(&dir.join("index.dat"))?.rows(c"SELECT path FROM cache WHERE url LIKE '%/' || ?1 || '.%' AND size BETWEEN 256 AND 4194304 ORDER BY size DESC LIMIT 96", id)?;
    for row in rows {
        let Some(name) = row.first() else { continue };
        if name.len() != 36 || !name.strip_suffix(".dat").is_some_and(|s| s.bytes().all(|c| c.is_ascii_hexdigit())) {
            continue;
        }
        let path = dir.join(name);
        if !path.metadata().is_ok_and(|m| m.len() <= 4194304) {
            continue;
        }
        if let Ok(pic) = image::load(&path.to_string_lossy(), 400) {
            if pic.w >= 32 && pic.w.abs_diff(pic.h) < 5 {
                return Some(pic);
            }
        }
    }
    None
}
fn online(req: &Request) -> Option<Pixels> {
    if !req.online {
        return None;
    }
    let escape = |s: &str| s.replace(['"', '\\'], " ");
    let q = smooth_core::search::encode(&format!("recording:\"{}\" AND artist:\"{}\"", escape(&req.title), escape(&req.artist)));
    let body = web::fetch(&format!("https://musicbrainz.org/ws/2/recording?fmt=json&limit=5&query={q}"), 1024 * 1024, |_| {}).ok()?;
    let data: Value = serde_json::from_slice(&body).ok()?;
    for song in data["recordings"].as_array()? {
        if song["title"].as_str().is_none_or(|s| fold(s) != fold(&req.title)) {
            continue;
        }
        if !song["artist-credit"].as_array().is_some_and(|a| a.iter().any(|v| v["name"].as_str().is_some_and(|s| artist_matches(s, &req.artist)))) {
            continue;
        }
        let id = song["releases"][0]["id"].as_str()?;
        if id.len() != 36 || !id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-') {
            continue;
        }
        let bytes = web::fetch(&format!("https://coverartarchive.org/release/{id}/front-250"), 4 * 1024 * 1024, |_| {}).ok()?;
        return image::decode(&bytes, 400).ok();
    }
    None
}
fn local(req: &Request) -> Option<Pixels> {
    if !req.netease() {
        return None;
    }
    let base = std::env::var_os("LOCALAPPDATA")?;
    netease(&Path::new(&base).join("NetEase/CloudMusic"), req)
}
pub type Response = (Request, Arc<Pixels>);
pub fn worker(post: Post<Response>) -> Sender<Option<Request>> {
    let (tx, rx) = channel::<Option<Request>>();
    crate::util::thread("album-art", move || {
        let mut next = rx.recv();
        'songs: while let Ok(item) = next {
            let item = rx.try_iter().last().unwrap_or(item);
            if let Some(req) = item {
                let mut found = local(&req);
                // The player may update its cache a little after the title.
                if found.is_none() && (req.netease() || req.online) {
                    match rx.recv_timeout(Duration::from_millis(1500)) {
                        Ok(v) => {
                            next = Ok(v);
                            continue 'songs;
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                        _ => {}
                    }
                    found = local(&req);
                    if found.is_none() && req.online {
                        if let Ok(v) = rx.try_recv() {
                            next = Ok(v);
                            continue 'songs;
                        }
                        found = online(&req);
                    }
                }
                if let Some(p) = found {
                    post((req, Arc::new(p)))
                }
            }
            next = rx.recv();
        }
    });
    tx
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_name_different_artist() {
        let req = Request { app: "cloudmusic.exe".into(), title: "雨".into(), artist: "甲 / 乙".into(), online: false };
        let json = r#"{"name":"雨","artists":[{"name":"甲"}],"album":{"picUrl":"https://example.org/123.jpg?x"}}"#;
        assert_eq!(picture_id(json, &req), Some(123));
        assert_eq!(picture_id(&json.replace('甲', "丙"), &req), None);
        assert_eq!(picture_id(&json.replace('雨', "雪"), &req), None);
        assert!(online(&req).is_none());
    }
    #[test]
    #[ignore = "needs a local NetEase cache"]
    fn cached_artwork() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let root = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("NetEase/CloudMusic");
        let rows = Db::open(&root.join("Library/webdb.dat")).unwrap().rows(c"SELECT jsonStr FROM historyTracks ORDER BY playtime DESC LIMIT 1", 0).unwrap();
        let obj: Value = serde_json::from_str(&rows[0][0]).unwrap();
        let req = Request { app: "cloudmusic.exe".into(), title: obj["name"].as_str().unwrap().into(), artist: obj["artists"][0]["name"].as_str().unwrap().into(), online: false };
        let p = local(&req).unwrap();
        println!("local artwork {}x{}", p.w, p.h);
        assert!(p.w >= 32);
    }
}
