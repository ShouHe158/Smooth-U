//! Optional on-device check. Read capabilities only; never send transport or volume commands.
use smooth_platform::{audio, media};
use std::sync::{mpsc, Arc};
use std::time::Duration;

#[test]
#[ignore = "requires NetEase Cloud Music playing on the default output device"]
fn cloud_music_controls_are_available() {
    let (track_tx, track_rx) = mpsc::channel();
    let _player = media::start(
        Arc::new(move |track| {
            if let Some(t) = track.filter(|t| t.desktop == Some("网易云音乐")) {
                let _ = track_tx.send((t.app, t.can_prev, t.can_next));
            }
        }),
        Arc::new(|_| {}),
    );
    let (source, prev, next) = track_rx.recv_timeout(Duration::from_secs(5)).expect("No NetEase desktop source found");
    assert!(prev && next, "NetEase transport window was not identified");
    let (audio_tx, audio_rx) = mpsc::channel();
    let mixer = audio::start(Arc::new(move |sound| {
        if sound.player_session(&source, &[]).is_some() {
            let _ = audio_tx.send(());
        }
    }));
    mixer.send(audio::Cmd::Watch(true)).unwrap();
    audio_rx.recv_timeout(Duration::from_secs(4)).expect("No unique matching volume control");
    let _ = mixer.send(audio::Cmd::Watch(false));
}
