use crate::Shared;
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    thread,
    time::Duration,
};

// Keep one Automation interpreter alive. EOF on the parent pipe ends the helper.
const SCRIPT: &str = r#"
ObjC.import('AppKit');
const input = $.NSFileHandle.fileHandleWithStandardInput;
const output = $.NSFileHandle.fileHandleWithStandardOutput;
const id = 'com.spotify.client';
function snapshot() {
    if (!$.NSRunningApplication.runningApplicationsWithBundleIdentifier(id).count) return null;
    const app = Application(id);
    const track = app.currentTrack;
    const title = track.name();
    if (!title) return null;
    return {source:'spotify', title, artist:track.artist() || '', cover:track.artworkUrl() || '',
            position:app.playerPosition() || 0, duration:track.duration()/1000 || 0,
            rate:1, playing:app.playerState() === 'playing'};
}
while (input.availableData.length) {
    let data = null;
    try { data = snapshot(); } catch (_) {}
    output.writeData($(JSON.stringify(data) + '\n').dataUsingEncoding($.NSUTF8StringEncoding));
}
"#;

#[test]
fn automation_returns_json_without_spotify() {
    let mut child = Command::new("/usr/bin/osascript")
        .args(["-l", "JavaScript", "-e", SCRIPT])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"\n").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    serde_json::from_slice::<Option<crate::players::Track>>(&out.stdout).unwrap();
}

pub fn watch(state: Shared) {
    loop {
        let Ok(mut child) = Command::new("/usr/bin/osascript")
            .args(["-l", "JavaScript", "-e", SCRIPT])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
        else {
            eprintln!("tuiMusic: cannot run osascript");
            return;
        };
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let mut input = child.stdin.take().unwrap();
        while input.write_all(b"\n").is_ok() {
            let mut line = String::new();
            if !matches!(reader.read_line(&mut line), Ok(1..)) {
                break;
            }
            super::publish(&state, serde_json::from_str(&line).ok());
            thread::sleep(Duration::from_millis(500));
        }
        drop(input);
        let _ = child.wait();
        thread::sleep(Duration::from_secs(2));
    }
}
