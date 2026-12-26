//! Whole workflows through the same requests that the interface sends
mod common;
use bakuedit_engine::{
    api::{Engine, Reply, Request},
    library::{Asset, Catalog, License, Pack, build_pack, sha256_file},
};
use common::*;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

struct App {
    e: Arc<Engine>,
    dir: PathBuf,
}
fn app(name: &str) -> App {
    let dir = DIR.path().join(name);
    App { e: Engine::new(&dir.join("data"), &dir.join("cache"), vec![]).unwrap(), dir }
}
impl App {
    fn reply(&self, v: Value) -> Result<Reply, String> {
        let r: Request = serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{v}: {e}"));
        self.e.handle(r).map_err(|e| e.to_string())
    }
    fn ask(&self, v: Value) -> Result<Value, String> {
        match self.reply(v)? {
            Reply::Json(v) => Ok(v),
            Reply::Bytes(b) => Ok(json!(b.len())),
        }
    }
    /// Starts a job and waits for its result.
    fn job(&self, v: Value) -> Result<Value, String> {
        let id = self.ask(v)?.as_u64().unwrap();
        let j = self.e.jobs.wait(id).unwrap();
        if j.state == State::Done { Ok(j.result) } else { Err(j.error.unwrap_or_default()) }
    }
    fn path(&self, n: &str) -> String {
        self.dir.join(n).to_string_lossy().into_owned()
    }
    fn import(&self, p: &str) -> Value {
        let r = self.ask(json!({ "cmd": "import", "paths": [p] })).unwrap();
        let mut m = r[0]["media"].clone();
        assert!(m.is_object(), "{r}");
        m["id"] = json!("m1");
        m
    }
}

fn one(m: &Media) -> Project {
    let mut p =
        project(m.width.max(16), m.height.max(16), rate(30, 1), &[m], vec![track("v", TrackKind::Video, vec![clip("a", m, 0, SEC)])]);
    p.id = uuid();
    p
}
fn uuid() -> String {
    static N: AtomicUsize = AtomicUsize::new(0);
    format!("p{}", N.fetch_add(1, Ordering::Relaxed))
}

#[test]
fn projects_save_reopen_recover_and_travel() {
    let a = app("projects");
    std::fs::create_dir_all(a.dir.join("work/media")).unwrap();
    let m = numbered("proj.mp4", 160, 90, "30", 40, &H264);
    let file = a.path("work/media/clip.mp4");
    std::fs::copy(&m.path, &file).unwrap();
    let m = Media { path: file.clone(), ..m };
    let p = one(&m);
    let path = a.path("work/My film.bakuedit");
    let saved = a.ask(json!({ "cmd": "projectSave", "project": p, "path": path })).unwrap();
    assert_eq!(saved["media"][0]["relPath"], "media/clip.mp4");
    let o = a.ask(json!({ "cmd": "projectOpen", "path": path })).unwrap();
    assert_eq!(o["project"], saved);
    assert_eq!(o["missing"], json!([]));
    assert_eq!(a.ask(json!({ "cmd": "projectRecent" })).unwrap()[0]["name"], "Test");

    // A second save keeps the first version.
    let mut p2: Project = serde_json::from_value(saved).unwrap();
    p2.name = "Renamed".into();
    a.ask(json!({ "cmd": "projectSave", "project": p2, "path": path })).unwrap();
    assert_eq!(a.ask(json!({ "cmd": "projectBackups", "id": p2.id })).unwrap().as_array().unwrap().len(), 1);

    // The folder moves as a whole.
    std::fs::rename(a.dir.join("work"), a.dir.join("moved")).unwrap();
    let o = a.ask(json!({ "cmd": "projectOpen", "path": a.path("moved/My film.bakuedit") })).unwrap();
    assert_eq!(o["missing"], json!([]));
    assert_eq!(o["project"]["media"][0]["path"], a.path("moved/media/clip.mp4"));

    // Only the file moves: it is reported and found again by its content.
    std::fs::create_dir_all(a.dir.join("elsewhere/deep")).unwrap();
    std::fs::rename(a.dir.join("moved/media/clip.mp4"), a.dir.join("elsewhere/deep/renamed.mp4")).unwrap();
    let o = a.ask(json!({ "cmd": "projectOpen", "path": a.path("moved/My film.bakuedit") })).unwrap();
    assert_eq!(o["missing"].as_array().unwrap().len(), 1);
    let r = a.job(json!({ "cmd": "projectRelink", "media": o["project"]["media"], "folder": a.path("elsewhere") })).unwrap();
    assert_eq!(r[0][1], a.path("elsewhere/deep/renamed.mp4"));

    // Unsaved work
    p2.name = "Unsaved".into();
    a.ask(json!({ "cmd": "projectAutosave", "project": p2, "path": path })).unwrap();
    let again = Engine::new(&a.dir.join("data"), &a.dir.join("cache"), vec![]).unwrap();
    let r = App { e: again, dir: a.dir.clone() };
    // A write that was cut off leaves a file with another name. It must not be offered.
    std::fs::write(a.dir.join("data/autosave/.bakuedit-cut"), json!({ "path": null, "at": i64::MAX, "project": p2 }).to_string()).unwrap();
    assert_eq!(r.ask(json!({ "cmd": "projectRecoverable" })).unwrap().as_array().unwrap().len(), 1);
    assert_eq!(r.ask(json!({ "cmd": "projectRecoverable" })).unwrap()[0]["name"], "Unsaved");
    assert_eq!(r.ask(json!({ "cmd": "projectRecover", "id": p2.id })).unwrap()["project"]["name"], "Unsaved");
    r.ask(json!({ "cmd": "projectDiscard", "id": p2.id })).unwrap();
    assert_eq!(r.ask(json!({ "cmd": "projectRecoverable" })).unwrap(), json!([]));

    // An archive carries its media to another place.
    p2.media[0].path = a.path("elsewhere/deep/renamed.mp4");
    let x = a.job(json!({ "cmd": "projectArchive", "project": p2, "path": a.path("film.zip") })).unwrap();
    assert_eq!(x["files"], 1);
    std::fs::remove_dir_all(a.dir.join("elsewhere")).unwrap();
    let to = a.job(json!({ "cmd": "projectUnarchive", "path": a.path("film.zip"), "folder": a.path("unpacked") })).unwrap();
    let o = a.ask(json!({ "cmd": "projectOpen", "path": to })).unwrap();
    assert_eq!(o["missing"], json!([]), "{o}");
    assert_eq!(o["project"]["name"], "Unsaved");

    // Damaged and foreign files say so.
    std::fs::write(a.path("bad.bakuedit"), "{ \"format\": \"bakuedit\", \"version\": 1, ").unwrap();
    assert!(a.ask(json!({ "cmd": "projectOpen", "path": a.path("bad.bakuedit") })).is_err());
    std::fs::write(a.path("new.bakuedit"), json!({ "format": "bakuedit", "version": 99 }).to_string()).unwrap();
    assert!(a.ask(json!({ "cmd": "projectOpen", "path": a.path("new.bakuedit") })).unwrap_err().contains("newer"));
}

#[test]
fn import_thumbnails_waveforms_and_proxies() {
    let a = app("import");
    let v = numbered("imp.mp4", 1280, 720, "30", 60, &H264);
    let m = a.import(&v.path);
    assert_eq!((m["width"].as_u64(), m["videoCodec"].as_str()), (Some(1280), Some("h264")));
    for c in ["thumb", "strip"] {
        let Reply::Bytes(b) = a.reply(json!({ "cmd": c, "media": m })).unwrap() else { panic!() };
        assert!(b.starts_with(&[0xff, 0xd8]) || b.starts_with(b"\x89PNG"), "{c}");
    }
    let s = tone("imp.wav", 300.0, 2.0, 0.5);
    assert!(a.ask(json!({ "cmd": "wave", "media": a.import(&s.path) })).unwrap().as_u64().unwrap() > 100);
    let p = a.job(json!({ "cmd": "proxy", "media": m, "height": 360 })).unwrap();
    let q = media(Path::new(p.as_str().unwrap()));
    assert_eq!(q.height, 360);
    // The proxy shows the same frames.
    let mut withp = v.clone();
    withp.proxy = Some(q.path);
    let pr = project(320, 180, rate(30, 1), &[&withp], vec![track("v", TrackKind::Video, vec![clip("a", &withp, 0, SEC)])]);
    let b =
        renderer().pixels(&pr, "main", rate(30, 1).frame_to_ticks(23), 320, 180, &Options { proxies: true, ..Default::default() }).unwrap();
    assert_eq!(number(&b, 320, 180), 23);
    // Files that are not what they claim
    std::fs::write(a.path("fake.mp4"), "not a video").unwrap();
    std::fs::write(a.path("note.exe"), "x").unwrap();
    let r = a.ask(json!({ "cmd": "import", "paths": [a.path("fake.mp4"), a.path("note.exe"), a.path("gone.mp4")] })).unwrap();
    assert!(r.as_array().unwrap().iter().all(|x| x["error"].is_string()), "{r}");
    // A playlist inside of a media file must not reach the network.
    std::fs::write(a.path("evil.mp4"), "#EXTM3U\n#EXTINF:1,\nhttp://127.0.0.1:9/x.ts\n").unwrap();
    assert!(a.ask(json!({ "cmd": "import", "paths": [a.path("evil.mp4")] })).unwrap()[0]["error"].is_string());
}

fn asset(id: &str, m: &Media, redistribution: bool) -> Asset {
    let p = Path::new(&m.path);
    Asset {
        id: id.into(),
        name: format!("Song {id}"),
        kind: "music".into(),
        category: "Ambient".into(),
        duration: 2.0,
        format: "wav".into(),
        size: p.metadata().unwrap().len(),
        sha256: sha256_file(p, &Cancel::default()).unwrap(),
        file: format!("audio/{id}.wav"),
        author: "Test".into(),
        source: "Generated by this test".into(),
        license: License {
            id: "CC0-1.0".into(),
            commercial: true,
            redistribution,
            attribution: "Song by Test".into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Serves a folder with ranges. The first answer for each large file breaks off half way.
fn serve(dir: PathBuf) -> (String, Arc<AtomicUsize>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let resumed = Arc::new(AtomicUsize::new(0));
    let r2 = resumed.clone();
    std::thread::spawn(move || {
        let mut broken = std::collections::HashSet::new();
        for s in l.incoming() {
            let mut s = s.unwrap();
            let mut b = vec![0; 8192];
            let mut n = 0;
            while !b[..n].windows(4).any(|w| w == b"\r\n\r\n") {
                match s.read(&mut b[n..]) {
                    Ok(0) | Err(_) => break,
                    Ok(k) => n += k,
                }
            }
            let head = String::from_utf8_lossy(&b[..n]).into_owned();
            let name = head.split(' ').nth(1).unwrap_or("/").trim_start_matches('/').to_string();
            let Ok(data) = std::fs::read(dir.join(&name)) else {
                drop(s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"));
                continue;
            };
            let from: usize =
                head.to_lowercase().split("range: bytes=").nth(1).and_then(|x| x.split('-').next()?.parse().ok()).unwrap_or(0);
            let status = if from > 0 {
                r2.fetch_add(1, Ordering::Relaxed);
                format!("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{}/{}", data.len() - 1, data.len())
            } else {
                "HTTP/1.1 200 OK".into()
            };
            drop(
                s.write_all(
                    format!(
                        "{status}\r\nETag: \"1\"\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        data.len() - from
                    )
                    .as_bytes(),
                ),
            );
            let end = if data.len() > 100_000 && broken.insert(name) { data.len() / 2 } else { data.len() };
            drop(s.write_all(&data[from..end.max(from)]));
        }
    });
    (url, resumed)
}

#[test]
fn library_downloads_resume_verify_and_remove() {
    let a = app("library");
    let site = a.dir.join("site");
    std::fs::create_dir_all(site.join("audio")).unwrap();
    let (x, y) = (tone("one.wav", 300.0, 2.0, 0.3), tone("two.wav", 400.0, 2.0, 0.3));
    let assets = vec![asset("one", &x, true), asset("two", &y, true)];
    for (s, m) in assets.iter().zip([&x, &y]) {
        std::fs::copy(&m.path, site.join(&s.file)).unwrap();
    }
    let files = [PathBuf::from(&x.path), PathBuf::from(&y.path)];
    let pack = Pack {
        id: "test-pack".into(),
        name: "Test pack".into(),
        version: "1.0.0".into(),
        author: "Test".into(),
        assets: assets.clone(),
        ..Default::default()
    };
    build_pack(pack.clone(), &files, &site.join("test.bakupack"), &Cancel::default()).unwrap();
    let mut listed = pack.clone();
    listed.file = "test.bakupack".into();
    listed.size = site.join("test.bakupack").metadata().unwrap().len();
    listed.sha256 = sha256_file(&site.join("test.bakupack"), &Cancel::default()).unwrap();
    listed.asset_ids = vec!["one".into(), "two".into()];
    listed.assets = vec![];
    let mut damaged = asset("damaged", &x, true);
    damaged.sha256 = "0".repeat(64);
    damaged.file = assets[0].file.clone();
    let cat = Catalog {
        format: "bakuedit-catalog".into(),
        format_version: 1,
        name: "Test".into(),
        packs: vec![listed],
        assets: vec![assets[0].clone(), assets[1].clone(), damaged],
        ..Default::default()
    };
    std::fs::write(site.join("catalog.json"), serde_json::to_string(&cat).unwrap()).unwrap();

    let (url, resumed) = serve(site);
    assert_eq!(a.job(json!({ "cmd": "libraryFetch", "url": format!("{url}/catalog.json") })).unwrap(), 3);
    let l = a.ask(json!({ "cmd": "libraryList" })).unwrap();
    println!("{}", serde_json::to_string(&l).unwrap().chars().take(700).collect::<String>());
    assert_eq!(l["assets"].as_array().unwrap().len(), 3);
    assert!(a.ask(json!({ "cmd": "libraryMedia", "id": "one" })).is_err(), "not installed yet");

    // The server breaks the transfer once. It continues where it stopped.
    let mut r = a.job(json!({ "cmd": "packDownload", "id": "test-pack" }));
    if r.is_err() {
        r = a.job(json!({ "cmd": "packDownload", "id": "test-pack" }));
    }
    assert_eq!(r.unwrap(), 2);
    assert_eq!(resumed.load(Ordering::Relaxed), 1);
    let m = a.ask(json!({ "cmd": "libraryMedia", "id": "one" })).unwrap();
    assert_eq!(m["asset"]["license"], "CC0-1.0");

    let e = a.job(json!({ "cmd": "libraryDownload", "id": "damaged" })).unwrap_err();
    assert!(e.to_lowercase().contains("checksum") || e.contains("damaged"), "{e}");

    // Removing a pack that a project uses needs a second word.
    let mut md: Media = serde_json::from_value(m).unwrap();
    md.id = "song".into();
    let p =
        Project { id: uuid(), ..project(64, 64, rate(30, 1), &[&md], vec![track("a", TrackKind::Audio, vec![clip("c", &md, 0, SEC)])]) };
    a.ask(json!({ "cmd": "projectSave", "project": p, "path": a.path("uses.bakuedit") })).unwrap();
    assert!(a.ask(json!({ "cmd": "projectCredits", "project": p })).unwrap().as_str().unwrap().contains("Song by Test"));
    let u = a.ask(json!({ "cmd": "libraryRemove", "pack": "test-pack", "force": false })).unwrap();
    assert!(u.to_string().contains("uses.bakuedit") || u.to_string().contains("Test"), "{u}");
    assert!(a.ask(json!({ "cmd": "libraryMedia", "id": "one" })).is_ok());
    a.ask(json!({ "cmd": "libraryRemove", "pack": "test-pack", "force": true })).unwrap();
    assert!(a.ask(json!({ "cmd": "libraryMedia", "id": "one" })).is_err());

    // From a file, without a network
    build_pack(pack, &files, &a.dir.join("local.bakupack"), &Cancel::default()).unwrap();
    assert_eq!(a.job(json!({ "cmd": "packInstall", "path": a.path("local.bakupack") })).unwrap()["assets"], 2);
    let mut b = std::fs::read(a.dir.join("local.bakupack")).unwrap();
    let k = b.len() / 2;
    b[k] ^= 0xff;
    std::fs::write(a.dir.join("broken.bakupack"), b).unwrap();
    assert!(a.job(json!({ "cmd": "packInstall", "path": a.path("broken.bakupack") })).is_err());
    assert!(
        a.job(json!({ "cmd": "libraryFetch", "url": "http://example.com/catalog.json" })).is_err(),
        "unencrypted addresses are refused"
    );
}

#[test]
fn common_formats_can_be_imported_and_drawn() {
    let a = app("formats");
    std::fs::create_dir_all(a.dir.join("in")).unwrap();
    let have = ffmpeg::capabilities().unwrap();
    let src = ["-f", "lavfi", "-i", "color=c=0x3060c0:s=64x64:r=25:d=1"];
    let snd = ["-f", "lavfi", "-i", "sine=f=440:d=1:r=48000"];
    let mut seen = 0;
    for (name, encoder) in [
        ("v.mp4", "libx264"),
        ("v.m4v", "libx264"),
        ("v.mov", "libx264"),
        ("v.mkv", "libx264"),
        ("v.avi", "mpeg4"),
        ("v.mpg", "mpeg2video"),
        ("v.webm", "libvpx-vp9"),
        ("v.gif", "gif"),
        ("p.png", "png"),
        ("p.jpg", "mjpeg"),
        ("p.webp", "libwebp"),
        ("p.bmp", "bmp"),
        ("p.tiff", "tiff"),
        ("a.mp3", "libmp3lame"),
        ("a.wav", "pcm_s16le"),
        ("a.aac", "aac"),
        ("a.flac", "flac"),
        ("a.ogg", "libopus"),
        ("a.m4a", "aac"),
    ] {
        if !have.encoders.contains(encoder) {
            println!("{name} skipped, this FFmpeg has no {encoder}");
            continue;
        }
        let p = a.path(&format!("in/{name}"));
        let mut args = if name.starts_with('a') { snd.to_vec() } else { src.to_vec() };
        args.extend(["-c", encoder]);
        if name.starts_with('p') {
            args.extend(["-frames:v", "1", "-update", "1"]);
        } else if name.starts_with('v') && name != "v.gif" {
            args.extend(["-pix_fmt", "yuv420p"]);
        }
        ff(&[args, vec![p.as_str()]].concat());
        let m: Media = serde_json::from_value(a.import(&p)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!((m.has_video, m.has_audio), (!name.starts_with('a'), name.starts_with('a')), "{name}");
        if m.has_video {
            let q = project(64, 64, rate(25, 1), &[&m], vec![track("v", TrackKind::Video, vec![clip("c", &m, 0, SEC / 2)])]);
            let b = renderer().pixels(&q, "main", SEC / 5, 64, 64, &Options { strict: true, ..Default::default() }).unwrap();
            // A GIF without a palette of its own has only 256 fixed colors.
            let off = if name == "v.gif" { 24 } else { 10 };
            assert!(near(px(&b, 64, 32, 32), [0x30, 0x60, 0xc0, 255], off), "{name}: {:?}", px(&b, 64, 32, 32));
        } else {
            assert!((m.duration - SEC).abs() < SEC / 8, "{name}: {}", m.duration);
        }
        seen += 1;
    }
    assert!(seen >= 14, "only {seen}");
}

#[test]
fn presets_and_color_tables_travel_in_packs() {
    let a = app("presets");
    let body = json!({ "effects": [{ "id": "e", "kind": "gaussianBlur", "enabled": true, "params": { "amount": 5 } }], "grade": { "values": { "contrast": 0.2 }, "lutAmount": 1, "filterAmount": 1 } });
    a.ask(json!({ "cmd": "presetSave", "id": "p1", "kind": "look", "name": "Soft", "body": body })).unwrap();
    let cube = a.path("same.cube");
    std::fs::write(&cube, "LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n").unwrap();
    let asset = |id: &str, kind: &str, file: &str| json!({ "id": id, "name": id, "kind": kind, "file": file, "author": "Me", "source": "Made by me", "license": { "id": "CC0-1.0", "url": "", "commercial": true, "redistribution": true, "attribution": "" } });
    let pack = json!({ "id": "looks", "name": "Looks", "version": "1.0.0", "author": "Me", "assets": [asset("soft", "preset", "preset/soft.json"), asset("same", "lut", "lut/same.cube")] });
    let to = a.path("looks.bakupack");
    assert_eq!(a.job(json!({ "cmd": "packBuild", "pack": pack, "files": ["p1", cube], "path": to })).unwrap(), 2);

    let b = app("presets2");
    b.job(json!({ "cmd": "packInstall", "path": to })).unwrap();
    let l = b.ask(json!({ "cmd": "presets" })).unwrap();
    assert_eq!((l[0]["name"].as_str(), l[0]["pack"].as_str(), &l[0]["body"]), (Some("soft"), Some("looks"), &body));

    // What a stranger may not send
    use bakuedit_engine::library::Shared;
    let make = |body: Value| Shared::parse(&json!({ "format": "bakuedit-preset", "kind": "look", "name": "X", "body": body }).to_string());
    assert!(make(body.clone()).is_ok());
    assert!(make(json!({ "grade": { "lut": "/etc/passwd" } })).is_err());
    assert!(make(json!({ "script": "x" })).is_err());
    assert!(make(json!({ "effects": [{ "id": "e", "kind": "unknown" }] })).is_err());
    std::fs::write(&cube, "no table").unwrap();
    assert!(a.job(json!({ "cmd": "packBuild", "pack": pack, "files": ["p1", cube], "path": to })).is_err());
}

#[test]
fn templates_travel_and_hostile_ones_are_refused() {
    let a = app("templates");
    let pic = picture("tpl.png", 64, 64, "testsrc2");
    let slot = Media {
        id: "slot".into(),
        name: "Your video".into(),
        placeholder: Some("Your video".into()),
        width: 64,
        height: 64,
        duration: SEC,
        has_video: true,
        ..Default::default()
    };
    let mut c = title("t", Text::default(), 0, SEC);
    c.field = Some("Title".into());
    let p = project(
        64,
        64,
        rate(30, 1),
        &[&pic, &slot],
        vec![
            track("v", TrackKind::Video, vec![clip("s", &slot, 0, SEC)]),
            track("o", TrackKind::Overlay, vec![clip("p", &pic, 0, SEC)]),
            track("t", TrackKind::Text, vec![c]),
        ],
    );
    let t = json!({ "format": "bakuedit-template", "formatVersion": 1, "id": "mine", "name": "Mine", "author": "Me", "version": "1.0.0", "license": "CC0-1.0", "category": "Test", "project": p });
    a.ask(json!({ "cmd": "templateExport", "template": t, "path": a.path("mine.bakutemplate") })).unwrap();
    let b = app("templates2");
    assert_eq!(b.ask(json!({ "cmd": "templateInstall", "path": a.path("mine.bakutemplate") })).unwrap(), "mine");
    let got = b.ask(json!({ "cmd": "templateGet", "id": "mine" })).unwrap();
    assert!(Path::new(got["project"]["media"][0]["path"].as_str().unwrap()).starts_with(&b.dir));
    assert_eq!(got["project"]["media"][1]["path"], "");
    let list = b.ask(json!({ "cmd": "templates" })).unwrap();
    let x = list.as_array().unwrap().iter().find(|x| x["id"] == "mine").unwrap();
    assert_eq!((x["slots"].as_u64(), x["fields"].as_u64()), (Some(1), Some(1)));
    assert!(b.ask(json!({ "cmd": "templateCover", "id": "mine" })).unwrap().as_u64().unwrap() > 100);
    b.ask(json!({ "cmd": "templateRemove", "id": "mine" })).unwrap();
    assert!(b.ask(json!({ "cmd": "templateGet", "id": "mine" })).is_err());

    // Packages from strangers
    let hostile = |name: &str, entries: &[(&str, &str)]| {
        let p = a.dir.join(name);
        let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
        for (n, s) in entries {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(s.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        p.to_string_lossy().into_owned()
    };
    let good = t.to_string();
    let mut outside = t.clone();
    outside["project"]["media"][0]["path"] = json!("/etc/passwd");
    let mut up = t.clone();
    up["project"]["media"][0]["path"] = json!("media/../../../x.png");
    let mut id = t.clone();
    id["id"] = json!("../../evil");
    for f in [
        hostile("h1", &[("template.json", &good), ("../../escape.json", "x")]),
        hostile("h2", &[("template.json", &good), ("run.sh", "rm -rf /")]),
        hostile("h3", &[("template.json", &outside.to_string())]),
        hostile("h4", &[("template.json", &up.to_string())]),
        hostile("h5", &[("template.json", &id.to_string())]),
        hostile("h6", &[("other.json", "{}")]),
        hostile("h7", &[("template.json", &good), ("media/001.png", "not a picture")]),
    ] {
        assert!(a.ask(json!({ "cmd": "templateInstall", "path": f })).is_err(), "{f}");
    }
    assert!(!a.dir.join("escape.json").exists());
}

#[test]
fn every_built_in_template_loads_and_draws() {
    let a = app("builtin");
    let l = a.ask(json!({ "cmd": "templates" })).unwrap();
    for t in l.as_array().unwrap() {
        let g = a.ask(json!({ "cmd": "templateGet", "id": t["id"] })).unwrap();
        let p = Project::from_value(g["project"].clone()).unwrap();
        let d = p.root_sequence().unwrap().duration();
        let k = 160.0 / p.settings.width.max(p.settings.height) as f64;
        let (w, h) = ((p.settings.width as f64 * k) as u32, (p.settings.height as f64 * k) as u32);
        for i in 0..5 {
            a.ask(json!({ "cmd": "sheet", "project": p, "sequence": p.root, "times": [d * i / 5], "width": w, "height": h }))
                .unwrap_or_else(|e| panic!("{}: {e}", t["id"]));
        }
    }
}

#[test]
fn player_shows_the_right_frames() {
    let a = app("player");
    let m = numbered("play.mp4", 320, 180, "30", 90, &H264);
    let p = project(320, 180, rate(30, 1), &[&m], vec![track("v", TrackKind::Video, vec![clip("a", &m, 0, 3 * SEC)])]);
    a.ask(json!({ "cmd": "load", "project": p, "sequence": "main" })).unwrap();
    let picture = |after: u64| -> Option<(u64, i64, u32)> {
        let Reply::Bytes(b) = a.reply(json!({ "cmd": "picture", "after": after })).unwrap() else { panic!() };
        if b.is_empty() {
            return None;
        }
        let n = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        Some((
            u64::from_le_bytes(b[..8].try_into().unwrap()),
            i64::from_le_bytes(b[8..16].try_into().unwrap()),
            number(&b[32..], n(16), n(20)),
        ))
    };
    for f in [0i64, 40, 12, 13, 14, 80] {
        let t = rate(30, 1).frame_to_ticks(f);
        a.ask(json!({ "cmd": "seek", "time": t })).unwrap();
        let start = std::time::Instant::now();
        let mut last = 0;
        loop {
            if let Some((s, at, n)) = picture(last) {
                last = s;
                if at == t {
                    assert_eq!(n as i64, f);
                    break;
                }
            }
            assert!(start.elapsed().as_secs() < 10, "frame {f} never arrived");
        }
    }
    a.ask(json!({ "cmd": "play", "from": 0, "rate": 1.0, "looped": false, "range": null })).unwrap();
    let start = std::time::Instant::now();
    let (mut last, mut seen) = (0, vec![]);
    while start.elapsed().as_secs_f64() < 1.5 {
        if last == 0 {
            // The picture from before
            last = picture(0).unwrap().0;
            continue;
        }
        if let Some((s, at, n)) = picture(last) {
            last = s;
            assert_eq!(n as i64, rate(30, 1).ticks_to_frame(at));
            seen.push(n);
        }
    }
    println!("{} pictures, {seen:?}, {}", seen.len(), a.ask(json!({ "cmd": "status" })).unwrap());
    assert!(seen.len() > 25 && seen.is_sorted());
    a.ask(json!({ "cmd": "pause" })).unwrap();
    a.e.shutdown();
}
