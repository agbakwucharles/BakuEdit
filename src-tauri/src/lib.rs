//! The desktop shell. It opens the window and passes requests to the engine, which knows nothing about Tauri.
#[cfg(target_os = "macos")]
mod quit;

use bakuedit_engine::{
    api::{Engine, Reply, Request},
    error::Error,
    media::probe,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, Once, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use tauri::{
    AppHandle, Emitter, Manager, RunEvent, State,
    ipc::{InvokeResponseBody, Response},
};
use tauri_plugin_opener::OpenerExt;

/// Files that the system asked to open and the window has not taken yet
#[derive(Default)]
struct Opened(Mutex<Vec<PathBuf>>);

/// Every request of the interface. Pictures and sound go back as raw bytes.
#[tauri::command]
async fn engine(engine: State<'_, Arc<Engine>>, request: Request) -> Result<Response, Error> {
    let e = engine.inner().clone();
    // Requests may read files or wait for a frame, which must not hold up the others.
    let r = tauri::async_runtime::spawn_blocking(move || e.handle(request))
        .await
        .map_err(|e| Error::Unavailable(format!("The request ended early: {e}")))??;
    Ok(Response::new(match r {
        Reply::Json(v) => InvokeResponseBody::Json(v.to_string()),
        Reply::Bytes(b) => InvokeResponseBody::Raw(b),
    }))
}

static START: OnceLock<Instant> = OnceLock::new();

/// The window asks for this as soon as it can work, so the first call also tells how long the start took.
#[tauri::command]
fn opened_files(files: State<'_, Opened>) -> Vec<PathBuf> {
    static READY: Once = Once::new();
    READY.call_once(|| log::info!("ready after {} ms", START.get().map_or(0, |t| t.elapsed().as_millis())));
    std::mem::take(&mut *files.0.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Whether the window holds changes that are not in a file yet
static UNSAVED: AtomicBool = AtomicBool::new(false);
#[tauri::command]
fn unsaved(yes: bool) {
    UNSAVED.store(yes, Ordering::Release);
}

/// Opens a finished video, sound or picture with the program of the system. Nothing else can be started this way.
#[tauri::command]
fn open_media(app: AppHandle, path: PathBuf) -> Result<(), Error> {
    if !path.is_absolute() || !(path.is_dir() || path.is_file() && probe::supported(&path)) {
        return Err(Error::Invalid("Only folders and media files can be opened.".into()));
    }
    app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(|e| Error::Unavailable(e.to_string()))
}

const OURS: [&str; 4] = ["bakuedit", "bakuarchive", "bakutemplate", "bakupack"];
fn receive(app: &AppHandle, files: impl IntoIterator<Item = PathBuf>) {
    let files: Vec<_> = files
        .into_iter()
        .filter(|f| f.is_file() && (probe::supported(f) || f.extension().is_some_and(|e| OURS.iter().any(|o| e.eq_ignore_ascii_case(o)))))
        .collect();
    if files.is_empty() {
        return;
    }
    if let Some(o) = app.try_state::<Opened>() {
        o.0.lock().unwrap_or_else(|e| e.into_inner()).extend(files);
        if let Err(e) = app.emit("opened-files", ()) {
            log::warn!("the window was not told about new files: {e}");
        }
    }
}
fn from_arguments(args: &[String], dir: &Path) -> Vec<PathBuf> {
    args.iter().skip(1).filter(|a| !a.starts_with('-')).map(|a| dir.join(a)).collect()
}
fn focus(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// The usual menu. Quitting goes through the window, so that unsaved changes are asked about.
#[cfg(target_os = "macos")]
fn menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{AboutMetadata, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
    let quit = MenuItemBuilder::with_id("quit", "Quit BakuEdit").accelerator("Cmd+Q").build(app)?;
    let about =
        AboutMetadata { version: Some(env!("CARGO_PKG_VERSION").into()), copyright: Some("MIT License".into()), ..Default::default() };
    let own = SubmenuBuilder::new(app, "BakuEdit")
        .about(Some(about))
        .separator()
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .item(&quit)
        .build()?;
    let edit = SubmenuBuilder::new(app, "Edit").undo().redo().separator().cut().copy().paste().select_all().build()?;
    let window = SubmenuBuilder::new(app, "Window").minimize().maximize().build()?;
    MenuBuilder::new(app).items(&[&own, &edit, &window]).build()
}

pub fn run() {
    START.get_or_init(Instant::now);
    let builder = tauri::Builder::default()
        // Two copies would write to the same data. The second one hands its files to the first and ends.
        .plugin(tauri_plugin_single_instance::init(|app, args, dir| {
            focus(app);
            receive(app, from_arguments(&args, Path::new(&dir)));
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .max_file_size(2_000_000)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepOne)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init());
    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu).on_menu_event(|app, e| {
        if e.id() == "quit" {
            match app.get_webview_window("main") {
                Some(w) => drop(w.close()),
                None => app.exit(0),
            }
        }
    });
    let app = builder
        .manage(Opened::default())
        .setup(|app| {
            let packs = app.path().resolve("packs/essentials.bakupack", tauri::path::BaseDirectory::Resource).ok().filter(|p| p.is_file());
            if packs.is_none() {
                log::warn!("the sounds that come with the app are missing");
            }
            let e = Engine::new(&app.path().app_data_dir()?, &app.path().app_cache_dir()?, packs.into_iter().collect())?;
            app.manage(e);
            #[cfg(target_os = "macos")]
            quit::watch(app.handle());
            log::info!("BakuEdit {} started on {} {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
            let args: Vec<String> = std::env::args().collect();
            receive(app.handle(), from_arguments(&args, &std::env::current_dir().unwrap_or_default()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![engine, opened_files, open_media, unsaved])
        .build(tauri::generate_context!());
    match app {
        Ok(a) => a.run(|_app, e| {
            #[cfg(target_os = "macos")]
            if let RunEvent::Opened { urls } = &e {
                receive(_app, urls.iter().filter_map(|u| u.to_file_path().ok()));
            }
            if let RunEvent::Exit = e {
                log::info!("BakuEdit ended");
            }
        }),
        Err(e) => {
            // There is no window yet that could show this.
            log::error!("{e}");
            eprintln!("BakuEdit could not start: {e}");
            std::process::exit(1);
        }
    }
}
