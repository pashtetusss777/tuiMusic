use serde::{Deserialize, Serialize};
use std::{collections::HashMap, time::Instant};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Track {
    pub source: String,
    pub title: String,
    pub artist: String,
    pub cover: String,
    pub position: f64,
    pub duration: f64,
    pub rate: f64,
    pub playing: bool,
}

#[derive(Deserialize)]
pub struct Update {
    pub id: String,
    pub sequence: u64,
    #[serde(default)]
    pub resumes: u64,
    pub track: Option<Track>,
    pub bars: Option<Vec<u8>>,
}

impl Update {
    pub fn from_browser(&self) -> bool {
        let id = self.id.as_bytes();
        id.len() == 36
            && id.iter().enumerate().all(|(i, b)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    *b == b'-'
                } else {
                    b.is_ascii_hexdigit()
                }
            })
            && self.sequence > 0
            && self
                .bars
                .as_ref()
                .is_none_or(|b| b.len() == 56 && b.iter().all(|x| *x <= 100))
            && self.track.as_ref().is_none_or(|t| {
                let covers: &[&str] = match t.source.as_str() {
                    "youtube" | "ytmusic" => &[
                        "https://i.ytimg.com/",
                        "https://i1.ytimg.com/",
                        "https://lh3.googleusercontent.com/",
                        "https://lh3.ggpht.com/",
                    ],
                    "soundcloud" => &["https://i1.sndcdn.com/", "https://i2.sndcdn.com/"],
                    "yandex" => &[
                        "https://avatars.yandex.net/",
                        "https://avatars.mds.yandex.net/",
                        "https://avatars.yandex.ru/",
                    ],
                    _ => return false,
                };
                t.rate > 0.
                    && !t.title.is_empty()
                    && t.title.len() <= 2048
                    && t.artist.len() <= 2048
                    && t.cover.len() <= 2048
                    && t.position >= 0.
                    && t.duration >= 0.
                    && t.rate <= 16.
                    && (t.cover.is_empty()
                        || covers.iter().any(|prefix| t.cover.starts_with(prefix)))
            })
    }
}

struct Player {
    track: Option<Track>,
    seen: Instant,
    started: Option<Instant>,
    paused: Instant,
    sequence: u64,
    resumes: u64,
    bars: Vec<u8>,
    sampled: Instant,
}

#[derive(Default)]
pub struct Players {
    sessions: HashMap<String, Player>,
    selected: Option<String>,
    pub cover: Vec<u8>,
    #[cfg(unix)]
    pub spotify_pid: Option<u32>,
}

#[derive(Serialize, Default)]
pub struct Frame {
    pub track: Option<Track>,
    pub bars: Vec<u8>,
}

impl Players {
    pub fn update(&mut self, u: Update, now: Instant) {
        self.sessions
            .retain(|_, p| now.duration_since(p.seen).as_millis() <= 3800);
        let spotify = u.id == "spotify";
        if !spotify && self.sessions.len() >= 32 && !self.sessions.contains_key(&u.id) {
            return;
        }
        let p = self.sessions.entry(u.id).or_insert_with(|| Player {
            track: None,
            seen: now,
            started: None,
            paused: now,
            sequence: 0,
            resumes: 0,
            bars: vec![],
            sampled: now,
        });
        if !spotify && u.sequence <= p.sequence {
            return;
        }
        let playing = u.track.as_ref().is_some_and(|t| t.playing);
        let previous = p.track.as_ref().is_some_and(|t| t.playing);
        if playing && (!previous || u.resumes > p.resumes) {
            p.started = Some(now)
        }
        p.resumes = u.resumes;
        if !playing && previous {
            p.paused = now
        }
        if !playing || u.track.as_ref().map(|t| &t.title) != p.track.as_ref().map(|t| &t.title) {
            p.bars.clear();
        }
        if let Some(bars) = u.bars {
            p.bars = bars;
            p.sampled = now
        }
        p.seen = now;
        p.sequence = u.sequence;
        p.track = u.track;
    }

    pub fn spotify_active(&self) -> bool {
        self.sessions.get("spotify").is_some_and(|p| {
            p.seen.elapsed().as_secs() < 4 && p.track.as_ref().is_some_and(|t| t.playing)
        })
    }

    pub fn spectrum(&mut self, bars: Vec<u8>) {
        if let Some(p) = self.sessions.get_mut("spotify") {
            p.bars = bars;
            p.sampled = Instant::now();
        }
    }

    pub fn frame(&mut self, now: Instant) -> Frame {
        self.sessions
            .retain(|_, p| now.duration_since(p.seen).as_millis() <= 3800);
        let active = self
            .sessions
            .iter()
            .filter_map(|(id, p)| {
                let t = p.track.as_ref()?;
                t.playing.then_some((t.source == "youtube", p.started, id))
            })
            .max();
        if let Some((_, _, id)) = active {
            self.selected = Some(id.clone())
        }
        let Some(p) = self.selected.as_ref().and_then(|id| self.sessions.get(id)) else {
            self.selected = None;
            return Frame::default();
        };
        let Some(mut t) = p.track.clone() else {
            self.selected = None;
            return Frame::default();
        };
        if !t.playing && now.duration_since(p.paused).as_secs() >= 5 {
            self.selected = None;
            return Frame::default();
        }
        if t.playing {
            t.position += now.duration_since(p.seen).as_secs_f64() * t.rate
        }
        let bars = if t.playing && now.duration_since(p.sampled).as_millis() < 350 {
            p.bars.clone()
        } else {
            vec![]
        };
        Frame {
            track: Some(t),
            bars,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn browser_sources_and_artwork_hosts() {
        let mut u = Update {
            id: "ecb3ac79-2341-45a6-9147-cd4cda186f03".into(),
            sequence: 1,
            resumes: 0,
            bars: Some(vec![20; 56]),
            track: None,
        };
        for (site, host) in [
            ("soundcloud", "i1.sndcdn.com"),
            ("yandex", "avatars.yandex.net"),
            ("yandex", "avatars.mds.yandex.net"),
            ("ytmusic", "lh3.googleusercontent.com"),
            ("youtube", "i.ytimg.com"),
        ] {
            u.track = Some(Track {
                source: site.into(),
                title: "song".into(),
                rate: 1.,
                cover: format!("https://{host}/a"),
                ..Default::default()
            });
            assert!(u.from_browser());
            u.track.as_mut().unwrap().cover = format!("https://{host}.example.org/a");
            assert!(!u.from_browser());
        }
        u.track.as_mut().unwrap().source = "spotify".into();
        u.track.as_mut().unwrap().cover.clear();
        assert!(!u.from_browser());
    }

    #[test]
    fn browser_resume_survives_skipped_pause_and_spotify_poll_gap() {
        let mut p = Players::default();
        let now = Instant::now();
        let update = |id: &str, sequence, resumes| Update {
            id: id.into(),
            sequence,
            resumes,
            bars: None,
            track: Some(Track {
                source: id.into(),
                playing: true,
                ..Default::default()
            }),
        };
        p.update(update("yandex", 1, 0), now);
        p.update(update("spotify", 0, 0), now + Duration::from_millis(100));
        p.update(update("yandex", 2, 0), now + Duration::from_millis(200));
        assert_eq!(
            p.frame(now + Duration::from_millis(250))
                .track
                .unwrap()
                .source,
            "spotify"
        );
        p.update(update("yandex", 3, 1), now + Duration::from_millis(300));
        p.update(update("spotify", 0, 0), now + Duration::from_secs(2));
        assert_eq!(
            p.frame(now + Duration::from_secs(2)).track.unwrap().source,
            "yandex"
        );
    }
    #[test]
    fn selection_and_timeout() {
        let mut p = Players::default();
        let base = Instant::now();
        let at = |ms| base + Duration::from_millis(ms);
        let update = |name: &str, n, on| Update {
            id: name.into(),
            sequence: n,
            resumes: 0,
            bars: None,
            track: Some(Track {
                source: name.into(),
                playing: on,
                rate: 1.,
                ..Default::default()
            }),
        };
        p.update(update("spotify", 0, true), at(0));
        p.update(update("youtube", 1, true), at(50));
        p.update(update("ytmusic", 1, true), at(100));
        assert_eq!(p.frame(at(110)).track.unwrap().source, "youtube");
        p.update(
            Update {
                track: None,
                ..update("youtube", 3, false)
            },
            at(200),
        );
        p.update(update("youtube", 2, true), at(201));
        assert_eq!(p.frame(at(210)).track.unwrap().source, "ytmusic");
        p.update(update("ytmusic", 2, false), at(250));
        assert_eq!(p.frame(at(1000)).track.unwrap().position, 1.);
        p.update(update("spotify", 0, false), at(1100));
        p.update(update("spotify", 0, false), at(4500));
        assert!(p.frame(at(6099)).track.is_some());
        assert!(p.frame(at(6100)).track.is_none());
        p.update(update("ytmusic", 3, true), at(6400));
        assert!(p.frame(at(10300)).track.is_none());
    }
}
