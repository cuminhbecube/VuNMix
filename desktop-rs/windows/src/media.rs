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
        pos = secs(t.Position()?.Duration);
        duration = secs(t.EndTime()?.Duration)
    }
    let artwork = if title == last.title && artist == last.artist && app == last.app {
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
