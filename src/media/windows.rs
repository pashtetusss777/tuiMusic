use super::Spectrum;
use crate::{
    players::{Track, Update},
    Shared,
};
use std::{
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use wasapi::{
    AudioClient, DeviceEnumerator, Direction, SampleType, SessionState, StreamMode, WasapiError,
    WaveFormat,
};
use windows::{
    core::Result,
    Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::{Buffer, DataReader, InputStreamOptions},
    Win32::{
        Foundation::CloseHandle,
        System::{
            Diagnostics::ToolHelp::*,
            RemoteDesktop::ProcessIdToSessionId,
            WinRT::{RoInitialize, RO_INIT_MULTITHREADED},
        },
    },
};

fn artwork(props: &Properties) -> Result<Vec<u8>> {
    let stream = props.Thumbnail()?.OpenReadAsync()?.join()?;
    let size = stream.Size()?;
    if !(1..8_388_608).contains(&size) {
        return Ok(vec![]);
    }
    let size = size as u32;
    let data = stream
        .ReadAsync(&Buffer::Create(size)?, size, InputStreamOptions::None)?
        .join()?;
    let mut bytes = vec![0; data.Length()? as usize];
    DataReader::FromBuffer(&data)?.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

#[derive(Default)]
struct Artwork {
    key: String,
    url: String,
    revision: u64,
}

fn read(manager: &Manager, cache: &mut Artwork, state: &Shared) -> Result<Option<Track>> {
    for session in manager.GetSessions()? {
        if !session
            .SourceAppUserModelId()?
            .to_string()
            .to_ascii_lowercase()
            .contains("spotify")
        {
            continue;
        }
        let playback = session.GetPlaybackInfo()?;
        let playing = match playback.PlaybackStatus()? {
            Status::Playing => true,
            Status::Paused => false,
            _ => continue,
        };
        let info = session.TryGetMediaPropertiesAsync()?.join()?;
        let title = info.Title()?.to_string();
        if title.trim().is_empty() {
            continue;
        }
        let artist = info.Artist()?.to_string();
        let key = format!("{title}\n{artist}\n{}", info.AlbumTitle()?);
        if key != cache.key || cache.url.is_empty() {
            let bytes = artwork(&info).unwrap_or_default();
            cache.key = key;
            cache.revision += 1;
            cache.url = if bytes.is_empty() {
                String::new()
            } else {
                format!("/cover?v={}", cache.revision)
            };
            state.lock().unwrap().cover = bytes;
        }
        let time = session.GetTimelineProperties()?;
        let rate = playback
            .PlaybackRate()
            .and_then(|r| r.Value())
            .ok()
            .filter(|r| *r > 0. && *r <= 16.)
            .unwrap_or(1.);
        let mut position = time.Position()?.Duration as f64 / 1e7;
        let duration = (time.EndTime()?.Duration as f64 / 1e7).max(0.);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        let age = now + 11_644_473_600. - time.LastUpdatedTime()?.UniversalTime as f64 / 1e7;
        if playing && age > 0. && age < duration {
            position += age * rate
        }
        return Ok(Some(Track {
            source: "spotify".into(),
            title,
            artist,
            cover: cache.url.clone(),
            position: position.max(0.),
            duration,
            rate,
            playing,
        }));
    }
    Ok(None)
}

pub fn watch(state: Shared) {
    if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
        return;
    }
    let mut cache = Artwork::default();
    loop {
        if let Ok(manager) = Manager::RequestAsync().and_then(|op| op.join()) {
            while let Ok(track) = read(&manager, &mut cache, &state) {
                let delay = if track.as_ref().is_some_and(|t| t.playing) {
                    400
                } else {
                    750
                };
                {
                    let mut p = state.lock().unwrap();
                    if track.is_none() {
                        p.cover.clear();
                        cache.key.clear();
                        cache.url.clear()
                    }
                    p.update(
                        Update {
                            id: "spotify".into(),
                            sequence: 0,
                            resumes: 0,
                            track,
                            bars: None,
                        },
                        Instant::now(),
                    );
                }
                thread::sleep(Duration::from_millis(delay));
            }
        }
        thread::sleep(Duration::from_secs(1));
    }
}

// Spotify renders through Chromium child processes. Target the whole Spotify tree.
fn root_pid() -> Option<u32> {
    let mut processes = Vec::new();
    unsafe {
        let mut current = 0;
        ProcessIdToSessionId(std::process::id(), &mut current).ok()?;
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut item = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut next = Process32FirstW(snapshot, &mut item);
        while next.is_ok() {
            let len = item
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(item.szExeFile.len());
            let mut session = 0;
            if String::from_utf16_lossy(&item.szExeFile[..len]).eq_ignore_ascii_case("spotify.exe")
                && ProcessIdToSessionId(item.th32ProcessID, &mut session).is_ok()
                && session == current
            {
                processes.push((item.th32ProcessID, item.th32ParentProcessID));
            }
            next = Process32NextW(snapshot, &mut item);
        }
        let _ = CloseHandle(snapshot);
    }
    let roots: Vec<_> = processes
        .iter()
        .filter(|(_, parent)| !processes.iter().any(|(pid, _)| pid == parent))
        .map(|p| p.0)
        .collect();
    if roots.len() <= 1 {
        return roots.first().copied();
    }
    let devices = DeviceEnumerator::new()
        .ok()?
        .get_device_collection(&Direction::Render)
        .ok()?;
    let mut active = Vec::new();
    for device in &devices {
        let Ok(sessions) = device
            .and_then(|d| d.get_iaudiosessionmanager())
            .and_then(|m| m.get_audiosessionenumerator())
        else {
            continue;
        };
        for i in 0..sessions.get_count().unwrap_or_default() {
            let Ok(control) = sessions.get_session(i) else {
                continue;
            };
            if matches!(control.get_state(), Ok(SessionState::Active)) {
                if let Ok(pid) = control.get_process_id() {
                    active.push(pid);
                }
            }
        }
    }
    active_root(&processes, &active)
}

fn active_root(processes: &[(u32, u32)], active: &[u32]) -> Option<u32> {
    let mut selected = None;
    for &pid in active {
        let mut cursor = pid;
        for _ in 0..processes.len() {
            let Some(&(_, parent)) = processes.iter().find(|p| p.0 == cursor) else {
                break;
            };
            if !processes.iter().any(|p| p.0 == parent) {
                if selected.is_some_and(|root| root != cursor) {
                    return None;
                }
                selected = Some(cursor);
                break;
            }
            cursor = parent;
        }
    }
    selected
}

fn capture(
    pid: u32,
    mut on_frame: impl FnMut(Vec<u8>) -> bool,
) -> std::result::Result<(), WasapiError> {
    let mut client = AudioClient::new_application_loopback_client(pid, true)?;
    let format = WaveFormat::new(32, 32, &SampleType::Float, 48000, 2, None);
    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: 0,
    };
    client.initialize_client(&format, &Direction::Capture, &mode)?;
    let event = client.set_get_eventhandle()?;
    let capture = client.get_audiocaptureclient()?;
    let mut data = Vec::new();
    let mut spectrum = Spectrum::new();
    client.start_stream()?;
    loop {
        event.wait_for_event(1500)?;
        while let Some(frames @ 1..) = capture.get_next_packet_size()? {
            data.resize(frames as usize * 8, 0);
            let (n, info) = capture.read_from_device(&mut data)?;
            for frame in data[..n as usize * 8].chunks_exact(8) {
                let mono = if info.flags.silent {
                    0.
                } else {
                    let l = f32::from_le_bytes(frame[..4].try_into().unwrap());
                    let r = f32::from_le_bytes(frame[4..].try_into().unwrap());
                    (l + r) * 0.5
                };
                if let Some(bars) = spectrum.push(mono) {
                    if !on_frame(bars) {
                        return client.stop_stream();
                    }
                }
            }
        }
    }
}

pub fn listen(state: Shared) {
    if wasapi::initialize_mta().is_err() {
        return;
    }
    loop {
        if state.lock().unwrap().spotify_active() {
            if let Some(pid) = root_pid() {
                let mut checked = Instant::now();
                let _ = capture(pid, |bars| {
                    if checked.elapsed() >= Duration::from_secs(2) {
                        if root_pid() != Some(pid) {
                            return false;
                        }
                        checked = Instant::now();
                    }
                    let mut p = state.lock().unwrap();
                    if !p.spotify_active() {
                        return false;
                    }
                    p.spectrum(bars);
                    true
                });
            }
        }
        thread::sleep(Duration::from_millis(300));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn select_only_one_active_spotify_tree() {
        let processes = [(1, 0), (2, 1), (3, 2), (4, 0), (5, 4)];
        assert_eq!(active_root(&processes, &[99, 5]), Some(4));
        assert_eq!(active_root(&processes, &[2, 3]), Some(1));
        assert_eq!(active_root(&processes, &[3, 5]), None);
    }
    #[test]
    #[ignore = "requires local Spotify"]
    fn local_spotify() {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.unwrap();
        let manager = Manager::RequestAsync().unwrap().join().unwrap();
        let state = Shared::default();
        let track = read(&manager, &mut Artwork::default(), &state)
            .unwrap()
            .unwrap();
        assert!(!state.lock().unwrap().cover.is_empty());
        println!("Spotify metadata and cover OK. Playing: {}", track.playing);
        let mut frames = 0;
        capture(root_pid().unwrap(), |_| {
            frames += 1;
            frames < 30
        })
        .unwrap();
        assert_eq!(frames, 30);
    }
}
