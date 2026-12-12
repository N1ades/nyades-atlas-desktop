#![windows_subsystem = "windows"]
mod attachment;
mod files;
mod git_history;
mod sync_compat;
mod ciphertext;
mod vault;
mod watch;
mod updater;
mod updater_win;
mod updater_install;
mod updater_policy;
mod autostart;
mod find_keys;
use serde_json::{Value, json};
use std::{path::PathBuf, sync::{Arc,Mutex,atomic::{AtomicBool,Ordering}}, thread};
use tauri::{
    Emitter, Manager, WebviewWindowBuilder,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
struct Data {
    history: Mutex<git_history::History>,
    ledger: Mutex<files::Log>,
    root: Result<PathBuf, String>,
    watcher: Mutex<String>,
    resume: Mutex<Value>,
    mutation: Arc<Mutex<()>>,
    closing: Arc<AtomicBool>,
    updating: Arc<AtomicBool>,
    health: Mutex<Option<PathBuf>>,
}
#[tauri::command]
fn snapshot(state: tauri::State<'_, Data>) -> Result<Value, String> {
    let root = state.root.as_ref().map_err(Clone::clone)?;
    let mut s = vault::read_vault(root)?;
    s["watcher"] = json!(*state.watcher.lock().map_err(|_| "State")?);
    s["fileEvents"] = json!(state.ledger.lock().map_err(|_| "State")?.events);
    {
        let h = state.history.lock().map_err(|_| "history")?;
        s["history"] = h.recent();
        s["gitStatus"] = json!(h.status);
    }
    Ok(s)
}
#[tauri::command]
fn get_note(state: tauri::State<'_, Data>, relative: String) -> Result<vault::Detail, String> {
    vault::detail(state.root.as_ref().map_err(Clone::clone)?, &relative)
}
#[tauri::command]
fn copy_reference(
    state: tauri::State<'_, Data>,
    relative: String,
    id: String,
    mode: String,
) -> Result<(), String> {
    let d = vault::detail(state.root.as_ref().map_err(Clone::clone)?, &relative)?;
    if id.is_empty()
        || id.len() > 128
        || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || PathBuf::from(&relative)
            .file_stem()
            .and_then(|s| s.to_str())
            != Some(id.as_str())
    {
        return Err("Путь не соответствует ID карточки".into());
    }
    let v = match mode.as_str() {
        "path" => d.path,
        "id" => id,
        "uri" => d.uri,
        "context" => format!("Atlas: {id}\n{}\n{}", d.path, d.uri),
        _ => return Err("Неизвестный формат ссылки".into()),
    };
    arboard::Clipboard::new()
        .map_err(|e| e.to_string())?
        .set_text(v)
        .map_err(|e| e.to_string())
}
#[tauri::command]
fn resume(state: tauri::State<'_, Data>) -> Value {
    state.resume.lock().map(|x| x.clone()).unwrap_or_default()
}
#[tauri::command]
fn to_tray(
    app: tauri::AppHandle,
    state: tauri::State<'_, Data>,
    location: Value,
) -> Result<(), String> {
    if location.to_string().len() < 2048 {
        if let Ok(mut r) = state.resume.lock() {
            *r = location
        }
    }
    if let Some(w) = app.get_webview_window("main") {
        w.destroy().map_err(|e| e.to_string())?;
    }
    Ok(())
}
#[tauri::command]
fn quit(app: tauri::AppHandle) {
    app.exit(0)
}
#[tauri::command]
fn chrome(app: tauri::AppHandle, bg: u32, edge: u32) {
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    let Some(hwnd) = app.get_webview_window("main").and_then(|w| w.hwnd().ok()) else {
        return;
    };
    let bgr = |v: u32| ((v & 255) << 16) | (v & 0xff00) | ((v >> 16) & 255);
    let dark = ((bg >> 16) * 299 + ((bg >> 8) & 255) * 587 + (bg & 255) * 114 < 128000) as u32;
    for (attr, v) in [(20, dark), (33, 1), (34, bgr(edge)), (35, bgr(bg))] {
        unsafe {
            DwmSetWindowAttribute(hwnd.0 as _, attr, &v as *const u32 as _, 4);
        }
    }
}
fn show(app: &tauri::AppHandle) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window("main") {
        w.show()?;
        w.unminimize()?;
        return w.set_focus();
    }
    let cfg = app
        .config()
        .app
        .windows
        .first()
        .expect("bundled window config");
    let window = WebviewWindowBuilder::from_config(app, cfg)?
        .on_navigation(|u| {
            matches!(
                (u.scheme(), u.host_str()),
                ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost"))
            )
        })
        .build()?;
    window.with_webview(|webview| {
        if let Err(error) = find_keys::install(&webview.controller()) {
            eprintln!("WebView2 Ctrl+F handler unavailable: {error}");
        }
    })?;
    Ok(())
}
fn card_arg(args: &[String]) -> Result<Option<String>, String> {
    let mut it = args.iter();
    let mut found = None;
    while let Some(a) = it.next() {
        if a == "--open-card" || a == "--check-open-card" {
            if found.is_some() {
                return Err("Укажи только одну карточку".into());
            }
            let p = it.next().ok_or("Не указан путь к карточке")?;
            if !git_history::card(p) {
                return Err("Нужен относительный Markdown-путь внутри Atlas".into());
            }
            found = Some(p.clone())
        }
    }
    Ok(found)
}
fn requested_card(
    root: &Result<PathBuf, String>,
    args: &[String],
) -> Result<Option<String>, String> {
    let Some(p) = card_arg(args)? else {
        return Ok(None);
    };
    let r = root.as_ref().map_err(Clone::clone)?;
    vault::detail(r, &p)?;
    Ok(Some(p))
}
fn location_for_card(p: &str) -> Value {
    json!({"view":"atlas","openPath":p})
}
fn open_requested(app: &tauri::AppHandle, args: &[String]) {
    let state = app.state::<Data>();
    let request = requested_card(&state.root, args);
    if let Ok(Some(p)) = &request {
        if let Ok(mut slot) = state.resume.lock() {
            *slot = location_for_card(p)
        }
    }
    if request.is_err() {
        return;
    }
    let was_open = app.get_webview_window("main").is_some();
    if show(app).is_ok() && was_open {
        if let Ok(Some(p)) = request {
            let _ = app.emit_to("main", "atlas-open-card", p);
        }
    }
}
#[tauri::command]
fn autostart_status(state: tauri::State<'_, Data>) -> Result<autostart::Status, String> {
    autostart::status(state.root.as_ref().map_err(Clone::clone)?)
}
#[tauri::command]
fn set_autostart(state: tauri::State<'_, Data>, enabled: bool) -> Result<autostart::Status, String> {
    autostart::set(state.root.as_ref().map_err(Clone::clone)?, enabled)
}
fn main() {
    unsafe {
        use windows_sys::Win32::UI::HiDpi::*;
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let args = std::env::args().collect::<Vec<_>>();
    if let Some(result)=sync_compat::cli(&args){
        match result{Ok(v)=>{println!("{v}");return},Err(e)=>{eprintln!("{e}");std::process::exit(2)}}
    }
    if let Some(action) = args.get(1).map(String::as_str).filter(|a| matches!(*a, "--autostart-status" | "--autostart-enable" | "--autostart-disable")) {
        let result = vault::locate().and_then(|root| match action {
            "--autostart-status" => autostart::status(&root),
            "--autostart-enable" => autostart::set(&root, true),
            "--autostart-disable" => autostart::set(&root, false),
            _ => unreachable!(),
        });
        match result {
            Ok(status) => { println!("{}", serde_json::to_string(&status).expect("autostart status")); return; },
            Err(e) => { eprintln!("{e}"); std::process::exit(2); },
        }
    }
    if args.get(1).map(String::as_str)==Some("--atlas-update-identity"){
        std::process::exit(if updater_policy::identity(&args){0}else{2});
    }
    if args.get(1).map(String::as_str)==Some("--apply-atlas-update"){
        std::process::exit(match updater_install::apply_cli(&args){Ok(())=>0,Err(e)=>{eprintln!("{e}");2}});
    }
    if args.get(1).map(String::as_str)==Some("--atlas-update-policy"){
        std::process::exit(match updater_install::check_install_policy(){Ok(())=>0,Err(e)=>{eprintln!("{e}");2}});
    }
    if args.get(1).map(String::as_str)==Some("--check-update"){
        match updater::latest(){Ok(x)=>{println!("{}",json!({"current":updater::VERSION,"offer":x}));return},Err(e)=>{eprintln!("{e}");std::process::exit(2)}}
    }
    if args.iter().any(|a| a == "--check-open-card") {
        let result = (|| -> Result<String, String> {
            let r = vault::locate();
            let p = requested_card(&r, &args)?.ok_or("Не указан путь")?;
            let graph = vault::read_vault(r.as_ref().map_err(Clone::clone)?)?;
            let item = graph["graph"]["notes"]
                .as_array()
                .and_then(|a| a.iter().find(|n| n["path"] == p))
                .ok_or("Карточка не найдена в актуальном холсте")?;
            Ok(format!("open-card valid: {} ({})", p, item["id"]))
        })();
        match result {
            Ok(v) => println!("{v}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(2)
            }
        }
        return;
    }
    // Support diagnostics without creating a window, using the same snapshot reader as the UI.
    if std::env::args().any(|a| a == "--check") {
        let r = vault::locate().and_then(|r| vault::read_vault(&r));
        match r {
            Ok(s) => {
                println!(
                    "notes={} projects={} events={}",
                    s["graph"]["notes"].as_array().unwrap().len(),
                    s["tracker"]["projects"].as_object().map_or(0, |x| x.len()),
                    s["events"].as_array().unwrap().len()
                );
                return;
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(2)
            }
        }
    }
    let root = vault::locate();
    let health=match updater_install::health_stage(&args){Ok(x)=>x,Err(e)=>{eprintln!("{e}");std::process::exit(2)}};
    let initial = requested_card(&root, &args)
        .ok()
        .flatten()
        .map(|p| location_for_card(&p))
        .unwrap_or(Value::Null);
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            open_requested(app, &args);
        }))
        .manage(Data {
            history: Mutex::new(git_history::History::default()),
            ledger: Mutex::new(files::Log::default()),
            root,
            watcher: Mutex::new("не запущено".into()),
            resume: Mutex::new(initial),
            mutation: Arc::new(Mutex::new(())),
            closing: Arc::new(AtomicBool::new(false)),
            updating: Arc::new(AtomicBool::new(false)),
            health: Mutex::new(health),
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            history_list,
            history_preview,
            history_restore,
            get_note,
            copy_reference,
            copy_source_url,
            copy_attachment,
            view_attachment,
            thumbnail,
            attach_file,
            resume,
            to_tray,
            quit,
            chrome,
            check_update,
            install_update,
            atlas_update_ready,
            git_sync_status,
            git_sync_enable,
            git_sync_disable,
            git_sync_now,
            autostart_status,
            set_autostart
        ])
        .setup(|app| {
            let open = MenuItem::with_id(app, "open", "Открыть Atlas", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Выйти из Atlas", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
            let mut tray = TrayIconBuilder::with_id("atlas")
                .tooltip("Nyades Atlas · проекты и события")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => {
                        let _ = show(app);
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|t, e| {
                    if matches!(
                        e,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                    ) {
                        let _ = show(t.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone())
            }
            let _tray = tray.build(app)?;
            let state = app.state::<Data>();
            if let Ok(root) = &state.root {
                let mut lock = state.ledger.lock().unwrap();
                let cache = files::cache_path(root);
                let restored = cache.as_deref().and_then(files::load);
                let first = restored.is_none();
                *lock = restored.unwrap_or_default();
                if let Ok(scan) = files::scan(root) {
                    if files::delta(&mut lock, scan, first, true, files::clock()) {
                        if let Some(c) = &cache {
                            let _ = files::save(c, &lock);
                        }
                    }
                }
                drop(lock);
                *state.history.lock().unwrap() = git_history::History::open(root);
                match watch::start(root) {
                    Ok(rx) => {
                        *state.watcher.lock().unwrap() = "live".into();
                        let h = app.handle().clone();
                        thread::spawn(move || {
                            let d = h.state::<Data>();
                            {
                                let Ok(_gate)=d.mutation.lock() else{return};
                                if d.closing.load(Ordering::Acquire){return}
                                if let Ok(root) = &d.root {sync_history(&d.history, root);}
                            }
                            let _ = h.emit("atlas-change", ());
                            for msg in rx {
                                let d = h.state::<Data>();
                                let Ok(_gate)=d.mutation.lock() else{break};
                                if d.closing.load(Ordering::Acquire){break}
                                if let Err(err) = msg {
                                    if let Ok(mut w) = d.watcher.lock() {
                                        *w = err
                                    }
                                } else if let Ok(root) = &d.root {
                                    match files::scan(root) {
                                        Ok(scan) => {
                                            if let Ok(mut l) = d.ledger.lock() {
                                                if files::delta(
                                                    &mut l,
                                                    scan,
                                                    false,
                                                    false,
                                                    files::clock(),
                                                ) {
                                                    if let Some(c) = &cache {
                                                        if let Err(e) = files::save(c, &l) {
                                                            if let Ok(mut w) = d.watcher.lock() {
                                                                *w = format!("Журнал в памяти: {e}")
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        Err(e) => {
                                            if let Ok(mut w) = d.watcher.lock() {
                                                *w = e
                                            }
                                        }
                                    }
                                }
                                if let Ok(root) = &d.root {
                                    sync_history(&d.history, root);
                                }
                                let _ = h.emit("atlas-change", ());
                            }
                        });
                    }
                    Err(e) => *state.watcher.lock().unwrap() = e,
                }
            }
            if !std::env::args().any(|a| a == "--background") {
                show(app.handle())?;
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Atlas startup failed");
    app.run(|_, event| {
        if let tauri::RunEvent::ExitRequested {
            code: None, api, ..
        } = event
        {
            api.prevent_exit()
        }
    });
}

#[tauri::command]
fn copy_attachment(state: tauri::State<'_, Data>, target: String) -> Result<(), String> {
    let p = attachment::input(state.root.as_ref().map_err(Clone::clone)?, &target)?;
    arboard::Clipboard::new()
        .map_err(|e| e.to_string())?
        .set_text(vault::shell_path(&p))
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn view_attachment(state: tauri::State<'_, Data>, target: String) -> Result<Value, String> {
    let p = state.root.clone()?;
    tauri::async_runtime::spawn_blocking(move || attachment::view(&p, &target))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn thumbnail(state: tauri::State<'_, Data>, target: String) -> Result<String, String> {
    let p = state.root.clone()?;
    tauri::async_runtime::spawn_blocking(move || attachment::thumb(&p, &target))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn attach_file(
    state: tauri::State<'_, Data>,
    relative: String,
    id: String,
    name: String,
    encoded: String,
) -> Result<String, String> {
    let p = state.root.clone()?;
    let gate=state.mutation.clone();let closing=state.closing.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _g=gate.lock().map_err(|_|"Atlas is closing")?;
        if closing.load(Ordering::Acquire){return Err("Atlas is restarting for an update".into())}
        attachment::attach(&p, &relative, &id, &name, &encoded)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
fn copy_source_url(url: String) -> Result<(), String> {
    if url.len() > 6000
        || url.contains(['\n', '\r', '\0'])
        || !(url.starts_with("https://") || url.starts_with("http://"))
    {
        return Err("Нужна обычная ссылка HTTP(S)".into());
    }
    arboard::Clipboard::new()
        .map_err(|e| e.to_string())?
        .set_text(url)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod integration_tests;
#[tauri::command]
fn history_list(
    state: tauri::State<'_, Data>,
    file: String,
) -> Result<Vec<git_history::Item>, String> {
    state.history.lock().map_err(|_| "History")?.entries(&file)
}
#[tauri::command]
fn history_preview(
    state: tauri::State<'_, Data>,
    file: String,
    commit: String,
) -> Result<Value, String> {
    git_history::preview(
        state.root.as_ref().map_err(Clone::clone)?,
        &*state.history.lock().map_err(|_| "History")?,
        &file,
        &commit,
    )
}
#[tauri::command]
fn history_restore(
    state: tauri::State<'_, Data>,
    file: String,
    commit: String,
) -> Result<(), String> {
    let _g=state.mutation.lock().map_err(|_|"Atlas is closing")?;
    if state.closing.load(Ordering::Acquire){return Err("Atlas is restarting for an update".into())}
    git_history::restore(
        state.root.as_ref().map_err(Clone::clone)?,
        &*state.history.lock().map_err(|_| "History")?,
        &file,
        &commit,
    )
}

fn sync_history(history: &Mutex<git_history::History>, root: &std::path::Path) {
    let Ok(mut copy) = history.lock().map(|h| h.clone()) else {
        return;
    };
    copy.sync(root);
    if let Ok(mut h) = history.lock() {
        *h = copy;
    }
}

#[tauri::command]
async fn check_update()->Result<Value,String>{
    let offer=tauri::async_runtime::spawn_blocking(updater::latest).await.map_err(|e|e.to_string())??;
    Ok(json!({"current":updater::VERSION,"edition":"public","offer":offer}))
}
#[tauri::command]
async fn install_update(app:tauri::AppHandle,state:tauri::State<'_,Data>,version:String)->Result<(),String>{
    let root=state.root.clone()?;
    if state.updating.swap(true,Ordering::AcqRel){return Err("An update is already being prepared".into())}
    let gate=state.mutation.clone();let closing=state.closing.clone();let updating=state.updating.clone();
    let result=tauri::async_runtime::spawn_blocking(move||->Result<(),String>{
        let prepared=updater_install::prepare(&version)?;
        let _guard=gate.lock().map_err(|_|"Atlas work gate unavailable")?;
        if closing.swap(true,Ordering::AcqRel){return Err("Atlas is already closing".into())}
        if let Err(e)=updater_install::launch(prepared,&root){
            closing.store(false,Ordering::Release);return Err(e)
        }
        Ok(())
    }).await.map_err(|e|e.to_string()).and_then(|x|x);
    if result.is_ok(){app.exit(0)}else{state.closing.store(false,Ordering::Release);updating.store(false,Ordering::Release)}
    result
}

#[tauri::command]
fn atlas_update_ready(state:tauri::State<'_,Data>)->Result<(),String>{
    let mut health=state.health.lock().map_err(|_|"Atlas update state unavailable")?;
    let Some(stage)=health.as_ref() else{return Ok(())};
    let root=state.root.as_ref().map_err(Clone::clone)?;
    vault::read_vault(root)?;
    if state.watcher.lock().map_err(|_|"Watcher state unavailable")?.as_str()!="live"{return Err("Vault watcher did not start".into())}
    updater_install::report_health(stage)?;
    *health=None;
    Ok(())
}

#[tauri::command]
async fn git_sync_status(state:tauri::State<'_,Data>)->Result<Value,String>{
    let root=state.root.clone()?;
    tauri::async_runtime::spawn_blocking(move||sync_compat::compatibility_status(&root)).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn git_sync_enable(app:tauri::AppHandle,state:tauri::State<'_,Data>,origin:String,mode:sync_compat::EncryptedMode)->Result<(),String>{
    let root=state.root.clone()?;let gate=state.mutation.clone();let closing=state.closing.clone();
    tauri::async_runtime::spawn_blocking(move||{
        let _lock=gate.lock().map_err(|_|"Atlas work gate unavailable")?;
        if closing.load(Ordering::Acquire){return Err("Atlas is restarting".into())}
        sync_compat::enable(&root,&origin,mode)
    }).await.map_err(|e|e.to_string())??;
    if let Ok(mut history)=state.history.lock(){history.status="Git: private repository verified; sync enabled".into()}
    let _=app.emit("atlas-change",());Ok(())
}
#[tauri::command]
async fn git_sync_disable(app:tauri::AppHandle,state:tauri::State<'_,Data>)->Result<(),String>{
    let root=state.root.clone()?;let gate=state.mutation.clone();let closing=state.closing.clone();
    tauri::async_runtime::spawn_blocking(move||{
        let _lock=gate.lock().map_err(|_|"Atlas work gate unavailable")?;
        if closing.load(Ordering::Acquire){return Err("Atlas is restarting".into())}
        sync_compat::disable(&root)
    }).await.map_err(|e|e.to_string())??;
    if let Ok(mut history)=state.history.lock(){history.status="Git: local history".into()}
    let _=app.emit("atlas-change",());Ok(())
}
#[tauri::command]
async fn git_sync_now(app:tauri::AppHandle,state:tauri::State<'_,Data>)->Result<(),String>{
    let root=state.root.clone()?;let gate=state.mutation.clone();let closing=state.closing.clone();
    let mut history=state.history.lock().map_err(|_|"Git state unavailable")?.clone();
    let (result,history)=tauri::async_runtime::spawn_blocking(move||->Result<_,String>{
        let _lock=gate.lock().map_err(|_|"Atlas work gate unavailable")?;
        if closing.load(Ordering::Acquire){return Err("Atlas is restarting".into())}
        let result=sync_compat::sync_now(&root);
        let _=history.refresh(&root);
        history.status=match &result{Ok(_)=>"Git: verified private origin current".into(),Err(e)=>format!("Git: sync paused; local history retained: {e}")};
        Ok((result,history))
    }).await.map_err(|e|e.to_string())??;
    if let Ok(mut h)=state.history.lock(){*h=history}
    let _=app.emit("atlas-change",());result.map(|_|())
}
