//! Offline Ctrl+F proof in a real, hidden Tauri/WebView2 window.
//! Only synthetic data and a new process-local WebView profile. No global input or debug port.
#[path = "../src/find_keys.rs"]
mod find_keys;
use serde_json::{Value, json};
use std::time::Duration;
use tauri::{Manager, WebviewWindow, WebviewWindowBuilder};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller3;
use webview2_com::{CallDevToolsProtocolMethodCompletedHandler, CoTaskMemPWSTR};
use windows_core::Interface;

#[tauri::command]
fn snapshot() -> Value {
    let mut notes: Vec<Value> = (0..450).map(|i|json!({
        "id":format!("unit-{i}"), "title":format!("Метка {i}"),"kind":"idea","group":"demo",
        "path":format!("Notes/unit-{i}.md"), "tags":[], "summary":"Описание для теста", "time":"","url":"","source":"",
        "x":120+(i%25)*332, "y":110+(i/25)*208, "body":"Проверка **Ёж**. Ещё ёж."
    })).collect();
    notes[0]["summary"] = json!(format!("{}Далёкий фрагмент{}", "длинный текст ".repeat(600),
        " после точки".repeat(240)));
    notes[1]["summary"] = json!("Фрагмент для сравнения");
    notes[2]["body"] = json!(format!("{}скрытые <img onerror=x> СИМВОЛЫ после текста", "Далеко ".repeat(700)));
    json!({
        "watcher":"live","filePaths":[],"events":[],"history":{},
        "graph":{"schemaVersion":1,"edges":[],
        "groups":[{"id":"demo","title":"Демонстрационная коллекция","subtitle":"","color":"#88aabb"}],
        "notes":notes}
    })
}
#[tauri::command]
fn resume() -> Value {
    Value::Null
}

#[tauri::command]
fn atlas_update_ready(window: WebviewWindow) {
    window.eval(include_str!("find_fixture.js")).unwrap();
}

#[tauri::command]
fn fixture_find(window: WebviewWindow) {
    let win = window.clone();
    window.with_webview(move |webview| unsafe {
        let view = webview.controller().CoreWebView2().unwrap();
        let method = CoTaskMemPWSTR::from("Input.dispatchKeyEvent");
        let params = CoTaskMemPWSTR::from(r#"{"type":"rawKeyDown","modifiers":2,"code":"KeyF","key":"f","windowsVirtualKeyCode":70,"nativeVirtualKeyCode":70}"#);
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |status,_| {
            status?;
            win.eval("window.fixtureContinue()").unwrap();
            Ok(())
        }));
        view.CallDevToolsProtocolMethod(*method.as_ref().as_pcwstr(), *params.as_ref().as_pcwstr(), &done).unwrap();
    }).unwrap();
}

#[tauri::command]
fn fixture_end(window: WebviewWindow, report: String) {
    let pass = report == "PASS" && !window.is_visible().unwrap_or(true);
    println!(
        "Desktop WebView2 Ctrl+F: {report}; hidden={}",
        !window.is_visible().unwrap_or(true)
    );
    window.app_handle().exit(if pass { 0 } else { 2 });
}

fn main() {
    let profile =
        std::env::temp_dir().join(format!("atlas-webview-fixture-{}", std::process::id()));
    std::fs::create_dir(&profile).expect("only run with a new, empty test profile");
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            snapshot,
            resume,
            atlas_update_ready,
            fixture_find,
            fixture_end
        ])
        .setup(move |app| {
            let config = app.config().app.windows.first().unwrap();
            let window = WebviewWindowBuilder::from_config(app, config)?
                .visible(false)
                .focused(false)
                .skip_taskbar(true)
                .data_directory(profile)
                .build()?;
            assert!(!window.is_visible()?);
            window.with_webview(|webview| {
                let controller = webview.controller();
                let scale = if std::env::var("ATLAS_FIXTURE_DPI").as_deref() == Ok("150") {
                    1.5
                } else {
                    1.0
                };
                let view = controller.cast::<ICoreWebView2Controller3>().unwrap();
                // Only this invisible test controller; no system DPI changes.
                unsafe {
                    view.SetShouldDetectMonitorScaleChanges(false).unwrap();
                    view.SetRasterizationScale(scale).unwrap();
                    let mut actual = 0.0;
                    view.RasterizationScale(&mut actual).unwrap();
                    assert!((actual - scale).abs() < 0.001);
                    println!("WebView2 fixture scale={actual}");
                }
                find_keys::install(&controller).expect("bind Ctrl+F")
            })?;
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(30));
                eprintln!("desktop fixture timeout");
                handle.exit(3);
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("hidden Atlas WebView2 fixture");
}
