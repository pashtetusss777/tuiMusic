use crate::{players::Track, Shared};
use gtk::{
    gio,
    glib::{variant::ToVariant, VariantDict, VariantTy},
};
use std::{thread, time::Duration};

const SPOTIFY: &str = "org.mpris.MediaPlayer2.spotify";

fn spotify_pid(bus: &gio::DBusConnection) -> Option<u32> {
    let response = bus
        .call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "GetConnectionUnixProcessID",
            Some(&(SPOTIFY,).to_variant()),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            500,
            None::<&gio::Cancellable>,
        )
        .ok()?;
    let (pid,) = response.get::<(u32,)>()?;
    // Sandboxed clients can expose a D-Bus proxy instead of the player.
    let name = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    name.trim().eq_ignore_ascii_case("spotify").then_some(pid)
}

fn seconds(dict: &VariantDict, key: &str) -> f64 {
    let Some(value) = dict.lookup_value(key, None) else {
        return 0.;
    };
    value
        .get::<u64>()
        .or_else(|| value.get::<i64>().map(|n| n.max(0) as u64))
        .unwrap_or_default() as f64
        / 1_000_000.
}

fn read(bus: &gio::DBusConnection) -> Result<Option<Track>, ()> {
    let reply = bus
        .call_sync(
            Some(SPOTIFY),
            "/org/mpris/MediaPlayer2",
            "org.freedesktop.DBus.Properties",
            "GetAll",
            Some(&("org.mpris.MediaPlayer2.Player",).to_variant()),
            Some(VariantTy::new("(a{sv})").unwrap()),
            gio::DBusCallFlags::NO_AUTO_START,
            1000,
            None::<&gio::Cancellable>,
        )
        .map_err(|_| ())?;
    let props = VariantDict::new(Some(&reply.child_value(0)));
    let status = props
        .lookup::<String>("PlaybackStatus")
        .map_err(|_| ())?
        .ok_or(())?;
    if status == "Stopped" {
        return Ok(None);
    }
    let meta = props
        .lookup::<VariantDict>("Metadata")
        .map_err(|_| ())?
        .ok_or(())?;
    let title = meta
        .lookup::<String>("xesam:title")
        .map_err(|_| ())?
        .filter(|t| !t.is_empty())
        .ok_or(())?;
    Ok(Some(Track {
        source: "spotify".into(),
        title,
        artist: meta
            .lookup::<Vec<String>>("xesam:artist")
            .ok()
            .flatten()
            .unwrap_or_default()
            .join(", "),
        cover: meta
            .lookup("mpris:artUrl")
            .ok()
            .flatten()
            .unwrap_or_default(),
        position: seconds(&props, "Position"),
        duration: seconds(&meta, "mpris:length"),
        rate: 1.,
        playing: status == "Playing",
    }))
}

pub fn watch(state: Shared) {
    loop {
        if let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) {
            while !bus.is_closed() {
                if let Ok(track) = read(&bus) {
                    let pid = track.as_ref().and_then(|_| spotify_pid(&bus));
                    super::publish(&state, track, pid);
                }
                thread::sleep(Duration::from_millis(500));
            }
        }
        thread::sleep(Duration::from_secs(2));
    }
}

#[test]
fn mpris_signed_and_unsigned_time() {
    let props = VariantDict::new(None);
    props.insert("Position", 1_500_000i64);
    props.insert("mpris:length", 120_000_000u64);
    assert_eq!(seconds(&props, "Position"), 1.5);
    assert_eq!(seconds(&props, "mpris:length"), 120.);
}
