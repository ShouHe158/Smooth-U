//! Notifications that other apps show.
use crate::sqlite::Db;
use crate::Post;
use smooth_core::looks::{Asks, Looks};
use smooth_core::toast::{chrome_click, face, lines, link, Face};
use std::collections::HashSet;
use std::ffi::CStr;
use std::fs::File;
use std::path::PathBuf;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime};
use windows::core::*;
use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::{WaitForSingleObject, INFINITE};
use windows::UI::Notifications::Management::*;
use windows::UI::Notifications::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub aumid: String,
    pub title: String,
    pub body: String,
    /// Seconds since 1970, UTC.
    pub at: i64,
    pub face: Option<Face>,
    /// Where a click leads, when the notification says so itself.
    pub link: Option<Target>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Url(String),
    Chrome(String),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Windows does not let us read them.
    Denied,
    ActivationFailed,
    /// Everything there is, and which of it is new.
    All(Vec<Note>, Vec<u32>),
}
#[derive(Clone, Debug)]
pub enum Cmd {
    Look,
    ActivateChrome(Box<Note>),
    Remove(u32),
    Clear,
    /// Something may have been written.
    Changed,
    /// The end of it. Without this it goes on, even when nobody can ask for anything any more.
    Stop,
}

impl Note {
    pub fn is_chrome_click(&self) -> bool {
        self.id != 0 && !matches!(self.link, Some(Target::Url(_))) && self.aumid.split('.').next().is_some_and(|s| s.eq_ignore_ascii_case("Chrome"))
    }
}

// A Windows id can be reused. Only dispatch the exact notification the
// user saw. Missing payloads must remain available in Notification Center.
fn dispatch(note: &Note, last: &[Note], gone: &HashSet<u32>, activate: impl FnOnce(&str, &str) -> Result<()>) -> bool {
    let Some(Target::Chrome(args)) = &note.link else { return false };
    note.is_chrome_click() && !gone.contains(&note.id) && last.contains(note) && activate(&note.aumid, args).is_ok()
}

// Google Chrome stable's registered toast activator, from Chromium's
// chrome/install_static/google_chrome_install_modes.h. No executable path,
// command line, or COM class is selected by the notification.
fn activate_chrome(sender: &str, args: &str) -> Result<()> {
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_LOCAL_SERVER};
    use windows::Win32::UI::Notifications::INotificationActivationCallback;
    const CHROME: GUID = GUID::from_u128(0xa2c6cb58_c076_425c_acb7_6d19d64428cd);
    unsafe {
        let handler: INotificationActivationCallback = CoCreateInstance(&CHROME, None, CLSCTX_LOCAL_SERVER)?;
        handler.Activate(&HSTRING::from(sender), &HSTRING::from(args), &[])
    }
}

/// How long to wait before looking again when there is something to wait for, and when there is not.
const TURN: Duration = Duration::from_millis(1500);
const IDLE: Duration = Duration::from_secs(60);

/// Windows counts tenths of a microsecond since 1601.
const SECOND: i64 = 10_000_000;
const EPOCH: i64 = 11_644_473_600;

/// The list that Windows itself keeps.
fn database() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\Windows\Notifications\wpndatabase.db"))
}
type Stamp = (u64, SystemTime);
/// Changes whenever a notification comes or goes, and costs next to nothing to ask for. The time in the
/// folder lags behind, only an open file tells the real one.
fn stamp() -> Option<(Stamp, Option<Stamp>)> {
    let of = |p: PathBuf| {
        let m = File::open(p).ok()?.metadata().ok()?;
        Some((m.len(), m.modified().ok()?))
    };
    let db = database()?;
    // New entries go to a second file first, which is not always there.
    Some((of(db.clone())?, of(db.with_extension("db-wal"))))
}

/// Read them from the list that Windows itself keeps. Asking for it makes Windows write that list anew, many megabytes
/// when it is long, and the official way to the words of a notification brings some builds of Windows 11 down, along with
/// whoever asked, as soon as there are three of them. It also leaves out the pictures. `None` when the list cannot be
/// read or looks different than expected. `known` are those from the last time.
fn read(known: &[Note]) -> Option<Vec<Note>> {
    notes(&Db::open(&database()?)?, crate::util::now(), crate::privacy::boot() as i64, known)
}
fn notes(db: &Db, now: i64, booted: i64, known: &[Note]) -> Option<Vec<Note>> {
    // One that has run out stays there for a while. Some are only good until Windows starts anew.
    const ALL: &CStr = c"SELECT n.Id, n.Payload, h.PrimaryId, n.ArrivalTime, CASE WHEN n.ExpiresOnReboot IN (1, 'TRUE') THEN n.BootId END FROM Notification n JOIN NotificationHandler h ON h.RecordId = n.HandlerId WHERE n.Type = 'toast' AND (coalesce(n.ExpiryTime, 0) = 0 OR n.ExpiryTime > ?1)";
    let mut out = vec![];
    for row in db.rows(ALL, (now + EPOCH) * SECOND)? {
        let [id, xml, sender, at, boot] = <[String; 5]>::try_from(row).ok()?;
        // The clock may have been set a little since then.
        if boot.parse::<i64>().is_ok_and(|b| b != 0 && b.saturating_add(300 * SECOND) < booted) {
            continue;
        }
        let mut lines = lines(&xml);
        let title = if lines.is_empty() { String::new() } else { lines.remove(0) };
        out.push(Note {
            id: id.parse().ok()?,
            app: known.iter().find(|n| n.aumid == sender).map_or_else(|| crate::apps::sender_name(&sender), |n| n.app.clone()),
            link: link(&xml).map(Target::Url).or_else(|| chrome_click(&xml, &sender).map(Target::Chrome)),
            aumid: sender,
            title,
            body: lines.join("\n"),
            at: at.parse::<i64>().unwrap_or(0) / SECOND - EPOCH,
            face: face(&xml),
        });
    }
    Some(out)
}
/// The official way, in case the other one stops working.
fn ask(n: &UserNotification) -> Result<Note> {
    // Windows does not say who sent it when the program was not installed as a package.
    let info = n.AppInfo().ok();
    let mut lines = vec![];
    for b in n.Notification()?.Visual()?.Bindings()? {
        for t in b.GetTextElements()? {
            let t = t.Text()?.to_string();
            if !t.trim().is_empty() {
                lines.push(t.trim().to_string());
            }
        }
    }
    let title = if lines.is_empty() { String::new() } else { lines.remove(0) };
    Ok(Note {
        id: n.Id()?,
        app: info.as_ref().and_then(|i| i.DisplayInfo().ok()?.DisplayName().ok()).map(|s| s.to_string()).unwrap_or_default(),
        aumid: info.and_then(|i| i.AppUserModelId().ok()).map(|s| s.to_string()).unwrap_or_default(),
        title,
        body: lines.join("\n"),
        at: n.CreationTime()?.UniversalTime / SECOND - EPOCH,
        face: None,
        link: None,
    })
}

/// Removing or clearing a notification through the listener does not always take: Windows keeps handing
/// the same ones back, so they would reappear. We remember the ids the user got rid of and leave them out
/// until Windows drops them for good. `present` are the ids it lists now.
fn still_gone(gone: &mut HashSet<u32>, present: &[u32]) {
    // Once Windows forgets one, so do we, so a later notification may reuse its id.
    gone.retain(|id| present.contains(id));
}

/// Windows tells when something is written to the folder of the list, so nobody has to go and see. If it does not, this
/// is a clock.
fn watch(tx: Sender<Cmd>) {
    crate::util::thread("notifications-watch", move || unsafe {
        let what = FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_FILE_NAME;
        let mut h = database().and_then(|p| FindFirstChangeNotificationW(&HSTRING::from(p.parent()?.as_os_str()), false, what).ok());
        loop {
            let told = h.is_some_and(|h| WaitForSingleObject(h, INFINITE) == WAIT_OBJECT_0 && FindNextChangeNotification(h).is_ok());
            if tx.send(Cmd::Changed).is_err() {
                break;
            }
            if !told {
                if let Some(h) = h.take() {
                    let _ = FindCloseChangeNotification(h);
                }
            }
            // One notification is dozens of writes within a second.
            std::thread::sleep(if told { Duration::from_millis(250) } else { TURN });
        }
        if let Some(h) = h {
            let _ = FindCloseChangeNotification(h);
        }
    });
}

pub fn start(post: Post<Event>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let _ = tx.send(Cmd::Look);
    watch(tx.clone());
    crate::util::thread("notifications", move || {
        let Ok(l) = UserNotificationListener::Current() else { return post(Event::Denied) };
        let allowed = |s: Result<UserNotificationListenerAccessStatus>| s.is_ok_and(|s| s == UserNotificationListenerAccessStatus::Allowed);
        let mut denied = !allowed(l.GetAccessStatus()) && !allowed(l.RequestAccessAsync().and_then(|a| a.join()));
        if denied {
            post(Event::Denied);
        }
        // An explicit request still needs a reply if the first read fails or the list is empty.
        let mut forced = false;
        let mut last: Vec<Note> = vec![];
        // Since when it cannot be read, and when to ask Windows instead.
        let (mut late, mut asks): (Option<Instant>, _) = (None, Asks::default());
        let mut seen: Option<HashSet<u32>> = None;
        // The ones the user removed or cleared, kept out until Windows stops listing them.
        let mut gone: HashSet<u32> = HashSet::new();
        let (mut looks, mut before) = (Looks::default(), Instant::now());
        loop {
            // The change event only works for packaged apps, so see whether something was written. Now and then look
            // anyway: some run out.
            match rx.recv_timeout(if looks.quiet() { IDLE.saturating_sub(before.elapsed()) } else { TURN }) {
                Ok(Cmd::ActivateChrome(note)) => {
                    // Dispatch before removing. A dismissal can close the site's notification.
                    if !dispatch(&note, &last, &gone, activate_chrome) {
                        post(Event::ActivationFailed);
                        continue;
                    }
                    let id = note.id;
                    let _ = l.RemoveNotification(id);
                    gone.insert(id);
                    forced = true;
                    looks.again();
                }
                Ok(Cmd::Remove(id)) => {
                    let _ = l.RemoveNotification(id);
                    gone.insert(id);
                    forced = true;
                    looks.again();
                }
                Ok(Cmd::Clear) => {
                    let _ = l.ClearNotifications();
                    gone.extend(last.iter().map(|n| n.id));
                    forced = true;
                    looks.again();
                }
                Ok(Cmd::Look) => {
                    forced = true;
                    looks.again();
                }
                Ok(Cmd::Changed) | Err(RecvTimeoutError::Timeout) => {}
                Ok(Cmd::Stop) | Err(_) => break,
            }
            if before.elapsed() >= IDLE {
                looks.again();
            }
            // Before the look: what is written during it counts for the next one.
            if !looks.due(stamp()) {
                continue;
            }
            before = Instant::now();
            let access = l.GetAccessStatus();
            if !allowed(access.clone()) {
                // It can be taken back at any time. No answer is not a no.
                if access.is_ok() && !std::mem::replace(&mut denied, true) {
                    post(Event::Denied);
                }
                looks.again();
                continue;
            }
            let (ids, mut now): (Vec<u32>, Vec<Note>) = match read(&last) {
                Some(v) => {
                    late = None;
                    (v.iter().map(|n| n.id).collect(), v)
                }
                // Windows may be busy with it.
                None if late.get_or_insert_with(Instant::now).elapsed() < 5 * TURN => {
                    looks.again();
                    continue;
                }
                None => {
                    let mark = stamp();
                    if asks.due(mark, Instant::now()) {
                        let list = l.GetNotificationsAsync(NotificationKinds::Toast).and_then(|a| a.join());
                        asks.asked(Instant::now(), list.is_ok());
                        // To see how it was left.
                        looks.again();
                        let Ok(list) = list else { continue };
                        ((&list).into_iter().filter_map(|n| n.Id().ok()).collect(), list.into_iter().filter_map(|n| ask(&n).ok()).collect())
                    } else if seen.is_some() {
                        if !asks.knows(&mark) {
                            looks.again();
                        }
                        // Still the same, except for what the user got rid of.
                        (last.iter().map(|n| n.id).chain(gone.iter().copied()).collect(), last.clone())
                    } else {
                        looks.again();
                        continue;
                    }
                }
            };
            still_gone(&mut gone, &ids);
            now.retain(|n| !n.title.is_empty() || !n.body.is_empty());
            // Leave out the ones the user got rid of, so a closed panel stays cleared.
            now.retain(|n| !gone.contains(&n.id));
            now.sort_by_key(|n| std::cmp::Reverse((n.at, n.id)));
            let ids: HashSet<u32> = now.iter().map(|n| n.id).collect();
            // What was there before we started is not news.
            let new = seen.as_ref().map_or(vec![], |s| {
                now.iter().filter(|n| !s.contains(&n.id) || last.iter().any(|old| old.id == n.id && n.at >= old.at && (old.title != n.title || old.body != n.body))).map(|n| n.id).collect()
            });
            // Even an empty list tells the shell that the listener is ready to replace native banners.
            let announce = forced || denied || seen.is_none();
            forced = false;
            denied = false;
            seen = Some(ids);
            if announce || now != last {
                last = now.clone();
                post(Event::All(now, new));
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrome_click_is_bound_to_the_original_toast() {
        let args = "0|1|Default||0|https://x.com/|p#42";
        let note = Note { id: 7, at: 11, app: "Chrome".into(), aumid: "Chrome".into(), title: "Post".into(), body: String::new(), face: None, link: Some(Target::Chrome(args.into())) };
        let current = std::slice::from_ref(&note);
        let gone = HashSet::new();
        assert!(dispatch(&note, current, &gone, |app, launch| {
            assert_eq!((app, launch), ("Chrome", args));
            Ok(())
        }));
        assert!(!dispatch(&note, current, &gone, |_, _| Err(Error::from_hresult(HRESULT(-1)))));
        assert!(!dispatch(&note, current, &HashSet::from([7]), |_, _| panic!()));
        let replacement = Note { link: Some(Target::Chrome(format!("{args}x"))), ..note.clone() };
        assert!(!dispatch(&replacement, current, &gone, |_, _| panic!()));
        let unavailable = Note { link: None, ..note.clone() };
        assert!(unavailable.is_chrome_click());
        assert!(!dispatch(&unavailable, std::slice::from_ref(&unavailable), &gone, |_, _| panic!()));
    }

    #[test]
    fn reading_toasts_preserves_chrome_clicks() {
        let db = Db::open(std::path::Path::new(":memory:")).unwrap();
        for sql in [
            c"CREATE TEMP TABLE NotificationHandler (RecordId, PrimaryId)",
            c"CREATE TEMP TABLE Notification (Id, HandlerId, Type, Payload, ExpiryTime, ArrivalTime, ExpiresOnReboot, BootId)",
            c"INSERT INTO NotificationHandler VALUES (1, 'Chrome.abc')",
            cr#"INSERT INTO Notification VALUES (7, 1, 'toast', '<toast launch="0|1|Profile 2||0|https://x.com/|p#42|a&amp;b"><visual><binding><text>Post</text></binding></visual></toast>', NULL, 116444736110000000, 0, 0)"#,
        ] {
            db.rows(sql, 0).unwrap();
        }
        let known = Note { id: 7, app: "Chrome".into(), aumid: "Chrome.abc".into(), title: "Post".into(), body: String::new(), at: 11, face: None, link: None };
        let all = notes(&db, 1000, 0, std::slice::from_ref(&known)).unwrap();
        assert_eq!(all, [Note { link: Some(Target::Chrome("0|1|Profile 2||0|https://x.com/|p#42|a&b".into())), ..known }]);
    }

    #[test]
    fn only_current_toasts_are_read() {
        let db = Db::open(std::path::Path::new(":memory:")).unwrap();
        assert!(notes(&db, 0, 0, &[]).is_none(), "a list that looks different is not an empty one");
        for sql in [
            c"CREATE TEMP TABLE NotificationHandler (RecordId, PrimaryId)",
            c"CREATE TEMP TABLE Notification (Id, HandlerId, Type, Payload, ExpiryTime, ArrivalTime, ExpiresOnReboot, BootId)",
            c"INSERT INTO NotificationHandler VALUES (1, 'Some.App')",
            c"INSERT INTO Notification SELECT column1, 1, column2, '<toast><visual><binding><text>Hi</text><text>there</text></binding></visual></toast>', (column3 + 11644473600) * 10000000, (900 + 11644473600) * 10000000, column4, column5 * 10000000
              FROM (VALUES (1, 'toast', 1001, 0, 100), (2, 'toast', 1000, 0, 500), (3, 'toast', -11644473600, 1, 500), (4, 'toast', NULL, 'TRUE', 0), (5, 'badge', 1001, 0, 500),
                            (6, 'toast', NULL, 1, 100), (7, 'toast', NULL, 'TRUE', 100), (8, 'toast', NULL, 1, 450))",
        ] {
            db.rows(sql, 0).unwrap();
        }
        let known = Note { id: 9, app: "Some app".into(), aumid: "Some.App".into(), title: String::new(), body: String::new(), at: 0, face: None, link: None };
        let all = notes(&db, 1000, 500 * SECOND, std::slice::from_ref(&known)).unwrap();
        assert_eq!(all.iter().map(|n| n.id).collect::<Vec<_>>(), [1, 3, 4, 8], "2 has run out, 5 is no toast, 6 and 7 are from before the restart");
        assert_eq!(all[0], Note { id: 1, title: "Hi".into(), body: "there".into(), at: 900, ..known });
    }

    #[test]
    fn cleared_notifications_stay_gone_until_windows_drops_them() {
        // The user cleared while 1, 2 and 3 were listed.
        let mut gone = HashSet::from([1, 2, 3]);
        // Windows keeps handing the same ones back: still left out, so the reopened panel is empty.
        still_gone(&mut gone, &[3, 2, 1]);
        assert_eq!(gone, HashSet::from([1, 2, 3]));
        // Windows finally drops 2: forgotten, the other two stay out.
        still_gone(&mut gone, &[1, 3]);
        assert_eq!(gone, HashSet::from([1, 3]));
        // A genuinely new notification is not held back.
        still_gone(&mut gone, &[1, 3, 4]);
        assert!(!gone.contains(&4));
        // Once they all leave, nothing is remembered and an id may be reused.
        still_gone(&mut gone, &[]);
        assert!(gone.is_empty());
    }

    #[test]
    fn one_removed_notification_does_not_come_back() {
        // The user dismissed 7 while 7 and 8 were listed.
        let mut gone = HashSet::from([7]);
        still_gone(&mut gone, &[7, 8]);
        assert!(gone.contains(&7), "held back while Windows still lists it");
        still_gone(&mut gone, &[8]);
        assert!(gone.is_empty(), "forgotten once Windows drops it");
    }
}
