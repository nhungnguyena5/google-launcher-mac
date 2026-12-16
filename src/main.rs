use global_hotkey::{
    hotkey::{Code, HotKey, Modifiers},
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
};
use std::process::Command;
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::macos::{ActivationPolicy, EventLoopExtMacOS},
    window::WindowBuilder,
};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem},
    Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent,
};
use wry::WebViewBuilder;

const W: f64 = 420.0;
const H: f64 = 520.0;

enum Ev {
    Tray(TrayIconEvent),
    Menu(MenuEvent),
    Hotkey(GlobalHotKeyEvent),
    Ipc(String),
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

fn log(msg: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("/tmp/google-launcher.log") {
        let _ = writeln!(f, "{msg}");
    }
}

fn main() {
    std::panic::set_hook(Box::new(|i| log(&format!("panic: {i}"))));
    log("start");
    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    event_loop.set_activation_policy(ActivationPolicy::Accessory); // không hiện Dock
    let proxy = event_loop.create_proxy();

    let p = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |e| {
        let _ = p.send_event(Ev::Tray(e));
    }));
    let p = proxy.clone();
    MenuEvent::set_event_handler(Some(move |e| {
        let _ = p.send_event(Ev::Menu(e));
    }));
    let p = proxy.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |e| {
        let _ = p.send_event(Ev::Hotkey(e));
    }));

    let quit = MenuItem::new("Quit", true, None);
    let mut _tray: Option<tray_icon::TrayIcon> = None;

    // Phím tắt toàn cục: Option + G
    let hk_manager = GlobalHotKeyManager::new().unwrap();
    let hotkey = HotKey::new(Some(Modifiers::ALT), Code::KeyG);
    let _ = hk_manager.register(hotkey);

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
    let webview = WebViewBuilder::new()
        .with_transparent(true)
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

    let _keep = hk_manager;
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            // macOS: tray icon phải tạo SAU khi event loop bắt đầu chạy
            Event::NewEvents(StartCause::Init) => {
                let menu = Menu::new();
                let _ = menu.append(&quit);
                match TrayIconBuilder::new()
                    .with_icon(make_icon())
                    .with_tooltip("Google Launcher")
                    .with_menu(Box::new(menu))
                    .with_menu_on_left_click(false)
                    .build()
                {
                    Ok(t) => _tray = Some(t),
                    Err(e) => log(&format!("tray error: {e}")),
                }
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
                    let sf = window.scale_factor();
                    let x = rect.position.x / sf + rect.size.width as f64 / sf / 2.0 - W / 2.0;
                    let y = (rect.position.y + rect.size.height as f64) / sf + 6.0;
                    show(&window, &webview, Some((x.max(8.0), y)));
                }
            }
            Event::UserEvent(Ev::Hotkey(e)) if e.state == HotKeyState::Pressed => {
                if window.is_visible() {
                    window.set_visible(false);
                } else {
                    // Không biết vị trí icon → đặt giữa phía trên màn hình
                    let mut at = None;
                    if let Some(m) = window.current_monitor() {
                        let sf = m.scale_factor();
                        let s = m.size();
                        at = Some((s.width as f64 / sf / 2.0 - W / 2.0, 60.0));
                    }
                    show(&window, &webview, at);
                }
            }
            Event::UserEvent(Ev::Menu(e)) if e.id == quit.id() => *flow = ControlFlow::Exit,
            Event::UserEvent(Ev::Ipc(msg)) => {
                if let Some(url) = msg.strip_prefix("open:") {
                    if url.starts_with("https://") {
                        let _ = Command::new("open").arg(url).spawn();
                    }
                }
                window.set_visible(false);
            }
            Event::WindowEvent { event: WindowEvent::Focused(false), .. } => {
                window.set_visible(false);
            }
            _ => {}
        }
    });
}
