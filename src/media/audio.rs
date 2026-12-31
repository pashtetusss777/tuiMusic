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
        if !state.lock().unwrap().spotify_active() {
            continue;
        }
        let Ok(target) = Discovery::new().find_app("Spotify", ProcessScope::Tree, OnRootExit::Stop)
        else {
            continue;
        };
        let config = request(vec![target]).with_output_converter(Some(converter.clone()));
        let Ok(mut stream) = CaptureManager::open(config) else {
            continue;
        };
        let mut fft = Spectrum::new();
        let mut samples = [0; super::HOP * 4];
        while state.lock().unwrap().spotify_active() {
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
