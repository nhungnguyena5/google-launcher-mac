//! Lối tắt do người dùng thêm: lấy tên trang, logo (favicon), icon app, lưu dữ liệu.
use std::{
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64(d: &[u8]) -> String {
    let mut o = String::with_capacity(d.len() * 4 / 3 + 4);
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        o.push(B64[(n >> 18) as usize & 63] as char);
        o.push(B64[(n >> 12) as usize & 63] as char);
        o.push(if c.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        o.push(if c.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    o
}

fn stdout(cmd: &str, args: &[&str]) -> Option<Vec<u8>> {
    let o = Command::new(cmd).args(args).output().ok()?;
    o.status.success().then_some(o.stdout)
}

fn support_dir() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Library/Application Support/GoogleLauncher")
}

// ---------- Lưu / đọc danh sách lối tắt (JSON do giao diện tạo) ----------
pub fn load_data() -> String {
    let s = std::fs::read_to_string(support_dir().join("shortcuts.json")).unwrap_or_default();
    let s = s.trim();
    if s.starts_with('[') && s.ends_with(']') { s.to_string() } else { String::new() }
}

pub fn save_data(s: &str) {
    let s = s.trim();
    if s.len() > 8_000_000 || !(s.starts_with('[') && s.ends_with(']')) {
        return;
    }
    let dir = support_dir();
    let _ = std::fs::create_dir_all(&dir);
    let tmp = dir.join("shortcuts.json.tmp");
    if std::fs::write(&tmp, s).is_ok() {
        let _ = std::fs::rename(tmp, dir.join("shortcuts.json"));
    }
}

// ---------- Link ----------
pub fn valid_url(u: &str) -> bool {
    (u.starts_with("https://") || u.starts_with("http://"))
        && u.len() < 2000
        && !u.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '\'' || c == '\\')
}

fn host_of(url: &str) -> Option<&str> {
    let rest = url.split("://").nth(1)?;
    let h = rest.split(['/', '?', '#']).next()?;
    let h = h.rsplit('@').next()?.split(':').next()?;
    (!h.is_empty() && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')).then_some(h)
}

fn decode_entities(s: &str) -> String {
    s.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"")
        .replace("&#39;", "'").replace("&#x27;", "'").replace("&nbsp;", " ")
}

pub fn fetch_title(url: &str) -> Option<String> {
    let ua = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15";
    let body = stdout("curl", &["-fsSL", "-m", "8", "-r", "0-200000", "-A", ua, url])
        .or_else(|| stdout("curl", &["-fsSL", "-m", "8", "--max-filesize", "4000000", "-A", ua, url]))?;
    let html = String::from_utf8_lossy(&body).into_owned();
    let lc = html.to_ascii_lowercase();
    let i = lc.find("<title")?;
    let j = lc[i..].find('>')? + i + 1;
    let k = lc[j..].find("</title>")? + j;
    let t = decode_entities(&html[j..k]).split_whitespace().collect::<Vec<_>>().join(" ");
    let t: String = t.chars().take(60).collect();
    (!t.is_empty()).then_some(t)
}

/// Logo của trang (favicon 128px) dạng data URI.
pub fn fetch_favicon(url: &str) -> Option<String> {
    let host = host_of(url)?;
    let api = format!("https://www.google.com/s2/favicons?domain={host}&sz=128");
    let img = stdout("curl", &["-fsSL", "-m", "10", &api])?;
    (img.starts_with(&[0x89, b'P', b'N', b'G'])).then(|| format!("data:image/png;base64,{}", b64(&img)))
}

// ---------- App macOS (.app) ----------
fn tmp_png() -> PathBuf {
    let n = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    std::env::temp_dir().join(format!("glauncher-icon-{n}.png"))
}

fn plist_get(app: &Path, key: &str) -> Option<String> {
    let p = app.join("Contents/Info.plist");
    let o = stdout("plutil", &["-extract", key, "raw", "-o", "-", p.to_str()?])?;
    let s = String::from_utf8_lossy(&o).trim().to_string();
    (!s.is_empty()).then_some(s)
}

fn icns_of(app: &Path) -> Option<PathBuf> {
    let res = app.join("Contents/Resources");
    if let Some(mut f) = plist_get(app, "CFBundleIconFile") {
        if !f.ends_with(".icns") {
            f.push_str(".icns");
        }
        let p = res.join(f);
        if p.exists() {
            return Some(p);
        }
    }
    std::fs::read_dir(res).ok()?.flatten().map(|e| e.path()).find(|p| p.extension().and_then(|e| e.to_str()) == Some("icns"))
}

fn icon_via_sips(app: &Path) -> Option<String> {
    let icns = icns_of(app)?;
    let out = tmp_png();
    stdout("sips", &["-s", "format", "png", "-Z", "128", icns.to_str()?, "--out", out.to_str()?])?;
    let data = std::fs::read(&out).ok();
    let _ = std::fs::remove_file(&out);
    data.map(|d| format!("data:image/png;base64,{}", b64(&d)))
}

/// Dự phòng cho app chỉ có icon trong Assets.car: nhờ macOS (NSWorkspace) vẽ icon.
fn icon_via_jxa(app: &Path) -> Option<String> {
    let out = tmp_png();
    let script = r#"function run(a){ObjC.import('AppKit');var img=$.NSWorkspace.sharedWorkspace.iconForFile(a[0]);img.setSize($.NSMakeSize(128,128));var rep=$.NSBitmapImageRep.alloc.initWithBitmapDataPlanesPixelsWidePixelsHighBitsPerSampleSamplesPerPixelHasAlphaIsPlanarColorSpaceNameBytesPerRowBitsPerPixel($(),128,128,8,4,true,false,$.NSDeviceRGBColorSpace,0,0);$.NSGraphicsContext.saveGraphicsState;$.NSGraphicsContext.currentContext=$.NSGraphicsContext.graphicsContextWithBitmapImageRep(rep);img.drawInRectFromRectOperationFraction($.NSMakeRect(0,0,128,128),$.NSZeroRect,$.NSCompositeSourceOver,1);$.NSGraphicsContext.restoreGraphicsState;var png=rep.representationUsingTypeProperties($.NSBitmapImageFileTypePNG,$());png.writeToFileAtomically(a[1],true);}"#;
    stdout("osascript", &["-l", "JavaScript", "-e", script, app.to_str()?, out.to_str()?])?;
    let data = std::fs::read(&out).ok();
    let _ = std::fs::remove_file(&out);
    data.filter(|d| d.starts_with(&[0x89, b'P', b'N', b'G'])).map(|d| format!("data:image/png;base64,{}", b64(&d)))
}

/// (tên hiển thị, icon data URI nếu lấy được)
pub fn app_info(app: &Path) -> (String, Option<String>) {
    let stem = app.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "App".into());
    let name = plist_get(app, "CFBundleDisplayName").or_else(|| plist_get(app, "CFBundleName")).unwrap_or(stem);
    let icon = icon_via_sips(app).or_else(|| icon_via_jxa(app));
    (name, icon)
}

pub fn clipboard() -> String {
    stdout("pbpaste", &[]).map(|b| String::from_utf8_lossy(&b).trim().chars().take(2000).collect()).unwrap_or_default()
}
