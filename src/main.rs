use global_hotkey::{
    hotkey::{Code, HotKey, Modifiers},
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
};
use std::{path::PathBuf, process::Command, sync::Mutex, time::Instant};
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::macos::{ActivationPolicy, EventLoopExtMacOS},
    window::WindowBuilder,
};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use wry::{DragDropEvent, WebViewBuilder};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc};

mod shortcuts;

const W: f64 = 420.0;
const H: f64 = 560.0;
const REPO: &str = "nhungnguyena5/google-launcher-mac";
const LABEL: &str = "local.gsuite-launcher";
const VERSION: &str = match option_env!("APP_VERSION") {
    Some(v) => v,
    None => "0.0.0",
};
static LATEST_URL: Mutex<Option<String>> = Mutex::new(None);

enum Ev {
    Tray(TrayIconEvent),
    Hotkey(GlobalHotKeyEvent),
    Ipc(String),
    Js(String),
    Files(Vec<PathBuf>),
    Quit,
}

fn log(msg: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("/tmp/google-launcher.log") {
        let _ = writeln!(f, "{msg}");
    }
}

/// Vẽ icon 3x3 chấm màu Google (không cần file ảnh).
fn make_icon() -> Icon {
    let n = 44u32;
    let colors = [
        [234, 67, 53], [251, 188, 5], [66, 133, 244],
        [66, 133, 244], [234, 67, 53], [52, 168, 83],
        [52, 168, 83], [66, 133, 244], [251, 188, 5],
    ];
    let mut px = vec![0u8; (n * n * 4) as usize];
    let step = n as f32 / 3.0;
    for y in 0..n {
        for x in 0..n {
            let (cx, cy) = ((x as f32 / step) as usize, (y as f32 / step) as usize);
            let (mx, my) = ((cx as f32 + 0.5) * step, (cy as f32 + 0.5) * step);
            let d = ((x as f32 - mx).powi(2) + (y as f32 - my).powi(2)).sqrt();
            if d < step * 0.36 && cx < 3 && cy < 3 {
                let i = ((y * n + x) * 4) as usize;
                let c = colors[cy * 3 + cx];
                px[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
    }
    Icon::from_rgba(px, n, n).unwrap()
}

// ---------- Thứ tự app do người dùng kéo thả ----------
fn order_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join("Library/Application Support/GoogleLauncher/order.txt")
}
fn load_order() -> String {
    std::fs::read_to_string(order_path()).unwrap_or_default().trim().to_string()
}
fn save_order(names: &str) {
    // chỉ chấp nhận chữ, số và dấu |
    if !names.chars().all(|c| c.is_alphanumeric() || c == '|') {
        return;
    }
    let p = order_path();
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(p, names);
}

// ---------- Khởi động cùng máy (LaunchAgent) ----------
fn agent_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join("Library/LaunchAgents").join(format!("{LABEL}.plist"))
}
fn autostart_enabled() -> bool {
    agent_path().exists()
}
fn set_autostart(on: bool) -> std::io::Result<()> {
    let p = agent_path();
    if !on {
        return match std::fs::remove_file(&p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    clear_own_quarantine();
    let exe = std::env::current_exe()?;
    // Ưu tiên mở qua LaunchServices (`open -a <app>`): chạy đúng như người dùng bấm mở app,
    // và macOS ghi nhận mục khởi động dưới chương trình `open` do Apple ký.
    let app = exe.ancestors().nth(3).filter(|a| a.extension().and_then(|e| e.to_str()) == Some("app"));
    let xml = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;");
    let args = match app {
        Some(a) => format!("<string>/usr/bin/open</string><string>-a</string><string>{}</string>", xml(&a.to_string_lossy())),
        None => format!("<string>{}</string>", xml(&exe.to_string_lossy())),
    };
    let plist = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n<key>Label</key><string>{LABEL}</string>\n<key>ProgramArguments</key><array>{args}</array>\n<key>RunAtLoad</key><true/>\n<key>LimitLoadToSessionType</key><string>Aqua</string>\n<key>ProcessType</key><string>Interactive</string>\n</dict></plist>\n"
    );
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(p, plist)
}

// ---------- Cập nhật từ GitHub Releases ----------
fn run(cmd: &str, args: &[&str]) -> Result<String, String> {
    let o = Command::new(cmd).args(args).output().map_err(|e| format!("{cmd}: {e}"))?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    } else {
        Err(format!("{cmd} lỗi: {}", String::from_utf8_lossy(&o.stderr).trim()))
    }
}

fn json_values<'a>(src: &'a str, key: &str) -> Vec<&'a str> {
    let pat = format!("\"{key}\"");
    let mut out = vec![];
    let mut rest = src;
    while let Some(i) = rest.find(&pat) {
        rest = &rest[i + pat.len()..];
        let t = rest.trim_start().trim_start_matches(':').trim_start();
        if let Some(t) = t.strip_prefix('"') {
            if let Some(e) = t.find('"') {
                out.push(&t[..e]);
            }
        }
    }
    out
}

fn ver(s: &str) -> Vec<u32> {
    s.trim_start_matches('v').split('.').map(|x| x.parse().unwrap_or(0)).collect()
}

fn check_latest() -> Result<(String, String), String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let body = run("curl", &["-fsSL", "--max-time", "15", "-H", "Accept: application/vnd.github+json", &url])
        .map_err(|_| "Không kết nối được máy chủ cập nhật".to_string())?;
    let tag = json_values(&body, "tag_name").first().map(|s| s.to_string()).ok_or("Không đọc được phiên bản")?;
    let dmg = json_values(&body, "browser_download_url")
        .into_iter()
        .find(|u| u.ends_with(".dmg"))
        .map(|s| s.to_string())
        .ok_or("Release không có file .dmg")?;
    Ok((tag, dmg))
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"").replace(['\n', '\r', '\u{2028}', '\u{2029}'], " ")
}

fn safe_id(s: &str) -> bool {
    !s.is_empty() && s.len() < 40 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn spawn_check(p: EventLoopProxy<Ev>, manual: bool) {
    std::thread::spawn(move || match check_latest() {
        Ok((tag, url)) if ver(&tag) > ver(VERSION) => {
            *LATEST_URL.lock().unwrap() = Some(url);
            let _ = p.send_event(Ev::Js(format!("setUpdate('avail','{}')", esc(&tag))));
        }
        Ok(_) if manual => {
            let _ = p.send_event(Ev::Js("setUpdate('latest','')".into()));
        }
        Err(e) if manual => {
            let _ = p.send_event(Ev::Js(format!("setUpdate('error','{}')", esc(&e))));
        }
        _ => {}
    });
}

fn do_update() -> Result<(), String> {
    let url = LATEST_URL.lock().unwrap().clone().ok_or("Chưa có bản mới")?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let app = exe.ancestors().nth(3).ok_or("Không xác định được vị trí app")?.to_path_buf();
    if app.extension().and_then(|e| e.to_str()) != Some("app") {
        return Err("Chỉ cập nhật được khi chạy từ file .app".into());
    }
    let app_s = app.to_string_lossy().into_owned();
    if app_s.contains(['\'', '"', '\\']) {
        return Err("Đường dẫn app có ký tự đặc biệt".into());
    }
    let stage = "/tmp/GoogleLauncher-stage";
    let new = format!("{stage}/Google Launcher.app");
    let (dmg, mnt) = ("/tmp/GoogleLauncher-update.dmg", "/tmp/glauncher-mnt");
    let _ = run("hdiutil", &["detach", "-quiet", "-force", mnt]);
    let _ = std::fs::remove_dir_all(stage);
    std::fs::create_dir_all(stage).map_err(|e| format!("Không tạo được thư mục tạm: {e}"))?;
    let _ = std::fs::create_dir_all(mnt);
    run("curl", &["-fL", "--max-time", "300", "-o", dmg, &url]).map_err(|_| "Tải bản cập nhật thất bại")?;
    run("hdiutil", &["attach", "-nobrowse", "-quiet", "-readonly", "-mountpoint", mnt, dmg])?;
    let copied = run("ditto", &[&format!("{mnt}/Google Launcher.app"), &new]);
    let _ = run("hdiutil", &["detach", "-quiet", "-force", mnt]);
    let _ = std::fs::remove_file(dmg);
    copied.map_err(|e| format!("Chép bản mới thất bại: {}", e.chars().take(120).collect::<String>()))?;
    // Script chạy riêng: đợi app thoát, thay bản mới (xin quyền admin nếu cần), mở lại
    Command::new("sh")
        .args([
            "-c",
            r#"sleep 1
if ! { rm -rf "$1" && ditto "$2" "$1"; } 2>/dev/null; then
  cmd="rm -rf '$1' && ditto '$2' '$1'"
  osascript -e "do shell script \"$cmd\" with administrator privileges"
fi
xattr -dr com.apple.quarantine "$1" 2>/dev/null
rm -rf "$3"
open "$1""#,
            "sh",
            &app_s,
            &new,
            stage,
        ])
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Gỡ cờ quarantine của chính bundle này (người dùng đã tự mở được app một lần),
/// để các lần khởi động sau (đăng nhập, sau cập nhật) không bị Gatekeeper chặn lại.
fn clear_own_quarantine() {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(app) = exe.ancestors().nth(3) {
            if app.extension().and_then(|e| e.to_str()) == Some("app") {
                let _ = Command::new("xattr")
                    .args(["-dr", "com.apple.quarantine"])
                    .arg(app)
                    .output();
            }
        }
    }
}

fn main() {
    std::panic::set_hook(Box::new(|i| log(&format!("panic: {i}"))));
    log(&format!("start v{VERSION}"));
    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    event_loop.set_activation_policy(ActivationPolicy::Accessory); // không hiện Dock
    let proxy = event_loop.create_proxy();

    let p = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |e| {
        let _ = p.send_event(Ev::Tray(e));
    }));
    let p = proxy.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |e| {
        let _ = p.send_event(Ev::Hotkey(e));
    }));

    let mut _tray: Option<tray_icon::TrayIcon> = None;
    let mut shown_at = Instant::now();
    let mut pinned = false;

    // Phím tắt toàn cục: Option + G
    let hk_manager = GlobalHotKeyManager::new().unwrap();
    let _ = hk_manager.register(HotKey::new(Some(Modifiers::ALT), Code::KeyG));

    let window = WindowBuilder::new()
        .with_inner_size(LogicalSize::new(W, H))
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_always_on_top(true)
        .with_visible(false)
        .build(&event_loop)
        .unwrap();

    let p = proxy.clone();
    let p2 = proxy.clone();
    let file_drag = Arc::new(AtomicBool::new(false));
    let webview = WebViewBuilder::new()
        .with_transparent(true)
        // File (.app) → Rust xử lý. Link kéo từ trình duyệt → để HTML5 của WebView xử lý.
        .with_drag_drop_handler(move |ev| match ev {
            DragDropEvent::Enter { paths, .. } => {
                let any = !paths.is_empty();
                file_drag.store(any, Ordering::Relaxed);
                any
            }
            DragDropEvent::Over { .. } => file_drag.load(Ordering::Relaxed),
            DragDropEvent::Drop { paths, .. } => {
                let any = !paths.is_empty();
                file_drag.store(false, Ordering::Relaxed);
                if any {
                    let _ = p2.send_event(Ev::Files(paths));
                }
                any
            }
            DragDropEvent::Leave => {
                file_drag.store(false, Ordering::Relaxed);
                false
            }
            _ => false,
        })
        .with_html(include_str!("ui.html"))
        .with_ipc_handler(move |req| {
            let _ = p.send_event(Ev::Ipc(req.body().to_string()));
        })
        .build(&window)
        .unwrap();

    let show = |w: &tao::window::Window, wv: &wry::WebView, at: Option<(f64, f64)>| {
        if let Some((x, y)) = at {
            w.set_outer_position(LogicalPosition::new(x, y));
        }
        w.set_visible(true);
        w.set_focus();
        let _ = wv.evaluate_script("reset()");
        let _ = wv.focus();
    };
    let state_js = || format!("setState({},'{}')", autostart_enabled(), VERSION);

    let _keep = hk_manager;
    event_loop.run(move |event, target, flow| {
        *flow = ControlFlow::Wait;
        match event {
            // macOS: tray icon phải tạo SAU khi event loop bắt đầu chạy
            Event::NewEvents(StartCause::Init) => {
                match TrayIconBuilder::new().with_icon(make_icon()).with_tooltip("Google Launcher").build() {
                    Ok(t) => _tray = Some(t),
                    Err(e) => log(&format!("tray error: {e}")),
                }
                clear_own_quarantine();
                if autostart_enabled() {
                    let _ = set_autostart(true); // làm mới plist theo định dạng mới nhất
                }
                spawn_check(proxy.clone(), false); // tự kiểm tra bản mới khi mở app
            }
            Event::UserEvent(Ev::Tray(TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                ..
            })) => {
                if window.is_visible() {
                    window.set_visible(false);
                } else {
                    let _ = rect;
                    let sf = window.scale_factor();
                    let mut x = 8.0;
                    if let Ok(c) = target.cursor_position() {
                        x = c.x / sf - W / 2.0;
                    }
                    if let Some(m) = window.current_monitor() {
                        x = x.min(m.size().width as f64 / sf - W - 8.0);
                    }
                    let x = x.max(8.0);
                    let y = 32.0;
                    shown_at = Instant::now();
                    show(&window, &webview, Some((x, y)));
                }
            }
            Event::UserEvent(Ev::Hotkey(e)) if e.state == HotKeyState::Pressed => {
                if window.is_visible() {
                    window.set_visible(false);
                } else {
                    let mut at = None;
                    if let Some(m) = window.current_monitor() {
                        let sf = m.scale_factor();
                        at = Some((m.size().width as f64 / sf / 2.0 - W / 2.0, 60.0));
                    }
                    shown_at = Instant::now();
                    show(&window, &webview, at);
                }
            }
            Event::UserEvent(Ev::Js(js)) => {
                let _ = webview.evaluate_script(&js);
            }
            Event::UserEvent(Ev::Files(paths)) => {
                for path in paths.into_iter().filter(|p| p.extension().and_then(|e| e.to_str()) == Some("app")) {
                    let p = proxy.clone();
                    std::thread::spawn(move || {
                        let (name, icon) = shortcuts::app_info(&path);
                        let id = format!("a{:x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
                        let js = format!(
                            "addApp(\"{}\",\"{}\",\"{}\",\"{}\")",
                            id,
                            esc(&name),
                            esc(&path.to_string_lossy()),
                            icon.unwrap_or_default()
                        );
                        let _ = p.send_event(Ev::Js(js));
                    });
                }
            }
            Event::UserEvent(Ev::Quit) => *flow = ControlFlow::Exit,
            Event::UserEvent(Ev::Ipc(msg)) => match msg.as_str() {
                "quit" => *flow = ControlFlow::Exit,
                "hide" => window.set_visible(false),
                "init" => {
                    let _ = webview.evaluate_script(&state_js());
                    let data = shortcuts::load_data();
                    if data.is_empty() {
                        let _ = webview.evaluate_script("loadData(null)");
                        let _ = webview.evaluate_script(&format!("setOrder('{}')", esc(&load_order())));
                    } else {
                        let _ = webview.evaluate_script(&format!("loadData({data})"));
                    }
                }
                m if m.starts_with("order:") => save_order(&m["order:".len()..]),
                m if m.starts_with("save:") => shortcuts::save_data(&m["save:".len()..]),
                m if m.starts_with("pin:") => pinned = &m[4..] == "1",
                "clip" => {
                    let _ = webview.evaluate_script(&format!("setClip(\"{}\")", esc(&shortcuts::clipboard())));
                }
                m if m.starts_with("addurl:") || m.starts_with("fetchicon:") => {
                    let fetch_name = m.starts_with("addurl:");
                    let rest = m.split_once(':').map(|x| x.1).unwrap_or("");
                    if let Some((id, url)) = rest.split_once('|') {
                        if safe_id(id) && shortcuts::valid_url(url) {
                            let (id, url, p) = (id.to_string(), url.to_string(), proxy.clone());
                            std::thread::spawn(move || {
                                let title = if fetch_name { shortcuts::fetch_title(&url) } else { None };
                                let icon = shortcuts::fetch_favicon(&url);
                                let js = format!(
                                    "updateItem(\"{}\",\"{}\",\"{}\")",
                                    esc(&id),
                                    esc(&title.unwrap_or_default()),
                                    icon.unwrap_or_default()
                                );
                                let _ = p.send_event(Ev::Js(js));
                            });
                        }
                    }
                }
                m if m.starts_with("openapp:") => {
                    let path = PathBuf::from(&m["openapp:".len()..]);
                    if path.extension().and_then(|e| e.to_str()) == Some("app") && path.exists() {
                        let _ = Command::new("open").arg(&path).spawn();
                    }
                    if !pinned {
                        window.set_visible(false);
                    }
                }
                "autostart" => {
                    if let Err(e) = set_autostart(!autostart_enabled()) {
                        log(&format!("autostart error: {e}"));
                    }
                    let _ = webview.evaluate_script(&state_js());
                }
                "checkupdate" => spawn_check(proxy.clone(), true),
                "doupdate" => {
                    let p = proxy.clone();
                    std::thread::spawn(move || match do_update() {
                        Ok(()) => {
                            let _ = p.send_event(Ev::Quit);
                        }
                        Err(e) => {
                            log(&format!("update error: {e}"));
                            let _ = p.send_event(Ev::Js(format!("setUpdate('error','{}')", esc(&e))));
                        }
                    });
                }
                m => {
                    if let Some(url) = m.strip_prefix("open:") {
                        if shortcuts::valid_url(url) {
                            let _ = Command::new("open").arg(url).spawn();
                        }
                    }
                    if !pinned {
                        window.set_visible(false);
                    }
                }
            },
            Event::WindowEvent { event: WindowEvent::Focused(false), .. } => {
                if !pinned && shown_at.elapsed().as_millis() > 500 {
                    window.set_visible(false);
                }
            }
            _ => {}
        }
    });
}
