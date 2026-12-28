//! Themed desktop (Ajustes → Área de trabalho), Windows only.
//!
//! Nothing of the user's is changed: no shortcut, no icon file, no wallpaper
//! setting, no code inside Explorer. Three windows of ours do the drawing:
//!   * "desk": the scene, the widgets and the themed desktop icons, a child of
//!     Progman right under the real icons;
//!   * "deskbar-N": one per taskbar, above it, click-through: the themed icons.
//! The real icons and taskbar stay where they are and keep taking every click;
//! they are only made nearly transparent (alpha 1 of 255: 0 would let clicks
//! through). `restore` puts them back. Three locks keep a crash from leaving the
//! user without a taskbar: a guard process, started by Explorer and not by us,
//! restores everything when this one ends; nothing is hidden while the guard is
//! not running; and nothing stays hidden when a page stops saying it draws.

use serde::Serialize;
use tauri::AppHandle;

pub const RESTORE_ARG: &str = "--desk-restore";
pub const DEFAULT: &str = "default";

/// Themes the page can draw; anything else means "default" (Windows as it is).
pub fn known(theme: &str) -> &str {
    match theme {
        "pixel" => "pixel",
        "jarvis" => "jarvis",
        "orbita" => "orbita",
        "glass" => "glass",
        "sumi" => "sumi",
        "bordo" => "bordo",
        _ => DEFAULT,
    }
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// One icon of the desktop, in pixels from the scene window's corner.
#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeskIcon {
    pub name: String,
    /// Key of its picture (desk_icon_image).
    pub key: String,
    pub x: i32,
    pub y: i32,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeskState {
    pub theme: String,
    pub widgets: bool,
    pub icons: bool,
    /// Each monitor inside the scene window, the primary first.
    pub monitors: Vec<Rect>,
    /// Icon side and cell width, pixels.
    pub icon_size: i32,
    pub cell_w: i32,
    pub items: Vec<DeskIcon>,
    /// A window covers this monitor: its scene stops moving.
    pub covered: Vec<bool>,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BarButton {
    /// "start" | "app" | "tray" | "clock"
    pub kind: String,
    pub key: String,
    pub rect: Rect,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BarState {
    pub theme: String,
    /// Its corner, from the same origin as DeskState::monitors.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub buttons: Vec<BarButton>,
    /// Changes with the bar's picture (desk_bar_image).
    pub stamp: u32,
}

#[cfg(windows)]
pub use win::{restore, restore_after, spawn};

#[cfg(not(windows))]
pub fn spawn(_app: AppHandle) {}
#[cfg(not(windows))]
pub fn restore() {}
#[cfg(not(windows))]
pub fn restore_after(_pid: u32) {}

/// What the settings ask for; the worker follows within a tick.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Debug, PartialEq)]
struct Wanted {
    theme: String,
    widgets: bool,
    icons: bool,
    start: bool,
}

static WANTED: std::sync::Mutex<Option<Wanted>> = std::sync::Mutex::new(None);

pub fn configure(theme: &str, widgets: bool, icons: bool, start: bool) {
    *WANTED.lock().unwrap() = Some(Wanted { theme: known(theme).into(), widgets, icons, start });
}

#[tauri::command]
pub fn desk_state() -> DeskState {
    #[cfg(windows)]
    return win::SHARED.lock().unwrap().desk.clone();
    #[cfg(not(windows))]
    DeskState::default()
}

#[tauri::command]
pub fn desk_bar_state(index: usize) -> BarState {
    #[cfg(windows)]
    return win::SHARED.lock().unwrap().bars.get(index).map(|b| b.0.clone()).unwrap_or_default();
    #[cfg(not(windows))]
    {
        let _ = index;
        BarState::default()
    }
}

/// Each page says, every couple of seconds, that it is drawing.
static ALIVE: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>> = std::sync::LazyLock::new(Default::default);

#[tauri::command]
pub fn desk_alive(window: tauri::WebviewWindow) {
    ALIVE.lock().unwrap().insert(window.label().to_string(), std::time::Instant::now());
}

/// The real taskbar's pixels, BGRA, top row first.
#[tauri::command]
pub fn desk_bar_image(index: usize) -> tauri::ipc::Response {
    #[cfg(windows)]
    let bytes = win::SHARED.lock().unwrap().bars.get(index).map(|b| b.1.clone()).unwrap_or_default();
    #[cfg(not(windows))]
    let bytes = {
        let _ = index;
        Vec::new()
    };
    tauri::ipc::Response::new(bytes)
}

/// A 48 px icon, BGRA (empty when Windows has none for it).
#[tauri::command]
pub fn desk_icon_image(key: String) -> tauri::ipc::Response {
    #[cfg(windows)]
    let bytes = win::SHARED.lock().unwrap().images.get(&key).cloned().unwrap_or_default();
    #[cfg(not(windows))]
    let bytes = {
        let _ = key;
        Vec::new()
    };
    tauri::ipc::Response::new(bytes)
}

#[cfg(windows)]
pub(crate) mod win {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use tauri::{Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
    use windows::core::{w, Interface, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::Com::*;
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Accessibility::*;
    use windows::Win32::UI::Shell::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    pub const DESK: &str = "desk";
    const TICK: Duration = Duration::from_millis(150);
    const ICON: i32 = 48;
    /// Nearly invisible, still clickable.
    const GHOST: u8 = 1;

    #[derive(Default)]
    pub struct Shared {
        pub desk: DeskState,
        pub bars: Vec<(BarState, Vec<u8>)>,
        pub images: HashMap<String, Vec<u8>>,
    }
    pub static SHARED: std::sync::LazyLock<Mutex<Shared>> = std::sync::LazyLock::new(Default::default);

    // ── Finding the shell's windows ──────────────────────────────────────────

    fn child(parent: Option<HWND>, after: Option<HWND>, class: PCWSTR) -> Option<HWND> {
        unsafe { FindWindowExW(parent, after, class, PCWSTR::null()).ok().filter(|h| !h.is_invalid()) }
    }

    /// The window holding the icons (SHELLDLL_DefView) and its parent.
    fn icons_view() -> Option<(HWND, HWND)> {
        let progman = child(None, None, w!("Progman"))?;
        if let Some(v) = child(Some(progman), None, w!("SHELLDLL_DefView")) {
            return Some((progman, v));
        }
        // Older desktops: a top-level WorkerW holds it.
        let mut at = None;
        while let Some(worker) = child(None, at, w!("WorkerW")) {
            if let Some(v) = child(Some(worker), None, w!("SHELLDLL_DefView")) {
                return Some((worker, v));
            }
            at = Some(worker);
        }
        None
    }

    fn taskbars() -> Vec<HWND> {
        let mut out: Vec<HWND> = child(None, None, w!("Shell_TrayWnd")).into_iter().collect();
        let mut at = None;
        while let Some(h) = child(None, at, w!("Shell_SecondaryTrayWnd")) {
            out.push(h);
            at = Some(h);
        }
        out
    }

    fn rect(h: HWND) -> RECT {
        let mut r = RECT::default();
        unsafe {
            let _ = GetWindowRect(h, &mut r);
        }
        r
    }

    // ── Transparency, and back ───────────────────────────────────────────────

    fn set_alpha(h: HWND, alpha: u8) {
        unsafe {
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            if ex & WS_EX_LAYERED.0 == 0 {
                if alpha == 255 {
                    return;
                }
                SetWindowLongW(h, GWL_EXSTYLE, (ex | WS_EX_LAYERED.0) as i32);
            } else {
                let mut now = 255u8;
                if GetLayeredWindowAttributes(h, None, Some(&mut now), None).is_ok() && now == alpha {
                    return;
                }
            }
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), alpha, LWA_ALPHA);
        }
    }

    /// Windows' own icons and taskbars, fully visible again. Safe to call at
    /// any time, from any process.
    pub fn restore() {
        if let Some((_, view)) = icons_view() {
            set_alpha(view, 255);
        }
        for bar in taskbars() {
            set_alpha(bar, 255);
            unsafe {
                // The taskbar is not layered by itself.
                let ex = GetWindowLongW(bar, GWL_EXSTYLE) as u32;
                SetWindowLongW(bar, GWL_EXSTYLE, (ex & !WS_EX_LAYERED.0) as i32);
                let _ = RedrawWindow(Some(bar), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_FRAME);
            }
        }
    }

    // ── The guard ────────────────────────────────────────────────────────────

    fn guard_name(pid: u32) -> HSTRING {
        HSTRING::from(format!("Local\\JarvisDeskGuard-{pid}"))
    }

    fn running(pid: u32) -> bool {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Diagnostics::ToolHelp::*;
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return true };
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut found = false;
            let mut more = Process32FirstW(snap, &mut e).is_ok();
            while more && !found {
                found = e.th32ProcessID == pid;
                more = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
            found
        }
    }

    /// The guard process: says it is there (a named mutex), waits for the app
    /// to end, however it ends, and puts Windows' look back.
    pub fn restore_after(pid: u32) {
        use windows::Win32::System::Threading::CreateMutexW;
        let _held = unsafe { CreateMutexW(None, false, &guard_name(pid)) };
        // By the list of processes: a handle to an elevated app may be refused.
        while running(pid) {
            std::thread::sleep(Duration::from_millis(250));
        }
        // More than once: the app's last pass may still have been under way.
        for _ in 0..4 {
            restore();
            std::thread::sleep(Duration::from_millis(300));
        }
    }

    fn guarded() -> bool {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
        unsafe {
            match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &guard_name(std::process::id())) {
                Ok(h) => {
                    let _ = CloseHandle(h);
                    true
                }
                Err(_) => false,
            }
        }
    }

    /// Explorer's own automation object: what it starts is its child, not ours.
    fn shell_of(view: &IFolderView2) -> windows::core::Result<IShellDispatch2> {
        unsafe {
            let shell_view: IShellView = view.cast()?;
            let folder: IShellFolderViewDual = shell_view.GetItemObject::<IDispatch>(SVGIO_BACKGROUND)?.cast()?;
            folder.Application()?.cast()
        }
    }

    pub fn child_shell() -> Option<IShellDispatch2> {
        shell_of(&folder_view()?).ok()
    }

    /// Asks Explorer to start the guard. As our own child it would be ended
    /// together with us (a killed process tree, a job object).
    fn start_guard(view: &IFolderView2) -> windows::core::Result<()> {
        use windows::core::BSTR;
        let exe = std::env::current_exe().unwrap_or_default();
        unsafe {
            shell_of(view)?.ShellExecute(
                &BSTR::from(exe.to_string_lossy().as_ref()),
                &VARIANT::from(BSTR::from(format!("{RESTORE_ARG} {}", std::process::id()))),
                &VARIANT::default(),
                &VARIANT::default(),
                &VARIANT::from(0i32),
            )
        }
    }

    /// The page drew itself in the last seconds (desk_alive).
    fn drawing(label: &str) -> bool {
        ALIVE.lock().unwrap().get(label).is_some_and(|t| t.elapsed() < Duration::from_secs(6))
    }

    // ── Pictures ─────────────────────────────────────────────────────────────

    unsafe fn bitmap_bytes(bmp: HBITMAP, w: i32, h: i32) -> Vec<u8> {
        let dc = GetDC(None);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        GetDIBits(dc, bmp, 0, h as u32, Some(buf.as_mut_ptr() as *mut _), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        buf
    }

    /// What the taskbar draws, even while it is nearly transparent.
    fn capture(h: HWND, w: i32, hgt: i32) -> Vec<u8> {
        if w <= 0 || hgt <= 0 {
            return Vec::new();
        }
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let bmp = CreateCompatibleBitmap(screen, w, hgt);
            let old = SelectObject(dc, bmp.into());
            // 2 = PW_RENDERFULLCONTENT: the taskbar is drawn by composition.
            let ok = windows::Win32::Storage::Xps::PrintWindow(h, dc, windows::Win32::Storage::Xps::PRINT_WINDOW_FLAGS(2)).as_bool();
            SelectObject(dc, old);
            let out = if ok { bitmap_bytes(bmp, w, hgt) } else { Vec::new() };
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
            out
        }
    }

    pub fn image_of(item: &IShellItem) -> Vec<u8> {
        unsafe {
            let Ok(f) = item.cast::<IShellItemImageFactory>() else { return Vec::new() };
            let size = windows::Win32::Foundation::SIZE { cx: ICON, cy: ICON };
            let Ok(bmp) = f.GetImage(size, SIIGBF_ICONONLY) else { return Vec::new() };
            let mut bm = BITMAP::default();
            GetObjectW(bmp.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _));
            let out = if bm.bmWidth == ICON && bm.bmHeight.abs() == ICON { bitmap_bytes(bmp, ICON, ICON) } else { Vec::new() };
            let _ = DeleteObject(bmp.into());
            out
        }
    }

    pub fn remember(key: &str, make: impl FnOnce() -> Vec<u8>) {
        if SHARED.lock().unwrap().images.contains_key(key) {
            return;
        }
        let img = make();
        SHARED.lock().unwrap().images.insert(key.to_string(), img);
    }

    fn hash(bytes: &[u8]) -> u32 {
        // Every pixel, eight bytes at a time (FNV-1a over words).
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for c in bytes.chunks_exact(8) {
            h = (h ^ u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]])).wrapping_mul(0x0100_0000_01b3);
        }
        (h ^ (h >> 32)) as u32
    }

    // ── The desktop's icons ──────────────────────────────────────────────────

    fn folder_view() -> Option<IFolderView2> {
        unsafe {
            let shell: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
            let mut hwnd = 0i32;
            let desktop = VARIANT::from(0i32); // CSIDL_DESKTOP
            let disp = shell.FindWindowSW(&desktop, &VARIANT::default(), SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH).ok()?;
            let sp: IServiceProvider = disp.cast().ok()?;
            let browser: IShellBrowser = sp.QueryService(&SID_STopLevelBrowser).ok()?;
            browser.QueryActiveShellView().ok()?.cast().ok()
        }
    }

    /// (icon side, cell width, icons). Positions are the list's own, which
    /// starts at the corner of the virtual screen, like our window.
    fn read_icons(view: &IFolderView2, list: HWND) -> Option<(i32, i32, Vec<DeskIcon>)> {
        const LVM_GETITEMSTATE: u32 = 0x102C;
        const LVIS_SELECTED: isize = 2;
        unsafe {
            let n = view.ItemCount(SVGIO_ALLVIEW).ok()?;
            let mut spacing = POINT::default();
            let _ = view.GetSpacing(&mut spacing);
            let (mut mode, mut size) = (FOLDERVIEWMODE::default(), ICON);
            let _ = view.GetViewModeAndIconSize(&mut mode, &mut size);
            let mut out = Vec::new();
            for i in 0..n {
                let Ok(pidl) = view.Item(i) else { continue };
                let pos = view.GetItemPosition(pidl).unwrap_or_default();
                CoTaskMemFree(Some(pidl as *const _));
                let Ok(item) = view.GetItem::<IShellItem>(i) else { continue };
                let text = |kind| {
                    item.GetDisplayName(kind)
                        .map(|p| {
                            let s = p.to_string().unwrap_or_default();
                            CoTaskMemFree(Some(p.0 as *const _));
                            s
                        })
                        .unwrap_or_default()
                };
                let name = text(SIGDN_NORMALDISPLAY);
                let key = format!("desk:{}", text(SIGDN_DESKTOPABSOLUTEPARSING));
                remember(&key, || image_of(&item));
                let state = SendMessageW(list, LVM_GETITEMSTATE, Some(WPARAM(i as usize)), Some(LPARAM(LVIS_SELECTED))).0;
                out.push(DeskIcon { name, key, x: pos.x, y: pos.y, selected: state & LVIS_SELECTED != 0 });
            }
            Some((size, spacing.x, out))
        }
    }

    // ── The taskbar's buttons ────────────────────────────────────────────────

    fn read_buttons(uia: &IUIAutomation, bar: HWND) -> Option<Vec<BarButton>> {
        unsafe {
            let origin = rect(bar);
            let root = uia.ElementFromHandle(bar).ok()?;
            let req = uia.CreateCacheRequest().ok()?;
            for p in [UIA_ClassNamePropertyId, UIA_AutomationIdPropertyId, UIA_BoundingRectanglePropertyId] {
                req.AddProperty(p).ok()?;
            }
            let all = root.FindAllBuildCache(TreeScope_Descendants, &uia.CreateTrueCondition().ok()?, &req).ok()?;
            let mut out = Vec::new();
            let mut tray = Vec::new();
            for i in 0..all.Length().ok()? {
                let Ok(e) = all.GetElement(i) else { continue };
                let class = e.CachedClassName().map(|s| s.to_string()).unwrap_or_default();
                let id = e.CachedAutomationId().map(|s| s.to_string()).unwrap_or_default();
                let r = e.CachedBoundingRectangle().unwrap_or_default();
                let at = Rect { x: r.left - origin.left, y: r.top - origin.top, w: r.right - r.left, h: r.bottom - r.top };
                if at.w <= 0 || at.h <= 0 {
                    continue;
                }
                if id == "StartButton" {
                    out.push(BarButton { kind: "start".into(), key: String::new(), rect: at });
                } else if class.starts_with("Taskbar.") && class != "Taskbar.TaskbarFrameAutomationPeer" {
                    let key = id.strip_prefix("Appid: ").unwrap_or(&id).to_string();
                    remember(&key, || {
                        SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(format!("shell:AppsFolder\\{key}")), None)
                            .map(|it| image_of(&it))
                            .unwrap_or_default()
                    });
                    out.push(BarButton { kind: "app".into(), key, rect: at });
                } else if class.starts_with("SystemTray.") && class != "SystemTray.ShowDesktopButton" {
                    tray.push((class, at));
                }
            }
            // The clock is the last wide one.
            let clock = tray.iter().rposition(|(c, _)| c == "SystemTray.OmniButton");
            for (i, (_, at)) in tray.into_iter().enumerate() {
                out.push(BarButton { kind: if Some(i) == clock { "clock" } else { "tray" }.into(), key: String::new(), rect: at });
            }
            Some(out)
        }
    }

    /// The taskbar can be seen (not under a game, a video or a sliding-out).
    fn bar_visible(bar: HWND) -> bool {
        let r = rect(bar);
        let (w, y) = (r.right - r.left, (r.top + r.bottom) / 2);
        if !unsafe { IsWindowVisible(bar) }.as_bool() {
            return false;
        }
        [w / 50, w / 4, w / 2, w * 3 / 4].iter().any(|dx| unsafe {
            let h = WindowFromPoint(POINT { x: r.left + dx, y });
            !h.is_invalid() && GetAncestor(h, GA_ROOT) == bar
        })
    }

    /// Monitors, the primary first, from the virtual screen's corner.
    fn monitors() -> (RECT, Vec<Rect>) {
        unsafe extern "system" fn each(_: HMONITOR, _: HDC, r: *mut RECT, out: LPARAM) -> windows::core::BOOL {
            (*(out.0 as *mut Vec<RECT>)).push(*r);
            true.into()
        }
        let mut all: Vec<RECT> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut all as *mut _ as isize));
            let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
            let whole = RECT { left: x, top: y, right: x + GetSystemMetrics(SM_CXVIRTUALSCREEN), bottom: y + GetSystemMetrics(SM_CYVIRTUALSCREEN) };
            all.sort_by_key(|r| (r.left != 0 || r.top != 0, r.left, r.top));
            let list = all.iter().map(|r| Rect { x: r.left - x, y: r.top - y, w: r.right - r.left, h: r.bottom - r.top }).collect();
            (whole, list)
        }
    }

    /// A maximized or full-screen window hides the middle of this monitor and
    /// its corners: nobody sees the scene there.
    fn covered(whole: &RECT, m: &Rect, desktop: HWND) -> bool {
        let pts = [(8, 8), (m.w / 2, m.h / 2), (m.w - 8, 8), (8, m.h - 60), (m.w - 8, m.h - 60)];
        let mut same: Option<HWND> = None;
        for (dx, dy) in pts {
            let h = unsafe { GetAncestor(WindowFromPoint(POINT { x: whole.left + m.x + dx, y: whole.top + m.y + dy }), GA_ROOT) };
            if h == desktop || h.is_invalid() || same.is_some_and(|s| s != h) {
                return false;
            }
            same = Some(h);
        }
        true
    }

    // ── Our windows ──────────────────────────────────────────────────────────

    fn page(app: &AppHandle, query: &str) -> WebviewUrl {
        #[cfg(dev)]
        if let Some(mut base) = app.config().build.dev_url.clone() {
            base.set_path("/desk.html");
            base.set_query(Some(query));
            return WebviewUrl::External(base);
        }
        let _ = app;
        WebviewUrl::App(format!("desk.html?{query}").into())
    }

    fn build(app: &AppHandle, label: &str, query: &str, transparent: bool, keys: bool) -> Option<(WebviewWindow, HWND)> {
        let win = WebviewWindowBuilder::new(app, label, page(app, query))
            .additional_browser_args(crate::BROWSER_ARGS)
            .title("Jarvis — área de trabalho")
            .inner_size(200.0, 60.0)
            .position(-32000.0, -32000.0)
            .resizable(false)
            .decorations(false)
            .transparent(transparent)
            .shadow(false)
            .skip_taskbar(true)
            .focused(false)
            .focusable(keys)
            .disable_drag_drop_handler()
            .visible(true)
            .build()
            .map_err(|e| crate::log::line(format!("desk: window {label} failed: {e}")))
            .ok()?;
        let raw = win.hwnd().ok()?.0;
        Some((win, HWND(raw)))
    }

    /// Under the icons, above Windows' own wallpaper.
    fn put_behind_icons(h: HWND, parent: HWND, view: HWND, whole: &RECT) {
        unsafe {
            let style = GetWindowLongW(h, GWL_STYLE) as u32;
            SetWindowLongW(h, GWL_STYLE, ((style & !WS_POPUP.0) | WS_CHILD.0) as i32);
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            // The desktop of recent Windows 11 only draws layered children.
            SetWindowLongW(h, GWL_EXSTYLE, (ex | WS_EX_LAYERED.0 | WS_EX_NOACTIVATE.0) as i32);
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
            if let Err(e) = SetParent(h, Some(parent)) {
                crate::log::line(format!("desk: SetParent failed: {e}"));
            }
            let _ = SetWindowPos(h, Some(view), 0, 0, whole.right - whole.left, whole.bottom - whole.top, SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED);
        }
    }

    /// Our strip exactly over the taskbar, above it, never taking the mouse.
    fn keep_over(strip: HWND, bar: HWND, show: bool) {
        put_over(strip, bar, rect(bar), show)
    }

    /// The same for a piece of the i-th taskbar (its Start button).
    pub fn keep_at(piece: HWND, at: &RECT, i: usize, show: bool) {
        match taskbars().get(i) {
            Some(bar) => put_over(piece, *bar, *at, show),
            None => put_over(piece, HWND::default(), *at, false),
        }
    }

    fn put_over(strip: HWND, bar: HWND, r: RECT, show: bool) {
        unsafe {
            if !show {
                let _ = SetWindowPos(strip, None, -32000, -32000, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER);
                return;
            }
            let now = rect(strip);
            let moved = (now.left, now.top, now.right, now.bottom) != (r.left, r.top, r.right, r.bottom);
            // Is the bar somewhere above us?
            let mut above = false;
            let mut at = strip;
            for _ in 0..400 {
                match GetWindow(at, GW_HWNDPREV) {
                    Ok(p) if !p.is_invalid() => {
                        if p == bar {
                            above = true;
                            break;
                        }
                        at = p;
                    }
                    _ => break,
                }
            }
            if moved || above {
                let _ = SetWindowPos(strip, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        }
    }

    // ── The worker ───────────────────────────────────────────────────────────

    struct Strip {
        win: WebviewWindow,
        hwnd: HWND,
        bar: HWND,
    }

    #[derive(Default)]
    struct Active {
        desk: Option<(WebviewWindow, HWND)>,
        strips: Vec<Strip>,
        guard_asked: Option<Instant>,
        guarded: bool,
        view: Option<IFolderView2>,
        whole: RECT,
        start: Option<crate::desk_start::Running>,
    }

    impl Active {
        fn close(&mut self) {
            restore();
            if let Some(s) = self.start.take() {
                s.stop();
            }
            if let Some((w, _)) = self.desk.take() {
                let _ = w.destroy();
            }
            for s in self.strips.drain(..) {
                let _ = s.win.destroy();
            }
            ALIVE.lock().unwrap().clear();
            self.view = None;
            let mut s = SHARED.lock().unwrap();
            s.desk = DeskState::default();
            s.bars.clear();
        }
    }

    pub fn spawn(app: AppHandle) {
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            let uia: Option<IUIAutomation> = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok() };
            // Left over from a run that ended together with its guard.
            restore();
            let mut a = Active::default();
            let mut on = false;
            let mut tick = 0u32;
            let mut slow_logged = Instant::now() - Duration::from_secs(600);
            loop {
                std::thread::sleep(TICK);
                let Some(want) = WANTED.lock().unwrap().clone() else { continue };
                if want.theme == DEFAULT {
                    if on {
                        a.close();
                        on = false;
                        crate::log::line("desk: Windows' own look is back");
                    }
                    continue;
                }
                if !on {
                    on = true;
                    tick = 0;
                    crate::log::line(format!("desk: theme {} on", want.theme));
                }
                let t = Instant::now();
                step(&app, &mut a, uia.as_ref(), &want, tick);
                tick = tick.wrapping_add(1);
                let ms = t.elapsed().as_millis();
                if ms > 400 && slow_logged.elapsed() > Duration::from_secs(60) {
                    slow_logged = Instant::now();
                    crate::log::line(format!("desk: a pass took {ms} ms"));
                }
            }
        });
    }

    fn step(app: &AppHandle, a: &mut Active, uia: Option<&IUIAutomation>, want: &Wanted, tick: u32) {
        let Some((parent, view)) = icons_view() else { return };
        let (whole, mons) = monitors();

        // The scene. Explorer restarting takes our child window with it.
        let alive = a.desk.as_ref().is_some_and(|(_, h)| unsafe { IsWindow(Some(*h)) }.as_bool());
        if !alive {
            if let Some((w, _)) = a.desk.take() {
                let _ = w.destroy();
                return; // the label is free on the next pass
            }
            a.desk = build(app, DESK, "part=desk", false, false);
            a.view = None;
            a.whole = RECT::default();
        }
        let Some((_, desk)) = a.desk.as_ref().map(|(w, h)| (w, *h)) else { return };
        if a.whole != whole {
            a.whole = whole;
            put_behind_icons(desk, parent, view, &whole);
        }

        // Nothing of Windows' is hidden unless the guard is there to undo it.
        if a.view.is_none() {
            a.view = folder_view();
        }
        if tick % 4 == 0 {
            let was = a.guarded;
            a.guarded = guarded();
            if was && !a.guarded {
                crate::log::line("desk: the guard is gone, Windows' look is back until it returns");
                restore();
            }
            if !a.guarded && a.guard_asked.is_none_or(|t| t.elapsed() > Duration::from_secs(10)) {
                a.guard_asked = Some(Instant::now());
                match a.view.as_ref().map(start_guard) {
                    Some(Ok(())) => crate::log::line("desk: guard asked for"),
                    Some(Err(e)) => crate::log::line(format!("desk: the guard did not start: {e}")),
                    None => crate::log::line("desk: no desktop view, no guard"),
                }
            }
        }

        // Icons: ours drawn, Windows' own nearly transparent, except while a
        // name is being edited (its text box is part of that window).
        let list = child(Some(view), None, w!("SysListView32"));
        let editing = list.and_then(|l| child(Some(l), None, w!("Edit"))).is_some_and(|e| unsafe { IsWindowVisible(e) }.as_bool());
        if tick % 8 == 0 {
            let mut items = None;
            if want.icons {
                items = a.view.as_ref().zip(list).and_then(|(v, l)| read_icons(v, l));
                if items.is_none() {
                    a.view = None;
                }
            }
            let shown = items.is_some() && !editing && a.guarded && drawing(DESK);
            set_alpha(view, if shown { GHOST } else { 255 });
            let (icon_size, cell_w, items) = items.filter(|_| shown).unwrap_or_default();
            let covered = mons.iter().map(|m| covered(&whole, m, unsafe { GetAncestor(view, GA_ROOT) })).collect();
            let next = DeskState { theme: want.theme.clone(), widgets: want.widgets, icons: want.icons, monitors: mons, icon_size, cell_w, items, covered };
            let mut s = SHARED.lock().unwrap();
            if s.desk != next {
                s.desk = next.clone();
                drop(s);
                let _ = app.emit_to(DESK, "desk-state", next);
            }
        }

        // Taskbars.
        if !want.icons {
            if !a.strips.is_empty() {
                for s in a.strips.drain(..) {
                    let _ = s.win.destroy();
                }
                for b in taskbars() {
                    set_alpha(b, 255);
                }
            }
            if let Some(s) = a.start.take() {
                s.stop();
            }
            return;
        }
        let bars = taskbars();
        if a.strips.iter().map(|s| s.bar).collect::<Vec<_>>() != bars {
            for s in a.strips.drain(..) {
                let _ = s.win.destroy();
            }
            std::thread::sleep(Duration::from_millis(200));
            for (i, bar) in bars.iter().enumerate() {
                let Some((win, hwnd)) = build(app, &format!("deskbar-{i}"), &format!("part=bar&i={i}"), true, false) else { continue };
                let _ = win.set_ignore_cursor_events(true);
                a.strips.push(Strip { win, hwnd, bar: *bar });
            }
            SHARED.lock().unwrap().bars = vec![Default::default(); bars.len()];
        }
        if want.start != a.start.is_some() {
            match a.start.take() {
                Some(s) => s.stop(),
                None => {
                    a.start = build(app, crate::desk_start::LABEL, "part=start", true, true).and_then(|(w, h)| crate::desk_start::Running::start(app, w, h));
                }
            }
        }
        let mut places = Vec::new();
        for (i, s) in a.strips.iter().enumerate() {
            // Without the guard, or with a page that stopped, the real bar shows.
            let ready = a.guarded && drawing(s.win.label());
            if !ready {
                set_alpha(s.bar, 255);
            }
            let show = bar_visible(s.bar);
            keep_over(s.hwnd, s.bar, show && ready);
            let b = rect(s.bar);
            let start = SHARED.lock().unwrap().bars.get(i).and_then(|x| x.0.buttons.iter().find(|b| b.kind == "start").map(|b| b.rect.clone())).unwrap_or_default();
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            unsafe {
                let _ = GetMonitorInfoW(MonitorFromWindow(s.bar, MONITOR_DEFAULTTONEAREST), &mut mi);
            }
            places.push(crate::desk_start::Place {
                start: RECT { left: b.left + start.x, top: b.top + start.y, right: b.left + start.x + start.w, bottom: b.top + start.y + start.h },
                bar: b,
                monitor: mi.rcMonitor,
                show: show && ready,
            });
            if !show {
                continue;
            }
            let r = rect(s.bar);
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let mut p = POINT::default();
            let over = unsafe { GetCursorPos(&mut p) }.is_ok() && p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
            let at = if over { p.x - r.left } else { -1 };
            let _ = app.emit_to(s.win.label(), "desk-hover", at);
            // Its picture: often under the mouse, else about once a second.
            if tick % if over { 3 } else { 7 } != 0 {
                continue;
            }
            let img = capture(s.bar, w, h);
            let stamp = hash(&img);
            let old = SHARED.lock().unwrap().bars.get(i).map(|b| b.0.clone()).unwrap_or_default();
            if old.stamp == stamp && !img.is_empty() && !old.buttons.is_empty() {
                if ready {
                    set_alpha(s.bar, GHOST);
                }
                continue;
            }
            let Some(buttons) = uia.and_then(|u| read_buttons(u, s.bar)).filter(|b| !b.is_empty()) else {
                // Without the buttons there is nothing to draw: leave the real one.
                set_alpha(s.bar, 255);
                continue;
            };
            let state = BarState { theme: want.theme.clone(), x: r.left - whole.left, y: r.top - whole.top, w, h, buttons, stamp };
            if let Some(slot) = SHARED.lock().unwrap().bars.get_mut(i) {
                *slot = (state.clone(), img);
            }
            let _ = app.emit_to(s.win.label(), "desk-bar", state);
            if ready {
                set_alpha(s.bar, GHOST);
            }
        }
        if let Some(s) = &a.start {
            s.place(places, a.guarded && drawing(crate::desk_start::LABEL));
        }
    }

    // Kept for the page: which labels are ours.
    #[allow(dead_code)]
    pub fn is_ours(app: &AppHandle, label: &str) -> bool {
        (label == DESK || label.starts_with("deskbar-")) && app.get_webview_window(label).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_theme_is_windows_as_it_is() {
        assert_eq!(known("pixel"), "pixel");
        assert_eq!(known("jarvis"), "jarvis");
        assert_eq!(known("orbita"), "orbita");
        assert_eq!(known("glass"), "glass");
        assert_eq!(known("sumi"), "sumi");
        assert_eq!(known("bordo"), "bordo");
        assert_eq!(known(""), DEFAULT);
        assert_eq!(known("<script>"), DEFAULT);
    }
}
