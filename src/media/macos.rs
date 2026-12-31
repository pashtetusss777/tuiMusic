use crate::{players::Track, Shared};
use std::{
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[derive(serde::Deserialize)]
struct Snapshot {
    pid: u32,
    track: Option<Track>,
}

// One request per helper: no persistent stdin pipe, and a stalled Apple event
// cannot block future updates. Missing replies leave the last session to expire.
fn snapshot() -> Option<Snapshot> {
    let mut child = Command::new("/usr/bin/osascript")
        .args(["-l", "JavaScript", "-e", include_str!("spotify.js")])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => {
                let output = child.wait_with_output().ok()?;
                return serde_json::from_slice(&output.stdout).ok();
            }
            Ok(Some(_)) => return None,
            Ok(None) if start.elapsed() < Duration::from_secs(8) => {
                thread::sleep(Duration::from_millis(25))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

pub fn watch(state: Shared) {
    loop {
        let mut delay = 1500;
        if let Some(data) = snapshot() {
            if data.track.is_some() {
                delay = 650;
            }
            super::publish(&state, data.track, (data.pid != 0).then_some(data.pid));
        }
        thread::sleep(Duration::from_millis(delay));
    }
}

#[test]
fn automation_returns_json() {
    let result = snapshot().expect("Spotify automation did not return JSON");
    if result.pid == 0 {
        assert!(result.track.is_none())
    }
}
