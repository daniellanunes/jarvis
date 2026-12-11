//! Things the user does in Windows that the mascot reacts to (MascotLife in
//! src/mochi/life.ts): a screenshot, a copy, a pen drive in or out, the
//! charger, low battery, coming back to the PC, a finished download, the
//! recycle bin emptied, and a frenzy of window switching.
//!
//! All read by polling cheap Win32 calls (no hooks, no message window): the
//! foreground window every 250 ms, the rest every second. Each one is sent to
//! the notch as a "mascot-event" with its name.

#[cfg(windows)]
use tauri::{AppHandle, Emitter};

/// What happened, as the notch gets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Screenshot,
    Copy,
    UsbIn,
    UsbOut,
    ChargerIn,
    ChargerOut,
    BatteryLow,
    Back,
    Download,
    Trash,
    Dizzy,
}

impl Event {
    pub fn name(self) -> &'static str {
        match self {
            Event::Screenshot => "screenshot",
            Event::Copy => "copy",
            Event::UsbIn => "usbIn",
            Event::UsbOut => "usbOut",
            Event::ChargerIn => "chargerIn",
            Event::ChargerOut => "chargerOut",
            Event::BatteryLow => "batteryLow",
            Event::Back => "back",
            Event::Download => "download",
            Event::Trash => "trash",
            Event::Dizzy => "dizzy",
        }
    }
}

/// Seconds without touching mouse or keyboard before a return counts as "back".
pub const AWAY_SECS: u64 = 5 * 60;
/// Window switches within FRENZY_WINDOW seconds that make it dizzy.
pub const FRENZY_SWITCHES: usize = 7;
pub const FRENZY_WINDOW: f64 = 4.0;
/// Seconds a pen drive plugged in (or out) stays one event: Windows adds the
/// disk first and its drive letter a few seconds later.
pub const USB_QUIET: f64 = 15.0;
/// Battery percentage that counts as low (once per discharge).
pub const LOW_BATTERY: u8 = 15;

/// Files a browser writes while still downloading, or that are not a download.
pub fn is_partial_download(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    const PARTIAL: &[&str] = &[".crdownload", ".part", ".partial", ".tmp", ".download", ".opdownload", ".!ut"];
    n.starts_with('.') || n.starts_with("~$") || n == "desktop.ini" || PARTIAL.iter().any(|s| n.ends_with(s))
}

/// Switch times (seconds) → whether the last FRENZY_WINDOW seconds hold a frenzy.
pub fn is_frenzy(switches: &[f64], now: f64) -> bool {
    switches.iter().filter(|t| now - **t <= FRENZY_WINDOW).count() >= FRENZY_SWITCHES
}

#[cfg(windows)]
pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || win::run(app));
}

#[cfg(not(windows))]
pub fn spawn(_app: tauri::AppHandle) {}

#[cfg(windows)]
mod win {
    use super::*;
    use std::collections::{HashMap, HashSet};
    use std::path::PathBuf;
    use std::time::{Duration, Instant};
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD};
    use windows::Win32::System::DataExchange::{GetClipboardSequenceNumber, IsClipboardFormatAvailable};
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::SystemInformation::GetTickCount64;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    const CF_BITMAP: u32 = 2;
    const CF_DIB: u32 = 8;
    const CF_UNICODETEXT: u32 = 13;
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;

    fn emit(app: &AppHandle, e: Event) {
        crate::log::line(format!("mascot: {}", e.name()));
        let _ = app.emit_to(crate::island::WINDOW_LABEL, "mascot-event", e.name());
    }

    /// The disks plugged in: the disks Windows' disk driver has (a pen drive
    /// counts even with no drive letter — unformatted, or one Windows cannot
    /// read) and every local drive letter (many pen drives say they are a
    /// fixed disk). A new one = plugged in.
    fn removable_drives() -> HashSet<String> {
        let mut count = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        let key: Vec<u16> = "SYSTEM\\CurrentControlSet\\Services\\disk\\Enum".encode_utf16().chain([0]).collect();
        let val: Vec<u16> = "Count".encode_utf16().chain([0]).collect();
        let _ = unsafe {
            RegGetValueW(HKEY_LOCAL_MACHINE, PCWSTR(key.as_ptr()), PCWSTR(val.as_ptr()), RRF_RT_REG_DWORD, None, Some(&mut count as *mut u32 as *mut _), Some(&mut size))
        };
        let mut out: HashSet<String> = (0..count.min(64)).map(|n| format!("disk{n}")).collect();
        out.extend(letters().into_iter().map(String::from));
        out
    }

    fn letters() -> HashSet<char> {
        let mask = unsafe { GetLogicalDrives() };
        (0..26u8)
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| (b'A' + i) as char)
            .filter(|c| {
                let root: Vec<u16> = format!("{c}:\\").encode_utf16().chain([0]).collect();
                let t = unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) };
                t == DRIVE_REMOVABLE || t == DRIVE_FIXED
            })
            .collect()
    }

    fn power() -> Option<(bool, u8)> {
        let mut s = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
        // 128 = no battery (a desktop): nothing to say about it.
        if s.BatteryFlag == 128 || s.BatteryFlag == 255 {
            return None;
        }
        Some((s.ACLineStatus == 1, s.BatteryLifePercent))
    }

    fn idle_secs() -> u64 {
        let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if !unsafe { GetLastInputInfo(&mut li) }.as_bool() {
            return 0;
        }
        let now = unsafe { GetTickCount64() } as u32;
        (now.wrapping_sub(li.dwTime) / 1000) as u64
    }

    fn recycle_items() -> Option<i64> {
        let mut info = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
        unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) }.ok()?;
        Some(info.i64NumItems)
    }

    fn downloads_dir() -> Option<PathBuf> {
        let home = std::env::var_os("USERPROFILE")?;
        let d = PathBuf::from(home).join("Downloads");
        d.is_dir().then_some(d)
    }

    /// Finished files in Downloads: name → size.
    fn downloads(dir: &PathBuf) -> HashMap<String, u64> {
        let mut out = HashMap::new();
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if is_partial_download(&name) {
                    continue;
                }
                if let Ok(m) = e.metadata() {
                    if m.is_file() {
                        out.insert(name, m.len());
                    }
                }
            }
        }
        out
    }

    pub fn run(app: AppHandle) {
        let t0 = Instant::now();
        let secs = || t0.elapsed().as_secs_f64();
        let mut clip_seq = unsafe { GetClipboardSequenceNumber() };
        let mut drives = removable_drives();
        let (mut last_in, mut last_out) = (-60.0, -60.0);
        let mut pwr = power();
        let mut low_said = false;
        let mut was_away = false;
        let mut trash = recycle_items();
        let dl_dir = downloads_dir();
        let mut dl = dl_dir.as_ref().map(downloads).unwrap_or_default();
        // A new file waits a check with the same size (still being written).
        let mut dl_new: HashMap<String, u64> = HashMap::new();
        let mut fg = unsafe { GetForegroundWindow() }.0 as isize;
        let mut switches: Vec<f64> = Vec::new();
        let mut last_dizzy = -60.0;
        let mut tick = 0u64;
        loop {
            std::thread::sleep(Duration::from_millis(250));
            tick += 1;
            let now = secs();

            // Window switching (Alt+Tab frenzy).
            let w = unsafe { GetForegroundWindow() }.0 as isize;
            if w != 0 && w != fg {
                fg = w;
                switches.push(now);
                switches.retain(|t| now - *t <= FRENZY_WINDOW);
                if is_frenzy(&switches, now) && now - last_dizzy > 30.0 {
                    last_dizzy = now;
                    switches.clear();
                    emit(&app, Event::Dizzy);
                }
            }
            if tick % 4 != 0 {
                continue;
            }

            // Clipboard: a picture is a screenshot (Win+Shift+S, PrtSc), text a copy.
            let seq = unsafe { GetClipboardSequenceNumber() };
            if seq != clip_seq {
                clip_seq = seq;
                let has = |f: u32| unsafe { IsClipboardFormatAvailable(f) }.is_ok();
                if has(CF_DIB) || has(CF_BITMAP) {
                    emit(&app, Event::Screenshot);
                } else if has(CF_UNICODETEXT) {
                    emit(&app, Event::Copy);
                }
            }

            // Pen drives.
            // (A disk and, seconds later, its letter: one reaction per plug.)
            let d = removable_drives();
            if d.difference(&drives).next().is_some() && now - last_in > USB_QUIET {
                last_in = now;
                emit(&app, Event::UsbIn);
            } else if drives.difference(&d).next().is_some() && now - last_out > USB_QUIET {
                last_out = now;
                emit(&app, Event::UsbOut);
            }
            drives = d;

            // Charger and battery.
            let p = power();
            if let (Some((was_ac, _)), Some((ac, pct))) = (pwr, p) {
                if ac && !was_ac {
                    emit(&app, Event::ChargerIn);
                    low_said = false;
                } else if !ac && was_ac {
                    emit(&app, Event::ChargerOut);
                }
                if !ac && pct <= LOW_BATTERY && !low_said {
                    low_said = true;
                    emit(&app, Event::BatteryLow);
                }
            }
            pwr = p;

            // Back at the PC after a while away (also after unlocking it).
            let idle = idle_secs();
            if idle >= AWAY_SECS {
                was_away = true;
            } else if was_away && idle <= 2 {
                was_away = false;
                emit(&app, Event::Back);
            }

            // The recycle bin emptied.
            let t = recycle_items();
            if let (Some(before), Some(after)) = (trash, t) {
                if before > 0 && after == 0 {
                    emit(&app, Event::Trash);
                }
            }
            trash = t;

            // A finished download (every 2 s).
            if tick % 8 == 0 {
                if let Some(dir) = &dl_dir {
                    let cur = downloads(dir);
                    let mut done = false;
                    for (name, size) in &cur {
                        if dl.contains_key(name) {
                            continue;
                        }
                        match dl_new.get(name) {
                            Some(s) if s == size && *size > 0 => done = true,
                            _ => {
                                dl_new.insert(name.clone(), *size);
                            }
                        }
                    }
                    if done {
                        for name in dl_new.keys() {
                            if let Some(s) = cur.get(name) {
                                dl.insert(name.clone(), *s);
                            }
                        }
                        dl_new.clear();
                        emit(&app, Event::Download);
                    }
                    dl.retain(|n, _| cur.contains_key(n));
                    dl_new.retain(|n, _| cur.contains_key(n));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_partial_files_are_not_downloads() {
        for n in ["video.mp4.crdownload", "setup.exe.part", "x.tmp", ".hidden", "~$doc.docx", "desktop.ini"] {
            assert!(is_partial_download(n), "{n}");
        }
        for n in ["video.mp4", "Jarvis_0.1.32_x64-setup.exe", "foto.png"] {
            assert!(!is_partial_download(n), "{n}");
        }
    }

    #[test]
    fn a_frenzy_is_many_switches_in_a_few_seconds() {
        let fast: Vec<f64> = (0..7).map(|i| 10.0 + i as f64 * 0.4).collect();
        assert!(is_frenzy(&fast, 12.6));
        let slow: Vec<f64> = (0..7).map(|i| 10.0 + i as f64 * 2.0).collect();
        assert!(!is_frenzy(&slow, 22.0));
        assert!(!is_frenzy(&fast[..6], 12.2));
    }

    #[test]
    fn event_names_are_the_ones_the_notch_reads() {
        assert_eq!(Event::Screenshot.name(), "screenshot");
        assert_eq!(Event::UsbIn.name(), "usbIn");
        assert_eq!(Event::Dizzy.name(), "dizzy");
    }
}
