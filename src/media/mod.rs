#[cfg(unix)]
use crate::Shared;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{listen, watch};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::watch;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::watch;

#[cfg(unix)]
mod audio;
#[cfg(unix)]
pub use audio::listen;

/// Publish one metadata snapshot for the local player session.
#[cfg(unix)]
fn publish(state: &Shared, mut track: Option<crate::players::Track>, pid: Option<u32>) {
    if let Some(t) = &mut track {
        // Spotify's Linux client sometimes sends the old open.spotify.com image URL.
        if let Some(id) = t.cover.strip_prefix("https://open.spotify.com/image/") {
            t.cover = format!("https://i.scdn.co/image/{id}");
        }
        if !t.cover.starts_with("https://i.scdn.co/image/")
            && !t
                .cover
                .starts_with("https://image-cdn-ak.spotifycdn.com/image/")
        {
            t.cover.clear();
        }
    }
    let mut players = state.lock().unwrap();
    players.spotify_pid = pid;
    players.update(
        crate::players::Update {
            id: "spotify".into(),
            sequence: 0,
            resumes: 0,
            track,
            bars: None,
        },
        std::time::Instant::now(),
    );
}

const SIZE: usize = 2048;
const HOP: usize = 800; // 60 overlapping analyses per second at 48 kHz

/// Turns a 48 kHz mono stream into 56 logarithmic bands at 60 Hz.
pub(crate) struct Spectrum {
    audio: [f32; SIZE],
    window: [f32; SIZE],
    used: usize,
}

impl Spectrum {
    pub(crate) fn new() -> Self {
        Self {
            audio: [0.; SIZE],
            used: 0,
            window: std::array::from_fn(|i| {
                0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / SIZE as f32).cos()
            }),
        }
    }

    pub(crate) fn push(&mut self, sample: f32) -> Option<Vec<u8>> {
        self.audio[self.used] = sample;
        self.used += 1;
        if self.used < SIZE {
            return None;
        }
        let mut windowed = std::array::from_fn(|i| self.audio[i] * self.window[i]);
        self.audio.copy_within(HOP.., 0);
        self.used -= HOP;
        let bins = microfft::real::rfft_2048(&mut windowed);
        let mut bars = Vec::with_capacity(56);
        let mut low = 2;
        for j in 0..56 {
            let high = (low + 1).max((2. * 370f32.powf((j + 1) as f32 / 56.)).round() as usize);
            let peak = bins[low..high]
                .iter()
                .map(|b| b.norm_sqr())
                .fold(0., f32::max);
            let db = 10. * (peak / (SIZE * SIZE) as f32 + 1e-12).log10();
            bars.push(((db + 78. + 0.24 * j as f32) * 1.6).clamp(0., 100.) as u8);
            low = high;
        }
        Some(bars)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fft() {
        let mut fft = Spectrum::new();
        let mut frames = 0;
        for i in 0..(SIZE + HOP * 59) {
            let wave = (std::f32::consts::TAU * 440. * i as f32 / 48000.).sin() * 0.1;
            if let Some(bars) = fft.push(wave) {
                frames += 1;
                let (bin, peak) = bars.iter().enumerate().max_by_key(|(_, v)| *v).unwrap();
                assert!((16..=18).contains(&bin) && *peak > 40);
            }
        }
        assert_eq!(frames, 60);
        for _ in 0..(SIZE + HOP) {
            if let Some(bars) = fft.push(0.) {
                if bars.iter().all(|b| *b == 0) {
                    return;
                }
            }
        }
        panic!("no silence");
    }
}
