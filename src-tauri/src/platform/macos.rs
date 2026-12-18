// macOS: AppKit for the island window, CoreGraphics for the cursor,
// ~/Library for files.
//
// The island works the way it does on Windows: a borderless, always-on-top,
// transparent window placed at the top of the display (over the notch on a
// MacBook), and a cursor poll that flips `ignoresMouseEvents` so every click
// outside the island shape reaches whatever is underneath. AppKit delivers
// file drags to registered destinations whatever `ignoresMouseEvents` says, so
// the drop zone needs no special care.
//
// Only plain C (CoreGraphics, libproc) and a handful of Objective-C messages
// are used, through the `objc2` that Tauri already brings: nothing new to
// download or link.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use tauri::{AppHandle, WebviewWindow};

use super::{home_dir, LocalTime};
use crate::session_window::{self, Proc};

/// File name of the Claude Code relay.
pub const HOOK_EXE: &str = "openjarvis-hook";

/// Environment variable holding the home directory.
pub const HOME_VAR: &str = "HOME";

// ── Files ─────────────────────────────────────────────────────────────────────

/// ~/Library/Application Support/OpenJarvis — preferences.
pub fn config_dir() -> PathBuf {
    home_dir().join("Library/Application Support/OpenJarvis")
}

/// ~/Library/Application Support/OpenJarvis/local — where openjarvis-hook, the
/// inbox and the log live. A stable path outside the .app bundle: the bundle
/// may be moved, replaced by an update or run from a read-only disk image.
pub fn local_dir() -> PathBuf {
    config_dir().join("local")
}

/// Where a saved image goes, best first: ~/Pictures, ~/Downloads, home.
pub fn picture_dirs() -> Vec<PathBuf> {
    let home = home_dir();
    vec![home.join("Pictures"), home.join("Downloads"), home]
}

/// Nothing to set up before the webview starts.
/// An app opened from Finder gets only /usr/bin:/bin:/usr/sbin:/sbin. The AI
/// CLIs the Jarvis runs (claude, agy, gemini, codex) and what they start in
/// turn (node, git…) live in ~/.local/bin, Homebrew, npm, nvm: those folders
/// are added after the inherited ones. Called first thing in run(), before
/// any thread starts.
pub fn prepare_environment() {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    for d in extra_path_dirs() {
        if d.is_dir() && !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    if let Ok(joined) = std::env::join_paths(dirs) {
        std::env::set_var("PATH", joined);
    }
}

pub fn local_time() -> LocalTime {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        libc::localtime_r(&now, &mut tm);
    }
    LocalTime {
        year: (tm.tm_year + 1900) as u32,
        month: (tm.tm_mon + 1) as u32,
        day: tm.tm_mday as u32,
        hour: tm.tm_hour as u32,
        minute: tm.tm_min as u32,
        second: tm.tm_sec as u32,
    }
}

/// Creates `dir` and closes it to other users (0700), like on Linux.
pub fn ensure_private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

/// True when `dir` is a real directory (not a symlink), owned by us, with no
/// access for group or others.
fn is_private_dir(dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(dir)
        .map(|m| {
            m.file_type().is_dir() && m.uid() == unsafe { libc::getuid() } && m.mode() & 0o077 == 0
        })
        .unwrap_or(false)
}

/// Where openjarvis-hook finds us: `~/Library/Application Support/OpenJarvis/run/openjarvis.sock`.
/// macOS has no `$XDG_RUNTIME_DIR`, so the app makes its own private directory
/// (0700) and refuses to serve from one that is not ours and closed to others.
/// Must match `socket_path()` in hook/src/unix.rs exactly.
pub fn relay_socket_path() -> Option<PathBuf> {
    let dir = config_dir().join("run");
    let _ = ensure_private_dir(&config_dir());
    let _ = ensure_private_dir(&dir);
    is_private_dir(&dir).then(|| dir.join("openjarvis.sock"))
}

// ── Who we are ────────────────────────────────────────────────────────────────

/// The account's full name ("Louis Raille"): the passwd GECOS field, which
/// macOS fills from the account's Full Name.
pub fn user_full_name() -> Option<String> {
    unsafe {
        let mut pwd: libc::passwd = std::mem::zeroed();
        let mut result: *mut libc::passwd = std::ptr::null_mut();
        let mut buf = vec![0 as libc::c_char; 16 * 1024];
        let rc = libc::getpwuid_r(libc::getuid(), &mut pwd, buf.as_mut_ptr(), buf.len(), &mut result);
        if rc != 0 || result.is_null() || pwd.pw_gecos.is_null() {
            return None;
        }
        let gecos = std::ffi::CStr::from_ptr(pwd.pw_gecos).to_string_lossy().into_owned();
        let name = gecos.split(',').next().unwrap_or("").trim().to_string();
        (!name.is_empty()).then_some(name)
    }
}

// ── Processes ─────────────────────────────────────────────────────────────────

/// Nothing to hide: a spawned process only gets a terminal if it asks for one.
pub fn no_console(cmd: &mut Command) -> &mut Command {
    cmd
}

pub fn open_url(url: &str) {
    let _ = Command::new("/usr/bin/open").arg(url).spawn();
}

pub fn reveal_folder(path: &str) {
    let _ = Command::new("/usr/bin/open").arg(path).spawn();
}

/// The folders an app started from Finder or at login is missing from $PATH:
/// launchd hands GUI apps only /usr/bin:/bin:/usr/sbin:/sbin, so Homebrew,
/// npm's global prefix and the like have to be looked at by hand.
fn extra_path_dirs() -> Vec<PathBuf> {
    let home = home_dir();
    let mut dirs = vec![
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        home.join(".local/bin"),
        home.join(".npm-global/bin"),
        home.join(".volta/bin"),
        home.join(".bun/bin"),
        home.join("Library/pnpm"),
        home.join(".cargo/bin"),
    ];
    let nvm = home.join(".nvm/versions/node");
    if let Ok(entries) = std::fs::read_dir(&nvm) {
        let mut versions: Vec<String> =
            entries.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect();
        versions.sort_by(|a, b| crate::codex_plan::compare_versions(b, a));
        dirs.extend(versions.iter().map(|v| nvm.join(v).join("bin")));
    }
    dirs
}

fn is_executable(p: &Path) -> bool {
    std::fs::metadata(p)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// Our own `which`: the first executable file named `stem` on $PATH, then in
/// the usual install folders a Finder launch leaves out of it.
pub fn find_on_path(stem: &str) -> Option<PathBuf> {
    let from_path: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|dirs| std::env::split_paths(&dirs).collect())
        .unwrap_or_default();
    from_path
        .into_iter()
        .chain(extra_path_dirs())
        .map(|dir| dir.join(stem))
        .find(|p| is_executable(p))
}

/// Where the Codex CLI may be, best first.
pub fn codex_candidates() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = find_on_path("codex").into_iter().collect();
    out.extend(extra_path_dirs().into_iter().map(|d| d.join("codex")));
    out.retain(|p| is_executable(p));
    out.dedup();
    out
}

/// The Claude desktop app: brought forward when it runs, started otherwise.
pub fn open_claude_desktop() -> bool {
    Command::new("/usr/bin/open")
        .args(["-b", "com.anthropic.claudefordesktop"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

// ── Cursor ────────────────────────────────────────────────────────────────────

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventCreate(source: *const std::ffi::c_void) -> *mut std::ffi::c_void;
    fn CGEventGetLocation(event: *const std::ffi::c_void) -> CGPoint;
    fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
    fn CGGetDisplaysWithPoint(point: CGPoint, max: u32, displays: *mut u32, count: *mut u32) -> i32;
    fn CGMainDisplayID() -> u32;
    fn CGDisplayCopyDisplayMode(display: u32) -> *mut std::ffi::c_void;
    fn CGDisplayModeGetWidth(mode: *const std::ffi::c_void) -> usize;
    fn CGDisplayModeGetPixelWidth(mode: *const std::ffi::c_void) -> usize;
    fn CGDisplayModeRelease(mode: *mut std::ffi::c_void);
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: *const std::ffi::c_void);
}

/// kCGEventSourceStateCombinedSessionState
const COMBINED_SESSION_STATE: i32 = 0;
/// kCGMouseButtonLeft
const MOUSE_BUTTON_LEFT: u32 = 0;

/// The 120 Hz poll reads the cursor and flips click-through from it, as on
/// Windows.
pub const CURSOR_POLL: bool = true;

/// Backing scale of the display under `p` (points): 2.0 on a Retina screen.
fn scale_at(p: CGPoint) -> f64 {
    unsafe {
        let mut display = 0u32;
        let mut count = 0u32;
        if CGGetDisplaysWithPoint(p, 1, &mut display, &mut count) != 0 || count == 0 {
            display = CGMainDisplayID();
        }
        let mode = CGDisplayCopyDisplayMode(display);
        if mode.is_null() {
            return 1.0;
        }
        let points = CGDisplayModeGetWidth(mode) as f64;
        let pixels = CGDisplayModeGetPixelWidth(mode) as f64;
        CGDisplayModeRelease(mode);
        if points > 0.0 && pixels > 0.0 {
            pixels / points
        } else {
            1.0
        }
    }
}

/// Cursor position in physical pixels, top-left origin, like tao reports
/// window positions (logical points times the backing scale).
pub fn cursor_physical() -> Option<(f64, f64)> {
    unsafe {
        let event = CGEventCreate(std::ptr::null());
        if event.is_null() {
            return None;
        }
        let p = CGEventGetLocation(event);
        CFRelease(event);
        let scale = scale_at(p);
        Some((p.x * scale, p.y * scale))
    }
}

/// True while the left mouse button is held.
pub fn left_button_down() -> bool {
    unsafe { CGEventSourceButtonState(COMBINED_SESSION_STATE, MOUSE_BUTTON_LEFT) }
}

// ── Island window ─────────────────────────────────────────────────────────────

/// NSWindowCollectionBehavior: on every Space, stays put during Mission
/// Control, allowed next to a fullscreen app, left out of Cmd-Tab cycling.
const BEHAVIOR_CAN_JOIN_ALL_SPACES: usize = 1 << 0;
const BEHAVIOR_STATIONARY: usize = 1 << 4;
const BEHAVIOR_IGNORES_CYCLE: usize = 1 << 6;
const BEHAVIOR_FULLSCREEN_AUXILIARY: usize = 1 << 8;

/// NSStatusWindowLevel (25): above the menu bar, so the island can sit in the
/// notch, below screen savers and system alerts.
const STATUS_WINDOW_LEVEL: isize = 25;
/// NSFloatingWindowLevel (3): above ordinary windows, below the menu bar.
const FLOATING_WINDOW_LEVEL: isize = 3;

fn ns_window(win: &WebviewWindow) -> Option<*mut AnyObject> {
    let ptr = win.ns_window().ok()? as *mut AnyObject;
    (!ptr.is_null()).then_some(ptr)
}

/// Runs `f` with the window's NSWindow on the main thread (AppKit insists).
fn with_ns_window(win: &WebviewWindow, f: impl FnOnce(&AnyObject) + Send + 'static) {
    let w = win.clone();
    let _ = win.run_on_main_thread(move || {
        if let Some(ptr) = ns_window(&w) {
            f(unsafe { &*ptr });
        }
    });
}

fn float_everywhere(ns: &AnyObject, level: isize) {
    unsafe {
        let behavior = BEHAVIOR_CAN_JOIN_ALL_SPACES
            | BEHAVIOR_STATIONARY
            | BEHAVIOR_IGNORES_CYCLE
            | BEHAVIOR_FULLSCREEN_AUXILIARY;
        let _: () = msg_send![ns, setCollectionBehavior: behavior];
        let _: () = msg_send![ns, setLevel: level];
        let _: () = msg_send![ns, setHidesOnDeactivate: false];
        let _: () = msg_send![ns, setHasShadow: false];
        // Keep the window where we put it, even over the menu bar.
        let _: () = msg_send![ns, setMovable: false];
    }
}

/// AppKit handles file drags itself: no competing drop target to remove.
pub fn unblock_webview_drops(_app: &AppHandle) {}

/// Puts the island above the menu bar, on every Space and next to fullscreen
/// apps, out of Cmd-Tab. The app itself runs as an accessory (no Dock icon,
/// lib.rs), so clicking the island never pulls another window forward.
pub fn make_non_activating(win: &WebviewWindow) {
    with_ns_window(win, |ns| float_everywhere(ns, STATUS_WINDOW_LEVEL));
}

/// Temporarily lets the island take the keyboard so a text field inside it can
/// be typed in: an accessory app has to activate itself for that.
pub fn set_activating(win: &WebviewWindow, activating: bool) {
    if !activating {
        return;
    }
    let w = win.clone();
    let _ = win.run_on_main_thread(move || unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        if !app.is_null() {
            let _: () = msg_send![&*app, activateIgnoringOtherApps: true];
        }
        if let Some(ns) = ns_window(&w) {
            let _: () = msg_send![&*ns, makeKeyWindow];
        }
    });
}

/// Click-through here is the poll's `ignoresMouseEvents` toggle, not a region.
pub fn set_input_region(_win: &WebviewWindow, _rect: Option<(f64, f64, f64, f64)>) {}

/// The cursor poll already parks itself with the island (island.rs).
pub fn set_pointer_watch(_active: bool) {}

/// `set_position` already places an NSWindow on the right display.
pub fn pin_to_monitor(_win: &WebviewWindow, _x: i32, _y: i32) {}

// ── Session windows ("Open terminal") ─────────────────────────────────────────
//
// The relay's ancestors (from libproc) lead to the terminal or editor app the
// session runs in; NSRunningApplication brings it forward. No Accessibility or
// Automation permission is needed for that.

// libproc is part of libSystem, which every binary links.
extern "C" {
    fn proc_pidinfo(pid: i32, flavor: i32, arg: u64, buffer: *mut std::ffi::c_void, size: i32) -> i32;
}

/// PROC_PIDTBSDINFO
const PROC_PIDTBSDINFO: i32 = 3;

/// `struct proc_bsdinfo` from <sys/proc_info.h>.
#[repr(C)]
struct ProcBsdInfo {
    pbi_flags: u32,
    pbi_status: u32,
    pbi_xstatus: u32,
    pbi_pid: u32,
    pbi_ppid: u32,
    pbi_uid: u32,
    pbi_gid: u32,
    pbi_ruid: u32,
    pbi_rgid: u32,
    pbi_svuid: u32,
    pbi_svgid: u32,
    rfu_1: u32,
    pbi_comm: [u8; 16],
    pbi_name: [u8; 32],
    pbi_nfiles: u32,
    pbi_pgid: u32,
    pbi_pjobc: u32,
    e_tdev: u32,
    e_tpgid: u32,
    pbi_nice: i32,
    pbi_start_tvsec: u64,
    pbi_start_tvusec: u64,
}

/// One process of ours: its parent and name. PID 1 (launchd) and processes of
/// another user are not ours, which ends any walk there.
fn read_proc(pid: u32, uid: u32) -> Option<Proc> {
    if pid <= 1 {
        return None;
    }
    let mut info: ProcBsdInfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<ProcBsdInfo>() as i32;
    let n = unsafe {
        proc_pidinfo(pid as i32, PROC_PIDTBSDINFO, 0, &mut info as *mut _ as *mut std::ffi::c_void, size)
    };
    if n != size || info.pbi_uid != uid {
        return None;
    }
    let name_bytes = if info.pbi_name[0] != 0 { &info.pbi_name[..] } else { &info.pbi_comm[..] };
    let len = name_bytes.iter().position(|b| *b == 0).unwrap_or(name_bytes.len());
    Some(Proc { parent: info.pbi_ppid, exe: String::from_utf8_lossy(&name_bytes[..len]).into_owned() })
}

/// The ancestors of a process, nearest first, below the top of the tree.
pub fn process_ancestors(pid: u32) -> Vec<u32> {
    let uid = unsafe { libc::getuid() };
    let mut procs = std::collections::HashMap::new();
    let mut current = pid;
    for _ in 0..session_window::MAX_DEPTH + 2 {
        let Some(p) = read_proc(current, uid) else { break };
        let parent = p.parent;
        procs.insert(current, p);
        current = parent;
    }
    session_window::ancestors(&procs, pid)
}

/// Every ancestor is kept: which one is an app is only asked on the click.
pub fn window_owners(ancestors: &[u32]) -> Vec<u32> {
    ancestors.to_vec()
}

/// Brings forward the nearest ancestor that is a regular app (Terminal,
/// iTerm2, VS Code, Ghostty…). `folder` cannot pick a window here: AppKit
/// activates the app as a whole.
pub fn focus_session_window(owners: &[u32], _folder: &str) -> bool {
    for pid in owners {
        let activated = unsafe {
            let app: *mut AnyObject = msg_send![
                class!(NSRunningApplication),
                runningApplicationWithProcessIdentifier: *pid as i32
            ];
            if app.is_null() {
                continue;
            }
            // NSApplicationActivationPolicyRegular (0): has a Dock icon and windows.
            let policy: isize = msg_send![&*app, activationPolicy];
            if policy != 0 {
                continue;
            }
            // NSApplicationActivateAllWindows (1) | IgnoringOtherApps (2).
            let ok: bool = msg_send![&*app, activateWithOptions: 3usize];
            ok
        };
        if activated {
            return true;
        }
    }
    false
}

// ── Global shortcuts ──────────────────────────────────────────────────────────

/// Carbon hot keys (what tauri-plugin-global-shortcut uses) work in every
/// macOS session without any permission.
pub fn global_shortcuts_blocked() -> Option<&'static str> {
    None
}

/// Ctrl and Option are separate keys on a Mac: Ctrl+Option+key never types a
/// character, so no combination takes one away.
pub fn ctrl_alt_types(_vk: u16, _shift: bool) -> Option<String> {
    None
}

// ── Desktop Mochi window ──────────────────────────────────────────────────────

/// macOS places a window wherever it is asked, and the cursor poll is there.
pub fn desktop_mode() -> super::DesktopMode {
    super::DesktopMode::Poll
}

/// Floats above windows (below the menu bar) on every Space, out of Cmd-Tab.
pub fn prepare_desktop_window(win: &WebviewWindow, _mode: super::DesktopMode) -> bool {
    with_ns_window(win, |ns| float_everywhere(ns, FLOATING_WINDOW_LEVEL));
    true
}

/// The cursor poll toggles `ignoresMouseEvents` from the body hit test instead.
pub fn set_desktop_shape(_win: &WebviewWindow, _shape: super::MouseShape) {}

/// Layer-shell only (Linux).
pub fn set_layer_margins(_win: &WebviewWindow, _x: f64, _y: f64) {}

/// Layer-shell only (Linux).
pub fn set_layer_overlay(_win: &WebviewWindow, _on: bool) {}

/// Layer-shell only (Linux).
pub fn layer_display(_island: &WebviewWindow, _mochi: &WebviewWindow) -> Option<(f64, f64)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_relay_socket_fits_in_sun_path() {
        // sockaddr_un.sun_path is 104 bytes on macOS, NUL included. Measured
        // on a fixed, generously long home: other tests move $HOME around.
        let home = Path::new("/Users/a-rather-long-account-name");
        let path = home.join("Library/Application Support/OpenJarvis/run/openjarvis.sock");
        assert!(path.as_os_str().len() < 104, "{}", path.display());
    }

    #[test]
    fn our_own_process_is_found_by_libproc() {
        let me = std::process::id();
        let p = read_proc(me, unsafe { libc::getuid() }).expect("libproc knows us");
        assert!(p.parent > 0);
        assert!(!p.exe.is_empty());
    }

    #[test]
    fn private_dirs_are_closed_to_everyone_else() {
        use std::os::unix::fs::MetadataExt;
        let dir = std::env::temp_dir().join(format!("openjarvis-priv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        ensure_private_dir(&dir).unwrap();
        assert_eq!(std::fs::metadata(&dir).unwrap().mode() & 0o777, 0o700);
        assert!(is_private_dir(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
