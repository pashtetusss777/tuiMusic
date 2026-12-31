use crate::{players::Update, Shared, HOST};
use std::{
    io::{self, Read, Write},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};
use tiny_http::{Header, Method, Request, Response, Server};

static STREAMS: AtomicUsize = AtomicUsize::new(0);

fn header<'a>(req: &'a Request, name: &'static str) -> Option<&'a str> {
    req.headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str())
}

fn events(req: Request, state: Shared) -> io::Result<()> {
    let mut out = req.into_writer();
    out.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nCross-Origin-Resource-Policy: same-origin\r\nConnection: close\r\n\r\nretry: 1500\n\n")?;
    let mut idle = 0;
    loop {
        let frame = state.lock().unwrap().frame(Instant::now());
        let playing = frame.track.as_ref().is_some_and(|t| t.playing);
        if frame.track.is_some() || idle == 0 {
            writeln!(out, "data: {}\n", serde_json::to_string(&frame)?)?;
            out.flush()?;
        }
        idle = if frame.track.is_some() {
            0
        } else {
            (idle + 1) % 10
        };
        thread::sleep(Duration::from_millis(if playing { 16 } else { 140 }));
    }
}

fn reply(req: Request, status: u16, mime: &str, data: Vec<u8>) {
    let response = Response::from_data(data)
        .with_status_code(status)
        .with_header(Header::from_bytes("Content-Type", mime).unwrap())
        .with_header(Header::from_bytes("Cache-Control", "no-store").unwrap())
        .with_header(Header::from_bytes("Referrer-Policy", "no-referrer").unwrap())
        .with_header(Header::from_bytes("Cross-Origin-Resource-Policy", "same-origin").unwrap())
        .with_header(Header::from_bytes("X-Frame-Options", "DENY").unwrap());
    let _ = req.respond(response);
}

pub fn serve(server: Server, state: Shared) {
    for mut req in server.incoming_requests() {
        if header(&req, "Host") != Some(HOST)
            || (req.method() == &Method::Get
                && header(&req, "Sec-Fetch-Site") == Some("cross-site"))
        {
            reply(req, 403, "text/plain", vec![]);
            continue;
        }
        match (req.method(), req.url().split('?').next().unwrap_or("")) {
            (&Method::Get, "/") => reply(
                req,
                200,
                "text/html; charset=utf-8",
                include_bytes!("widget.html").to_vec(),
            ),
            (&Method::Get, "/font.woff2") => reply(
                req,
                200,
                "font/woff2",
                include_bytes!("../assets/JetBrainsMono-Bold.woff2").to_vec(),
            ),
            (&Method::Get, "/cover") => {
                let data = state.lock().unwrap().cover.clone();
                let mime = if data.starts_with(b"\x89PNG") {
                    "image/png"
                } else {
                    "image/jpeg"
                };
                reply(req, if data.is_empty() { 404 } else { 200 }, mime, data);
            }
            (&Method::Get, "/events") if STREAMS.load(Ordering::Relaxed) < 12 => {
                let state = state.clone();
                STREAMS.fetch_add(1, Ordering::Relaxed);
                thread::spawn(move || {
                    let _ = events(req, state);
                    STREAMS.fetch_sub(1, Ordering::Relaxed);
                });
            }
            (&Method::Post, "/zen") => {
                let mut buf = Vec::new();
                if header(&req, "X-Music-Widget") == Some("zen")
                    && req.body_length().is_some_and(|len| len <= 16384)
                    && req.as_reader().take(16385).read_to_end(&mut buf).is_ok()
                {
                    if let Ok(update) = serde_json::from_slice::<Update>(&buf) {
                        if update.from_browser() {
                            state.lock().unwrap().update(update, Instant::now());
                            reply(req, 204, "text/plain", vec![]);
                            continue;
                        }
                    }
                }
                reply(req, 400, "text/plain", vec![]);
            }
            _ => reply(req, 404, "text/plain", vec![]),
        }
    }
}
