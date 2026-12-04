// Lean Browser: a thin shell on Windows WebView2.
// One window. The "chrome" webview draws the bar, tabs, side panel and status line;
// every tab is its own child webview placed over the content area.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, sync::Mutex};
use tauri::{
    webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder},
    window::WindowBuilder,
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl, WindowEvent,
};

const TOP: f64 = 86.0; // address bar + tab strip
const BOTTOM: f64 = 26.0; // status line
const PANEL: f64 = 300.0; // side panel width
const CLAUDE_PORT: u16 = 9222;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Settings {
    tnr: bool,
    claude: bool,
    sleep_minutes: u32,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { tnr: true, claude: false, sleep_minutes: 5 }
    }
}

struct Ui {
    panel_open: bool,
    active: Option<String>,
    settings: Settings,
    args: String,
}

fn cfg_path(app: &AppHandle, name: &str) -> PathBuf {
    let dir = app.path().app_config_dir().unwrap_or_else(|_| PathBuf::from("."));
    let _ = fs::create_dir_all(&dir);
    dir.join(name)
}

fn load_settings(app: &AppHandle) -> Settings {
    fs::read_to_string(cfg_path(app, "settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

// Every webview in the app must be created with identical browser arguments,
// otherwise WebView2 refuses to share one browser process.
fn browser_args(s: &Settings) -> String {
    let mut a = String::from("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection");
    if s.claude {
        a.push_str(&format!(" --remote-debugging-port={CLAUDE_PORT} --remote-debugging-address=127.0.0.1"));
    }
    a
}

fn is_tab(label: &str) -> bool {
    label.starts_with("tab-") || label.starts_with("reader-")
}

// Place the chrome over the whole window and the active tab over the content area.
fn layout(app: &AppHandle) {
    let Some(win) = app.get_window("main") else { return };
    let (Ok(size), Ok(scale)) = (win.inner_size(), win.scale_factor()) else { return };
    let (w, h) = (size.width as f64 / scale, size.height as f64 / scale);
    let ui = app.state::<Mutex<Ui>>();
    let ui = ui.lock().unwrap();
    for wv in win.webviews() {
        let label = wv.label().to_string();
        if label == "chrome" {
            let _ = wv.set_position(LogicalPosition::new(0.0, 0.0));
            let _ = wv.set_size(LogicalSize::new(w, h));
        } else if is_tab(&label) {
            if ui.active.as_deref() == Some(label.as_str()) {
                let x = if ui.panel_open { PANEL.min(w * 0.86) } else { 0.0 };
                let _ = wv.set_position(LogicalPosition::new(x, TOP));
                let _ = wv.set_size(LogicalSize::new((w - x).max(50.0), (h - TOP - BOTTOM).max(50.0)));
                let _ = wv.show();
            } else {
                let _ = wv.hide();
            }
        }
    }
}

#[cfg(windows)]
fn tune_webview(wv: &tauri::Webview, active: bool, block_ads: bool) {
    let _ = wv.with_webview(move |pw| unsafe {
        use webview2_com::Microsoft::Web::WebView2::Win32::*;
        use windows::core::Interface;
        let Ok(core) = pw.controller().CoreWebView2() else { return };
        // Hidden tabs are asked to give memory back; the visible one runs normally.
        if let Ok(c19) = core.cast::<ICoreWebView2_19>() {
            let level = if active { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW };
            let _ = c19.SetMemoryUsageTargetLevel(level);
        }
        if !block_ads {
            return;
        }
        // Edge's own strict tracker list blocks most advertising networks.
        if let Ok(c13) = core.cast::<ICoreWebView2_13>() {
            if let Ok(profile) = c13.Profile() {
                if let Ok(p3) = profile.cast::<ICoreWebView2Profile3>() {
                    let _ = p3.SetPreferredTrackingPreventionLevel(COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT);
                }
            }
        }
        // Our own short list on top, refused before the request leaves the computer.
        let env = pw.environment();
        let _ = core.AddWebResourceRequestedFilter(windows::core::w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
        let mut token = Default::default();
        let _ = core.add_WebResourceRequested(
            &webview2_com::WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let req = args.Request()?;
                let mut uri = windows::core::PWSTR::null();
                req.Uri(&mut uri)?;
                let uri = webview2_com::take_pwstr(uri);
                if is_ad(&uri) {
                    let resp = env.CreateWebResourceResponse(
                        None::<&windows::Win32::System::Com::IStream>,
                        403,
                        windows::core::w!("Blocked"),
                        windows::core::w!(""),
                    )?;
                    args.SetResponse(&resp)?;
                }
                Ok(())
            })),
            &mut token,
        );
    });
}
#[cfg(not(windows))]
fn tune_webview(_wv: &tauri::Webview, _active: bool, _block_ads: bool) {}

const AD_HOSTS: &[&str] = &[
    "doubleclick.net", "googlesyndication.com", "googleadservices.com", "adservice.google.com",
    "pagead2.googlesyndication.com", "googletagservices.com", "adnxs.com", "amazon-adsystem.com",
    "taboola.com", "outbrain.com", "criteo.com", "criteo.net", "rubiconproject.com", "pubmatic.com",
    "openx.net", "casalemedia.com", "scorecardresearch.com", "moatads.com", "quantserve.com",
    "adsrvr.org", "advertising.com", "yieldmo.com", "sharethrough.com", "teads.tv", "smartadserver.com",
    "media.net", "revcontent.com", "mgid.com", "zemanta.com", "adform.net", "bidswitch.net",
    "contextweb.com", "33across.com", "indexww.com", "lijit.com", "sovrn.com", "gumgum.com",
    "triplelift.com", "3lift.com", "adroll.com", "ads-twitter.com", "ads.linkedin.com", "connect.facebook.net",
    "hotjar.com", "popads.net", "propellerads.com", "exoclick.com", "onesignal.com", "pushcrew.com",
];

fn is_ad(uri: &str) -> bool {
    let Ok(u) = url::Url::parse(uri) else { return false };
    let Some(host) = u.host_str() else { return false };
    AD_HOSTS.iter().any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

// Runs inside every web page: hides leftover ad slots, cookie and sign-up nags,
// and (when switched on) shows the text in Times New Roman.
fn page_script(tnr: bool) -> String {
    let mut css = String::from(
        "ins.adsbygoogle,[id^='google_ads'],[id^='div-gpt-ad'],[class*='ad-slot'],[class*='AdSlot'],[data-ad-slot],[aria-label='Advertisement'],\
         iframe[src*='doubleclick'],iframe[src*='googlesyndication'],[id*='taboola'],[class*='taboola'],[class*='outbrain'],\
         [id*='onetrust-banner'],#credential_picker_container,[class*='newsletter-popup'],[class*='signup-modal']{display:none!important}",
    );
    if tnr {
        css.push_str(
            "body,body *:not(i):not(svg):not(svg *):not(code):not(pre):not(kbd):not(samp):not([class*='icon']):not([class*='Icon']):not([class*='material']):not([class*='fa-']):not([class*='glyph']){font-family:'Times New Roman',Times,serif!important}",
        );
    }
    format!(
        "(()=>{{const css={css:?};const add=()=>{{if(document.getElementById('__lean_css'))return;const s=document.createElement('style');s.id='__lean_css';s.textContent=css;(document.head||document.documentElement).appendChild(s)}};if(document.documentElement)add();document.addEventListener('DOMContentLoaded',add);}})();"
    )
}

#[tauri::command]
async fn open_tab(app: AppHandle, label: String, url: String, active: bool) -> Result<(), String> {
    let win = app.get_window("main").ok_or("no window")?;
    if app.get_webview(&label).is_some() {
        return Ok(());
    }
    let (args, tnr) = {
        let ui = app.state::<Mutex<Ui>>();
        let ui = ui.lock().unwrap();
        (ui.args.clone(), ui.settings.tnr)
    };
    let target = if label.starts_with("reader-") {
        WebviewUrl::App(format!("reader.html#{}", urlencode(&url)).into())
    } else {
        WebviewUrl::External(url.parse().map_err(|e: url::ParseError| e.to_string())?)
    };
    let (a1, a2, a3, l1, l2, l3) = (app.clone(), app.clone(), app.clone(), label.clone(), label.clone(), label.clone());
    let mut b = WebviewBuilder::new(&label, target)
        .additional_browser_args(&args)
        .on_document_title_changed(move |_, title| {
            let _ = a1.emit_to("chrome", "tab-title", (l1.clone(), title));
        })
        .on_page_load(move |_, p| {
            let state = if p.event() == PageLoadEvent::Finished { "done" } else { "loading" };
            let _ = a2.emit_to("chrome", "tab-url", (l2.clone(), p.url().to_string(), state));
        })
        .on_new_window(move |u, _| {
            let _ = a3.emit_to("chrome", "new-tab", (l3.clone(), u.to_string()));
            NewWindowResponse::Deny
        });
    if label.starts_with("tab-") {
        b = b.initialization_script(page_script(tnr));
    }
    let wv = win
        .add_child(b, LogicalPosition::new(0.0, TOP), LogicalSize::new(100.0, 100.0))
        .map_err(|e| e.to_string())?;
    tune_webview(&wv, active, label.starts_with("tab-"));
    if active {
        app.state::<Mutex<Ui>>().lock().unwrap().active = Some(label);
    }
    layout(&app);
    Ok(())
}

fn urlencode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

#[tauri::command]
fn show_tab(app: AppHandle, label: String) {
    let prev = app.state::<Mutex<Ui>>().lock().unwrap().active.replace(label.clone());
    if let Some(p) = prev.and_then(|p| app.get_webview(&p)) {
        tune_webview(&p, false, false);
    }
    if let Some(w) = app.get_webview(&label) {
        tune_webview(&w, true, false);
    }
    layout(&app);
}

#[tauri::command]
fn close_tab(app: AppHandle, label: String) {
    if let Some(w) = app.get_webview(&label) {
        let _ = w.close();
    }
    let ui = app.state::<Mutex<Ui>>();
    let mut ui = ui.lock().unwrap();
    if ui.active.as_deref() == Some(label.as_str()) {
        ui.active = None;
    }
}

#[tauri::command]
fn go(app: AppHandle, label: String, url: String) -> Result<(), String> {
    let w = app.get_webview(&label).ok_or("tab not open")?;
    w.navigate(url.parse().map_err(|e: url::ParseError| e.to_string())?).map_err(|e| e.to_string())
}

#[tauri::command]
fn nav(app: AppHandle, label: String, action: String) {
    if let Some(w) = app.get_webview(&label) {
        let _ = match action.as_str() {
            "back" => w.eval("history.back()"),
            "forward" => w.eval("history.forward()"),
            _ => w.reload(),
        };
    }
}

#[tauri::command]
fn set_zoom(app: AppHandle, label: String, zoom: f64) {
    if let Some(w) = app.get_webview(&label) {
        let _ = w.set_zoom(zoom.clamp(0.25, 5.0));
    }
}

#[tauri::command]
fn set_panel(app: AppHandle, open: bool) {
    app.state::<Mutex<Ui>>().lock().unwrap().panel_open = open;
    layout(&app);
}

#[tauri::command]
fn load_state(app: AppHandle) -> String {
    fs::read_to_string(cfg_path(&app, "state.json")).unwrap_or_else(|_| "{}".into())
}

#[tauri::command]
fn save_state(app: AppHandle, json: String) -> Result<(), String> {
    let p = cfg_path(&app, "state.json");
    let tmp = p.with_extension("tmp");
    fs::write(&tmp, json).and_then(|_| fs::rename(&tmp, &p)).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_settings(app: AppHandle) -> Settings {
    app.state::<Mutex<Ui>>().lock().unwrap().settings.clone()
}

// Returns true when the change needs a restart to take effect.
#[tauri::command]
fn set_settings(app: AppHandle, settings: Settings) -> Result<bool, String> {
    let ui = app.state::<Mutex<Ui>>();
    let mut ui = ui.lock().unwrap();
    let restart = browser_args(&settings) != ui.args || settings.tnr != ui.settings.tnr;
    ui.settings = settings.clone();
    fs::write(cfg_path(&app, "settings.json"), serde_json::to_string_pretty(&settings).unwrap())
        .map_err(|e| e.to_string())?;
    Ok(restart)
}

#[tauri::command]
fn restart(app: AppHandle) {
    app.restart();
}

#[tauri::command]
async fn pick_book(app: AppHandle) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    app.dialog()
        .file()
        .add_filter("Books", &["epub", "pdf"])
        .blocking_pick_file()
        .and_then(|f| f.into_path().ok())
        .map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
fn file_url(path: String) -> Result<String, String> {
    url::Url::from_file_path(&path).map(|u| u.to_string()).map_err(|_| "bad path".into())
}

#[tauri::command]
fn read_book(path: String) -> Result<tauri::ipc::Response, String> {
    if !path.to_lowercase().ends_with(".epub") {
        return Err("Only EPUB files are read here".into());
    }
    fs::read(&path).map(tauri::ipc::Response::new).map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            open_tab, show_tab, close_tab, go, nav, set_zoom, set_panel, load_state, save_state,
            get_settings, set_settings, restart, pick_book, file_url, read_book
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let settings = load_settings(&handle);
            let args = browser_args(&settings);
            app.manage(Mutex::new(Ui { panel_open: false, active: None, settings, args: args.clone() }));
            let win = WindowBuilder::new(app, "main")
                .title("Lean Browser")
                .inner_size(1280.0, 820.0)
                .min_inner_size(520.0, 400.0)
                .maximized(true)
                .build()?;
            let size = win.inner_size()?.to_logical::<f64>(win.scale_factor()?);
            win.add_child(
                WebviewBuilder::new("chrome", WebviewUrl::App("index.html".into())).additional_browser_args(&args),
                LogicalPosition::new(0.0, 0.0),
                size,
            )?;
            let h2 = handle.clone();
            win.on_window_event(move |e| {
                if let WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } = e {
                    layout(&h2);
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Lean Browser failed to start");
}
