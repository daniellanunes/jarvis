//! The Start menu of the themed desktop, Windows only.
//!
//! Windows' own menu cannot be restyled, so while a theme is on ours opens in
//! its place, and only ours is drawn: Windows' is untouched and one click away
//! ("Menu do Windows"). How the two ways of opening it reach us:
//!   * the Start button: a nearly transparent window of ours over it;
//!   * the Windows key: a keyboard hook that only looks at that key. It blocks
//!     nothing. When the key goes down it adds a tap of an unassigned key, which
//!     is how Windows itself decides that the menu should not open; every
//!     Win+letter shortcut goes on working.
//! Both exist only while a theme is on, and both vanish with this process.

use serde::Serialize;

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// What the page sends back to open it, and the key of its picture.
    pub id: String,
    pub name: String,
    /// When a recent file was last opened (ms since 1970).
    pub at: u64,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Menu {
    pub pins: Vec<Entry>,
    pub recent: Vec<Entry>,
    pub apps: Vec<Entry>,
    pub user: String,
}

/// Where the menu opened, pixels from its monitor's corner.
#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub open: bool,
    pub x: i32,
    pub y: i32,
    pub mon_w: i32,
    pub mon_h: i32,
}

pub const LABEL: &str = "deskstart";

/// Manuals, web links and the like, which Windows lists beside the programs.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_program(parsing: &str) -> bool {
    let p = parsing.to_lowercase();
    !p.starts_with("http:") && !p.starts_with("https:") && ![".html", ".htm", ".pdf", ".chm", ".txt", ".url", ".rtf"].iter().any(|e| p.ends_with(e))
}

/// What a page may ask to open → what Explorer is told. Only ids of the menu.
#[cfg_attr(not(windows), allow(dead_code))]
fn target(menu: &Menu, id: &str) -> Option<String> {
    if !menu.pins.iter().chain(&menu.recent).chain(&menu.apps).any(|e| e.id == id) {
        return None;
    }
    match id.split_once(':') {
        Some(("app", p)) => Some(format!("shell:AppsFolder\\{p}")),
        Some(("file", p)) => Some(p.to_string()),
        _ => None,
    }
}

/// The pins of Export-StartLayout → ids.
#[cfg_attr(not(windows), allow(dead_code))]
fn pins_of(layout: &str, env: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let v: serde_json::Value = serde_json::from_str(layout.trim_start_matches('\u{feff}')).unwrap_or_default();
    let list = v["pinnedList"].as_array().cloned().unwrap_or_default();
    list.iter()
        .filter_map(|p| {
            if let Some(a) = p["packagedAppId"].as_str().or(p["desktopAppId"].as_str()) {
                return Some(format!("app:{a}"));
            }
            let link = p["desktopAppLink"].as_str()?;
            let (name, rest) = link.strip_prefix('%').and_then(|l| l.split_once('%')).unwrap_or(("", link));
            let base = if name.is_empty() { String::new() } else { env(name)? };
            Some(format!("file:{base}{rest}"))
        })
        .collect()
}

#[tauri::command]
pub fn desk_start_menu() -> Menu {
    #[cfg(windows)]
    return win::MENU.lock().unwrap().clone();
    #[cfg(not(windows))]
    Menu::default()
}

/// The account's picture, as Windows keeps it (empty when there is none).
#[tauri::command]
pub fn desk_start_photo() -> tauri::ipc::Response {
    #[cfg(windows)]
    let bytes = win::photo().unwrap_or_default();
    #[cfg(not(windows))]
    let bytes: Vec<u8> = Vec::new();
    tauri::ipc::Response::new(bytes)
}

/// Everything the page can ask for: open, find, power, windows, close.
#[tauri::command]
pub fn desk_start_do(window: tauri::WebviewWindow, what: String, arg: String) {
    if window.label() != LABEL {
        return;
    }
    #[cfg(windows)]
    win::ask(&what, arg);
    #[cfg(not(windows))]
    let _ = (what, arg);
}

#[cfg(windows)]
pub use win::{Place, Running};

#[cfg(windows)]
mod win {
    use super::*;
    use crate::desk_theme::win::{child_shell, image_of, remember};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
    use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
    use windows::core::{w, Interface, BSTR, HSTRING, PCWSTR};
    use windows::Win32::Foundation::*;
    use windows::Win32::System::Com::*;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::Shell::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    pub static MENU: std::sync::LazyLock<Mutex<Menu>> = std::sync::LazyLock::new(Default::default);
    static PLACES: Mutex<Vec<Place>> = Mutex::new(Vec::new());
    static ASK: Mutex<Option<Sender<Msg>>> = Mutex::new(None);
    /// Ours may open: a theme is on, its page draws and the taskbar is in sight
    /// (not under a game). Otherwise Windows' own menu opens as always.
    static READY: AtomicBool = AtomicBool::new(false);

    /// One taskbar, in screen pixels.
    #[derive(Clone, Default)]
    pub struct Place {
        pub start: RECT,
        pub bar: RECT,
        pub monitor: RECT,
        pub show: bool,
    }

    enum Msg {
        Toggle(usize),
        QuickLinks,
        Do(String, String),
        Quit,
    }

    fn tell(m: Msg) {
        if let Some(tx) = ASK.lock().unwrap().as_ref() {
            let _ = tx.send(m);
        }
    }

    pub fn ask(what: &str, arg: String) {
        tell(Msg::Do(what.into(), arg));
    }

    // ── Keys ─────────────────────────────────────────────────────────────────

    /// Marks the keys we press, so that the hook ignores them.
    const OURS: usize = 0x4A41_5256;
    /// Assigned to nothing.
    const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

    fn press(keys: &[VIRTUAL_KEY]) {
        let one = |vk: &VIRTUAL_KEY, up: bool| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: *vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, time: 0, dwExtraInfo: OURS } },
        };
        let all: Vec<INPUT> = keys.iter().map(|k| one(k, false)).chain(keys.iter().rev().map(|k| one(k, true))).collect();
        unsafe {
            SendInput(&all, std::mem::size_of::<INPUT>() as i32);
        }
    }

    static DOWN: AtomicBool = AtomicBool::new(false);
    static ALONE: AtomicBool = AtomicBool::new(false);
    static LAST: AtomicU32 = AtomicU32::new(0);

    unsafe extern "system" fn keys(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
            if k.dwExtraInfo != OURS {
                let down = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                if [VK_LWIN.0 as u32, VK_RWIN.0 as u32].contains(&k.vkCode) {
                    if down {
                        // A held key repeats; one whose release was never seen
                        // (Win+L) does not count as held for ever.
                        let fresh = !DOWN.swap(true, SeqCst) || k.time.wrapping_sub(LAST.load(SeqCst)) > 1500;
                        LAST.store(k.time, SeqCst);
                        if fresh {
                            let held = [VK_CONTROL, VK_SHIFT, VK_MENU].iter().any(|m| GetAsyncKeyState(m.0 as i32) < 0);
                            let mine = READY.load(SeqCst) && !held;
                            ALONE.store(mine, SeqCst);
                            if mine {
                                // After this one has gone through.
                                let _ = PostThreadMessageW(GetCurrentThreadId(), WM_APP, WPARAM(0), LPARAM(0));
                            }
                        }
                    } else if DOWN.swap(false, SeqCst) && ALONE.swap(false, SeqCst) {
                        tell(Msg::Toggle(0));
                    }
                } else if down {
                    ALONE.store(false, SeqCst);
                }
            }
        }
        CallNextHookEx(None, code, wp, lp)
    }

    // ── The Start button ─────────────────────────────────────────────────────

    unsafe extern "system" fn button(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_LBUTTONUP => tell(Msg::Toggle(GetWindowLongPtrW(h, GWLP_USERDATA) as usize)),
            WM_RBUTTONUP => tell(Msg::QuickLinks),
            _ => return DefWindowProcW(h, msg, wp, lp),
        }
        LRESULT(0)
    }

    const BUTTONS: usize = 6;

    /// The thread of the hook and the buttons: does nothing else, so that no
    /// key ever waits for us.
    fn listen(ready: Sender<(u32, Vec<isize>)>) {
        unsafe {
            let class = w!("JarvisDeskStart");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(button), lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() });
            let buttons: Vec<HWND> = (0..BUTTONS)
                .filter_map(|i| {
                    let h = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, class, PCWSTR::null(), WS_POPUP, -32000, -32000, 1, 1, None, None, None, None).ok()?;
                    SetWindowLongPtrW(h, GWLP_USERDATA, i as isize);
                    let _ = SetLayeredWindowAttributes(h, COLORREF(0), 1, LWA_ALPHA);
                    let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                    Some(h)
                })
                .collect();
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keys), None, 0);
            if let Err(e) = &hook {
                crate::log::line(format!("desk: no Windows key for the Start menu: {e}"));
            }
            let _ = ready.send((GetCurrentThreadId(), buttons.iter().map(|h| h.0 as isize).collect()));
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).0 > 0 {
                if m.hwnd.is_invalid() && m.message == WM_APP {
                    press(&[NOTHING]);
                }
                DispatchMessageW(&m);
            }
            if let Ok(h) = hook {
                let _ = UnhookWindowsHookEx(h);
            }
            for b in buttons {
                let _ = DestroyWindow(b);
            }
        }
    }

    // ── What is in it ────────────────────────────────────────────────────────

    fn text(item: &IShellItem, kind: SIGDN) -> String {
        unsafe {
            item.GetDisplayName(kind)
                .map(|p| {
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0 as *const _));
                    s
                })
                .unwrap_or_default()
        }
    }

    fn entry(id: String) -> Option<Entry> {
        let path = match id.split_once(':')? {
            ("app", p) => format!("shell:AppsFolder\\{p}"),
            (_, p) => p.to_string(),
        };
        let item: IShellItem = unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None) }.ok()?;
        remember(&id, || image_of(&item));
        let name = text(&item, SIGDN_NORMALDISPLAY);
        Some(Entry { name: name.strip_suffix(".lnk").unwrap_or(&name).to_string(), id, at: 0 }).filter(|e| !e.name.is_empty())
    }

    fn apps() -> Vec<Entry> {
        let mut out = Vec::new();
        unsafe {
            let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(w!("shell:AppsFolder"), None) else { return out };
            let Ok(all) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return out };
            loop {
                let mut one = [None];
                let mut n = 0u32;
                if all.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                    break;
                }
                let Some(item) = one[0].take() else { break };
                let parsing = text(&item, SIGDN_PARENTRELATIVEPARSING);
                let name = text(&item, SIGDN_NORMALDISPLAY);
                if name.is_empty() || !is_program(&parsing) {
                    continue;
                }
                let id = format!("app:{parsing}");
                remember(&id, || image_of(&item));
                out.push(Entry { id, name, at: 0 });
            }
        }
        out.sort_by_key(|e| e.name.to_lowercase());
        out
    }

    /// Windows' own list of pins, asked of Windows' own command.
    fn pins() -> Vec<Entry> {
        use std::os::windows::process::CommandExt;
        let file = std::env::temp_dir().join(format!("jarvis-start-{}.json", std::process::id()));
        let _ = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", "Export-StartLayout -Path $env:JARVIS_START"])
            .env("JARVIS_START", &file)
            .creation_flags(0x0800_0000) // no window
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        let layout = std::fs::read_to_string(&file).unwrap_or_default();
        let _ = std::fs::remove_file(&file);
        pins_of(&layout, |v| std::env::var(v).ok()).into_iter().filter_map(entry).collect()
    }

    /// Changes when the user pins or unpins something.
    fn pins_stamp() -> Option<std::time::SystemTime> {
        let base = std::env::var("LOCALAPPDATA").ok()?;
        std::fs::metadata(format!("{base}\\Packages\\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\\LocalState\\start2.bin")).ok()?.modified().ok()
    }

    /// The last files opened, unless the user turned that off in Windows.
    fn recent() -> Vec<Entry> {
        use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
        let mut on = 1u32;
        let mut size = 4u32;
        unsafe {
            let _ = RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced"), w!("Start_TrackDocs"), RRF_RT_REG_DWORD, None, Some(&mut on as *mut u32 as *mut _), Some(&mut size));
        }
        let Some(dir) = std::env::var("APPDATA").ok().filter(|_| on != 0) else { return Vec::new() };
        let mut all: Vec<(u64, std::path::PathBuf)> = std::fs::read_dir(format!("{dir}\\Microsoft\\Windows\\Recent"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|f| f.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
            .filter_map(|f| {
                let at = f.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
                Some((at.as_millis() as u64, f.path()))
            })
            .collect();
        all.sort_by(|a, b| b.0.cmp(&a.0));
        // Files only, and only those still there; none of a network drive,
        // which could take seconds to answer.
        all.into_iter()
            .take(60)
            .filter(|(_, p)| link_target(p).is_some_and(|t| !t.starts_with("\\\\") && std::path::Path::new(&t).is_file()))
            .take(6)
            .filter_map(|(at, p)| entry(format!("file:{}", p.display())).map(|e| Entry { at, ..e }))
            .collect()
    }

    fn link_target(link: &std::path::Path) -> Option<String> {
        unsafe {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(link.as_os_str()), STGM_READ).ok()?;
            let mut buf = [0u16; 1024];
            l.GetPath(&mut buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).ok()?;
            let n = buf.iter().position(|c| *c == 0)?;
            Some(String::from_utf16_lossy(&buf[..n])).filter(|s| !s.is_empty())
        }
    }

    fn registry(key: &str, value: PCWSTR) -> Option<String> {
        use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
        let mut buf = [0u16; 520];
        let mut size = 1040u32;
        unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &HSTRING::from(key), value, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size)) }.ok().ok()?;
        let n = buf.iter().position(|c| *c == 0)?;
        Some(String::from_utf16_lossy(&buf[..n])).filter(|s| !s.trim().is_empty())
    }

    pub fn photo() -> Option<Vec<u8>> {
        let sid = crate::platform::current_user_sid()?;
        std::fs::read(registry(&format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\AccountPicture\\Users\\{sid}"), w!("Image96"))?).ok()
    }

    /// The name on Windows' own menu: the online account's, when it is ours.
    fn user_name() -> String {
        const LOGON: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Authentication\\LogonUI";
        let ours = registry(LOGON, w!("LastLoggedOnUserSID")).is_some_and(|s| Some(s) == crate::platform::current_user_sid());
        let shown = if ours { registry(LOGON, w!("LastLoggedOnDisplayName")) } else { None };
        shown.or_else(crate::platform::user_full_name).or_else(|| std::env::var("USERNAME").ok()).unwrap_or_default()
    }

    // ── The menu ─────────────────────────────────────────────────────────────

    /// Opened by Explorer: with the user's own rights, not ours, and not ended
    /// together with us.
    fn launch(what: &str) {
        let done = child_shell().and_then(|shell| unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            shell.ShellExecute(&BSTR::from(what), &VARIANT::default(), &VARIANT::default(), &VARIANT::default(), &VARIANT::from(1i32)).ok()
        });
        if done.is_none() {
            // Never the name: it may be one of the user's files.
            crate::log::line("desk: the Start menu could not open an item");
        }
    }

    fn power(what: &str) {
        use std::os::windows::process::CommandExt;
        let run = |exe: &str, args: &[&str]| {
            let _ = std::process::Command::new(exe).args(args).creation_flags(0x0800_0000).spawn();
        };
        // No /f: programs with unsaved work may still ask.
        match what {
            "lock" => run("rundll32.exe", &["user32.dll,LockWorkStation"]),
            "sleep" => unsafe {
                let _ = windows::Win32::System::Power::SetSuspendState(false, false, false);
            },
            "signout" => run("shutdown.exe", &["/l"]),
            "restart" => run("shutdown.exe", &["/r", "/t", "0"]),
            "shutdown" => run("shutdown.exe", &["/s", "/hybrid", "/t", "0"]),
            _ => {}
        }
    }

    const SIZE: (f64, f64) = (704.0, 784.0);

    struct Window {
        app: AppHandle,
        hwnd: HWND,
        open: Option<Instant>,
        before: HWND,
    }

    impl Window {
        fn show(&mut self, i: usize) {
            let Some(p) = PLACES.lock().unwrap().get(i).cloned() else { return };
            let m = p.monitor;
            let k = self
                .app
                .available_monitors()
                .unwrap_or_default()
                .iter()
                .find(|x| x.position().x == m.left && x.position().y == m.top)
                .map_or(1.0, |x| x.scale_factor());
            let w = (SIZE.0 * k) as i32;
            let h = ((SIZE.1 * k) as i32).min(p.bar.top - m.top);
            // As Windows does: centred, or in the corner when the button is there.
            let x = if p.start.left - m.left < (80.0 * k) as i32 { m.left } else { m.left + (m.right - m.left - w) / 2 };
            let y = p.bar.top - h;
            let _ = self.app.emit_to(LABEL, "desk-start", Shown { open: true, x: x - m.left, y: y - m.top, mon_w: m.right - m.left, mon_h: m.bottom - m.top });
            unsafe {
                self.before = GetForegroundWindow();
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                // Windows lets the one that made the last input come forward.
                press(&[NOTHING]);
                if !SetForegroundWindow(self.hwnd).as_bool() || GetForegroundWindow() != self.hwnd {
                    std::thread::sleep(Duration::from_millis(30));
                    let _ = SetForegroundWindow(self.hwnd);
                }
            }
            if let Some(w) = self.app.get_webview_window(LABEL) {
                let _ = w.set_focus();
            }
            self.open = Some(Instant::now());
        }

        /// `back`: the window the user was in gets the keyboard again.
        fn hide(&mut self, back: bool) {
            if self.open.take().is_none() {
                return;
            }
            unsafe {
                let _ = SetWindowPos(self.hwnd, None, -32000, -32000, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER);
                if back && GetForegroundWindow() == self.hwnd {
                    let _ = SetForegroundWindow(self.before);
                }
            }
            let _ = self.app.emit_to(LABEL, "desk-start", Shown::default());
        }
    }

    fn publish(app: &AppHandle, change: impl FnOnce(&mut Menu)) {
        let mut m = MENU.lock().unwrap();
        let old = m.clone();
        change(&mut m);
        if *m != old {
            drop(m);
            let _ = app.emit_to(LABEL, "desk-start-menu", ());
        }
    }

    fn run(app: AppHandle, hwnd: isize, inbox: std::sync::mpsc::Receiver<Msg>) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let mut w = Window { app: app.clone(), hwnd: HWND(hwnd as *mut _), open: None, before: HWND::default() };
        let t = Instant::now();
        let mut stamp = pins_stamp();
        let first = Menu { recent: recent(), pins: pins(), apps: apps(), user: user_name() };
        crate::log::line(format!("desk: Start menu ready: {} programs, {} pins, {} ms", first.apps.len(), first.pins.len(), t.elapsed().as_millis()));
        publish(&app, |m| *m = first);
        loop {
            let wait = Duration::from_millis(if w.open.is_some() { 80 } else { 1000 });
            match inbox.recv_timeout(wait) {
                Ok(Msg::Toggle(i)) => {
                    if w.open.is_some() {
                        w.hide(true);
                    } else {
                        w.show(i);
                        let files = recent();
                        publish(&app, |m| m.recent = files);
                    }
                }
                Ok(Msg::QuickLinks) => {
                    w.hide(true);
                    press(&[VK_LWIN, VIRTUAL_KEY(b'X' as u16)]);
                }
                Ok(Msg::Do(what, arg)) => {
                    w.hide(true);
                    match what.as_str() {
                        "open" => {
                            let to = target(&MENU.lock().unwrap(), &arg);
                            if let Some(to) = to {
                                launch(&to);
                            }
                        }
                        "find" => launch(&format!("search-ms:query={}", crate::desk_start::encode(&arg))),
                        "windows" => press(&[VK_CONTROL, VK_ESCAPE]),
                        "power" => power(&arg),
                        _ => {}
                    }
                    // Installed, removed or pinned meanwhile: seen next time.
                    let list = apps();
                    publish(&app, |m| m.apps = list);
                    if pins_stamp() != stamp {
                        stamp = pins_stamp();
                        let list = pins();
                        publish(&app, |m| m.pins = list);
                    }
                }
                Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    // A click anywhere else closes it.
                    if w.open.is_some_and(|t| t.elapsed() > Duration::from_millis(500)) && unsafe { GetForegroundWindow() } != w.hwnd {
                        w.hide(false);
                    }
                }
            }
        }
        unsafe { CoUninitialize() };
    }

    pub struct Running {
        win: WebviewWindow,
        thread: u32,
        buttons: Vec<isize>,
    }

    impl Running {
        pub fn start(app: &AppHandle, win: WebviewWindow, hwnd: HWND) -> Option<Self> {
            let (tx, rx) = channel();
            *ASK.lock().unwrap() = Some(tx);
            let (app, raw) = (app.clone(), hwnd.0 as isize);
            std::thread::spawn(move || run(app, raw, rx));
            let (ready, got) = channel();
            std::thread::spawn(move || listen(ready));
            let (thread, buttons) = got.recv_timeout(Duration::from_secs(5)).ok()?;
            Some(Running { win, thread, buttons })
        }

        /// Follows the taskbars; `ready` is false while Windows' own should open.
        pub fn place(&self, places: Vec<Place>, ready: bool) {
            for (i, b) in self.buttons.iter().enumerate() {
                let p = places.get(i);
                let on = ready && p.is_some_and(|p| p.show && p.start.right > p.start.left);
                let at = p.map(|p| p.start).unwrap_or_default();
                crate::desk_theme::win::keep_at(HWND(*b as *mut _), &at, i, on);
            }
            READY.store(ready && places.first().is_some_and(|p| p.show), SeqCst);
            *PLACES.lock().unwrap() = places;
        }

        pub fn stop(self) {
            READY.store(false, SeqCst);
            tell(Msg::Quit);
            *ASK.lock().unwrap() = None;
            unsafe {
                let _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0));
            }
            let _ = self.win.destroy();
        }
    }
}

/// For a URL: everything but letters and digits, by its bytes.
#[cfg_attr(not(windows), allow(dead_code))]
fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_pins_become_ids() {
        let layout = r#"{"pinnedList":[{"desktopAppLink":"%APPDATA%\\Menu\\File Explorer.lnk"},{"packagedAppId":"a.b!c"},{"desktopAppLink":"%NADA%\\x.lnk"},{"secondaryTile":{}}]}"#;
        let env = |v: &str| (v == "APPDATA").then(|| "C:\\Roaming".to_string());
        assert_eq!(pins_of(layout, env), ["file:C:\\Roaming\\Menu\\File Explorer.lnk", "app:a.b!c"]);
        assert!(pins_of("", env).is_empty());
    }

    #[test]
    fn only_what_the_menu_shows_can_be_opened() {
        let e = |id: &str| Entry { id: id.into(), name: "x".into(), at: 0 };
        let menu = Menu { apps: vec![e("app:Chrome")], recent: vec![e("file:C:\\a.lnk")], ..Default::default() };
        assert_eq!(target(&menu, "app:Chrome").as_deref(), Some("shell:AppsFolder\\Chrome"));
        assert_eq!(target(&menu, "file:C:\\a.lnk").as_deref(), Some("C:\\a.lnk"));
        assert_eq!(target(&menu, "file:C:\\Windows\\System32\\cmd.exe"), None);
    }

    #[test]
    fn manuals_are_not_programs() {
        assert!(is_program("Chrome") && is_program("C:\\x\\python.exe"));
        assert!(!is_program("C:\\Doc\\index.html") && !is_program("https://x.com"));
    }

    #[test]
    fn a_search_cannot_add_parameters() {
        assert_eq!(encode("a&b ç"), "a%26b%20%C3%A7");
    }
}
