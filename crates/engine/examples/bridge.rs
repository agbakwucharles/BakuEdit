//! Lets a browser use the engine while the interface is developed and tested: cargo run --example bridge -- <folder> [port]
//!
//! It listens only on this computer, answers only pages of the development server, and is never part of a release.
//! Browsers cannot send the required header from another site without permission, which this server does not give.
use bakuedit_engine::api::{Engine, Reply, Request};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::Arc,
};

const ORIGINS: [&str; 2] = ["http://localhost:1450", "http://127.0.0.1:1450"];

fn main() {
    let mut a = std::env::args().skip(1);
    let dir = PathBuf::from(a.next().expect("a folder for the data"));
    let port: u16 = a.next().map_or(1451, |p| p.parse().expect("a port"));
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/audio/essentials.bakupack");
    let e =
        Engine::new(&dir.join("data"), &dir.join("cache"), if packs.is_file() { vec![packs] } else { vec![] }).expect("start the engine");
    let l = TcpListener::bind(("127.0.0.1", port)).expect("listen");
    println!("bridge ready on {port}");
    for s in l.incoming().flatten() {
        let e = e.clone();
        std::thread::spawn(move || drop(serve(&e, s)));
    }
}

fn serve(e: &Arc<Engine>, mut s: TcpStream) -> std::io::Result<()> {
    s.set_nodelay(true)?;
    let mut buf: Vec<u8> = vec![];
    loop {
        let mut b = [0; 65536];
        let head = loop {
            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break i;
            }
            let n = s.read(&mut b)?;
            if n == 0 {
                return Ok(());
            }
            buf.extend(&b[..n]);
        };
        let text = String::from_utf8_lossy(&buf[..head]).into_owned();
        let find = |k: &str| {
            text.lines().find_map(|l| l.split_once(':').filter(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.trim().to_string()))
        };
        let len: usize = find("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
        while buf.len() < head + 4 + len {
            let n = s.read(&mut b)?;
            if n == 0 {
                return Ok(());
            }
            buf.extend(&b[..n]);
        }
        let body = buf[head + 4..head + 4 + len].to_vec();
        buf.drain(..head + 4 + len);
        let origin = find("origin").filter(|o| ORIGINS.contains(&o.as_str()));
        let cors = origin.as_ref().map_or(String::new(), |o| format!("Access-Control-Allow-Origin: {o}\r\nAccess-Control-Allow-Headers: content-type, x-bakuedit\r\nAccess-Control-Max-Age: 600\r\n"));
        let mut send = |status: &str, kind: &str, b: &[u8]| {
            s.write_all(format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n{cors}\r\n", b.len()).as_bytes())?;
            s.write_all(b)
        };
        if text.starts_with("OPTIONS") {
            send("204 No Content", "text/plain", b"")?;
        } else if !text.starts_with("POST") || origin.is_none() || find("x-bakuedit").is_none() {
            send("403 Forbidden", "text/plain", b"only for the development server")?;
        } else {
            let r = serde_json::from_slice::<Request>(&body)
                .map_err(|x| serde_json::json!({ "kind": "invalid", "message": x.to_string() }))
                .and_then(|r| e.handle(r).map_err(|x| serde_json::to_value(x).expect("error")));
            match r {
                Ok(Reply::Json(v)) => send("200 OK", "application/json", v.to_string().as_bytes())?,
                Ok(Reply::Bytes(b)) => send("200 OK", "application/octet-stream", &b)?,
                Err(x) => send("400 Bad Request", "application/json", x.to_string().as_bytes())?,
            }
        }
    }
}
