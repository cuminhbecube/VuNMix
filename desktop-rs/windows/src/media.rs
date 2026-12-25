use crate::host;
use anyhow::{ensure, Result};
use std::sync::Arc;
use windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP};
use windows::{Media::Control::*, Storage::Streams::DataReader};
#[derive(Default, Clone)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub app: String,
    pub playing: bool,
    pub pos: u16,
    pub duration: u16,
    pub artwork: Option<Arc<Vec<u8>>>,
}
type Session = GlobalSystemMediaTransportControlsSession;
fn active() -> Result<Session> {
    Ok(
        GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?
            .get()?
            .GetCurrentSession()?,
    )
}
fn art(props: &GlobalSystemMediaTransportControlsSessionMediaProperties) -> Result<Arc<Vec<u8>>> {
    let stream = props.Thumbnail()?.OpenReadAsync()?.get()?;
    let n = stream.Size()?;
    ensure!((1..=4_194_304).contains(&n), "Invalid thumbnail size");
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    let mut bytes = vec![0; reader.LoadAsync(n as u32)?.get()? as usize];
    reader.ReadBytes(&mut bytes)?;
    let img = image::load_from_memory(&bytes)?
        .resize_exact(16, 16, image::imageops::FilterType::Triangle)
        .to_rgb8();
    Ok(Arc::new(host::rgb565(&img)))
}
pub fn current(last: &Track) -> Result<Track> {
    let session = active()?;
    let props = session.TryGetMediaPropertiesAsync()?.get()?;
    let title = props.Title()?.to_string();
    let artist = props.Artist()?.to_string();
    let app = session.SourceAppUserModelId()?.to_string();
    let playing = session.GetPlaybackInfo()?.PlaybackStatus()?
        == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let mut pos = 0;
    let mut duration = 0;
    if let Ok(t) = session.GetTimelineProperties() {
        let secs = |n: i64| (n / 10_000_000).clamp(0, 65535) as u16;
        let start = t.StartTime()?.Duration;
        let mut elapsed = t.Position()?.Duration.saturating_sub(start);
        if playing {
            if let Ok(since_epoch) =
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            {
                let now = 116444736000000000i64 + (since_epoch.as_nanos() / 100) as i64;
                let last = t.LastUpdatedTime()?.UniversalTime;
                if last > 0 {
                    elapsed = elapsed.saturating_add(now.saturating_sub(last).max(0))
                }
            }
        }
        pos = secs(elapsed);
        duration = secs(t.EndTime()?.Duration.saturating_sub(start));
        if duration > 0 {
            pos = pos.min(duration)
        }
    }
    let artwork = if last.artwork.is_some()
        && title == last.title
        && artist == last.artist
        && app == last.app
    {
        last.artwork.clone()
    } else {
        art(&props).ok()
    };
    Ok(Track {
        title,
        artist,
        app,
        playing,
        pos,
        duration,
        artwork,
    })
}
pub fn control(id: u8) {
    let key = match id {
        1 => 0xb3,
        2 => 0xb0,
        3 => 0xb1,
        4 => 0xb2,
        _ => return,
    };
    let result = active().and_then(|s| {
        Ok(match id {
            1 => s.TryTogglePlayPauseAsync()?,
            2 => s.TrySkipNextAsync()?,
            3 => s.TrySkipPreviousAsync()?,
            _ => s.TryStopAsync()?,
        }
        .get()?)
    });
    if !result.unwrap_or(false) {
        unsafe {
            keybd_event(key, 0, Default::default(), 0);
            keybd_event(key, 0, KEYEVENTF_KEYUP, 0)
        }
    }
}
pub fn legacy() -> Track {
    use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
    unsafe extern "system" fn check(win: HWND, user: LPARAM) -> BOOL {
        if !IsWindowVisible(win).as_bool() {
            return BOOL(1);
        }
        let mut text = [0; 512];
        let n = GetWindowTextW(win, &mut text);
        if n <= 0 {
            return BOOL(1);
        }
        let text = String::from_utf16_lossy(&text[..n as usize]);
        let mut pid = 0;
        GetWindowThreadProcessId(win, Some(&mut pid));
        let path = host::process_path(pid).to_lowercase();
        let name = if path.ends_with("\\vlc.exe") {
            "VLC"
        } else if path.ends_with("\\spotify.exe") {
            "Spotify"
        } else {
            return BOOL(1);
        };
        let text = text.trim_end_matches(" - VLC media player");
        if matches!(
            text,
            "Spotify" | "Spotify Premium" | "VLC media player" | ""
        ) {
            return BOOL(1);
        }
        let (artist, title) = text.split_once(" - ").unwrap_or((name, text));
        // EnumWindows is synchronous, and the stack slot outlives this call.
        let track = &mut *(user.0 as *mut Track);
        track.title = title.to_string();
        track.artist = artist.to_string();
        track.app = name.into();
        track.playing = true;
        BOOL(0)
    }
    let mut track = Track::default();
    unsafe {
        let _ = EnumWindows(Some(check), LPARAM(&mut track as *mut Track as isize));
    }
    track
}
