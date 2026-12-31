#![cfg_attr(windows, windows_subsystem = "windows")]

mod desktop;
mod media;
mod players;
mod server;

use players::Players;
use std::sync::{Arc, Mutex};
use std::thread;

type Shared = Arc<Mutex<Players>>;
const HOST: &str = "127.0.0.1:17834";
const URL: &str = "http://127.0.0.1:17834/";

fn main() {
    let Ok(http) = tiny_http::Server::http(HOST) else {
        desktop::already_running();
        return;
    };
    let players = Shared::default();
    let sessions = players.clone();
    let audio = players.clone();
    thread::spawn(move || media::watch(sessions));
    thread::spawn(move || media::listen(audio));
    thread::spawn(move || server::serve(http, players));
    desktop::run();
}
