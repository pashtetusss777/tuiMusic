use super::Spectrum;
use crate::Shared;
use capture_system_or_process_audio::{
    request, ByteOrder, CaptureManager, Channel, Discovery, DitherMode, Format, Layout, OnRootExit,
    OutputConverterConfig, PartialReason, ProcessScope, SampleType, Stop,
};
use std::{thread, time::Duration};

pub fn listen(state: Shared) {
    let format = Format::new(
        SampleType::F32,
        ByteOrder::Little,
        48_000,
        1,
        Layout::Known([Channel::Mono].into()),
    )
    .unwrap();
    let converter = OutputConverterConfig::new(format, DitherMode::None);
    loop {
        thread::sleep(Duration::from_millis(750));
        let pid = {
            let players = state.lock().unwrap();
            if !players.spotify_active() {
                continue;
            }
            players.spotify_pid
        };
        let discovery = Discovery::new();
        let target = match pid {
            Some(pid) => discovery
                .process(pid, ProcessScope::Tree, OnRootExit::Stop)
                .ok(),
            None => discovery.applications(true, false).ok().and_then(|apps| {
                let mut matches = apps.into_iter().filter(|app| {
                    app.name()
                        .is_some_and(|s| s.eq_ignore_ascii_case("spotify"))
                        || app
                            .executable_path()
                            .is_some_and(|s| s.rsplit('/').next() == Some("spotify"))
                });
                let app = matches.next()?;
                if matches.next().is_some() {
                    return None;
                }
                app.with_scope(ProcessScope::Tree)
                    .with_on_root_exit(OnRootExit::Stop)
                    .ok()
            }),
        };
        let Some(target) = target else { continue };
        let config = request(vec![target]).with_output_converter(Some(converter.clone()));
        let Ok(mut stream) = CaptureManager::open(config) else {
            continue;
        };
        let mut fft = Spectrum::new();
        let mut samples = [0; super::HOP * 4];
        loop {
            {
                let players = state.lock().unwrap();
                if !players.spotify_active() || players.spotify_pid != pid {
                    break;
                }
            }
            let Ok(read) = stream.read_into(&mut samples, super::HOP, Duration::from_millis(250))
            else {
                break;
            };
            for bytes in samples[..read.frames * 4].chunks_exact(4) {
                if let Some(bars) = fft.push(f32::from_le_bytes(bytes.try_into().unwrap())) {
                    state.lock().unwrap().spectrum(bars);
                }
            }
            if matches!(
                read.reason,
                PartialReason::Eof | PartialReason::Failure(_) | PartialReason::Cancelled
            ) {
                break;
            }
        }
        stream.stop(Stop::Abort);
        stream.wait_cleanup(Duration::from_secs(2));
    }
}
