use crate::{players::Track, Shared};
use gtk::{
    gio,
    glib::{variant::ToVariant, VariantDict, VariantTy},
};
use std::{thread, time::Duration};

fn read(bus: &gio::DBusConnection) -> Option<Track> {
    let reply = bus
        .call_sync(
            Some("org.mpris.MediaPlayer2.spotify"),
            "/org/mpris/MediaPlayer2",
            "org.freedesktop.DBus.Properties",
            "GetAll",
            Some(&("org.mpris.MediaPlayer2.Player",).to_variant()),
            Some(VariantTy::new("(a{sv})").unwrap()),
            gio::DBusCallFlags::NO_AUTO_START,
            1000,
            None::<&gio::Cancellable>,
        )
        .ok()?;
    let props = VariantDict::new(Some(&reply.child_value(0)));
    let meta = props.lookup::<VariantDict>("Metadata").ok()??;
    let title = meta.lookup::<String>("xesam:title").ok()??;
    if title.is_empty() {
        return None;
    }
    let seconds = |dict: &VariantDict, key| {
        dict.lookup::<i64>(key)
            .ok()
            .flatten()
            .unwrap_or_default()
            .max(0) as f64
            / 1_000_000.
    };
    Some(Track {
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
        playing: props.lookup::<String>("PlaybackStatus").ok()?? == "Playing",
    })
}

pub fn watch(state: Shared) {
    loop {
        if let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) {
            while !bus.is_closed() {
                super::publish(&state, read(&bus));
                thread::sleep(Duration::from_millis(500));
            }
        }
        thread::sleep(Duration::from_secs(2));
    }
}
