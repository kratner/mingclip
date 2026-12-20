// The system clipboard. macOS: NSPasteboard, read when its change count moves (it has no change notification), and
// written back for paste. Elsewhere (Windows, for a later milestone) these are stubs: nothing is captured yet.

/// What was on the clipboard at one change.
#[derive(Default, Debug)]
pub struct Snapshot {
    pub types: Vec<String>,
    pub text: Option<String>,
    pub rtf: Option<String>,
    pub html: Option<String>,
    pub files: Vec<String>,
    /// Image bytes as copied, PNG or TIFF.
    pub image: Option<Vec<u8>>,
    /// The app in front when it changed: bundle id and name.
    pub source: Option<(String, String)>,
}

#[cfg(target_os = "macos")]
mod imp {
    use super::Snapshot;
    use crate::clips::path_from_file_url;
    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2_app_kit::{
        NSPasteboard, NSPasteboardTypeFileURL, NSPasteboardTypeHTML, NSPasteboardTypePNG, NSPasteboardTypeRTF,
        NSPasteboardTypeString, NSPasteboardTypeTIFF, NSPasteboardWriting, NSWorkspace,
    };
    use objc2_foundation::{NSArray, NSData, NSString, NSURL};

    fn pb() -> Retained<NSPasteboard> {
        NSPasteboard::generalPasteboard()
    }

    pub fn change_count() -> isize {
        pb().changeCount()
    }

    pub fn frontmost() -> Option<(String, String)> {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let id = app.bundleIdentifier().map(|s| s.to_string()).unwrap_or_default();
        let name = app.localizedName().map(|s| s.to_string()).unwrap_or_default();
        Some((id, name))
    }

    /// Apps with a window in the Dock (not background helpers): bundle id and name.
    pub fn running_apps() -> Vec<(String, String)> {
        use objc2_app_kit::NSApplicationActivationPolicy;
        NSWorkspace::sharedWorkspace()
            .runningApplications()
            .iter()
            .filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular)
            .filter_map(|a| {
                let id = a.bundleIdentifier()?.to_string();
                let name = a.localizedName().map(|s| s.to_string()).unwrap_or_else(|| id.clone());
                Some((id, name))
            })
            .collect()
    }

    /// An installed app's name from its bundle id ("com.apple.Notes" → "Notes"), if it's installed.
    pub fn app_name(id: &str) -> Option<String> {
        let url = NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&NSString::from_str(id))?;
        let name = url.lastPathComponent()?.to_string();
        Some(name.strip_suffix(".app").unwrap_or(&name).to_string())
    }

    pub fn read() -> Snapshot {
        let pb = pb();
        let types: Vec<String> = pb.types().map(|t| t.iter().map(|s| s.to_string()).collect()).unwrap_or_default();
        let has = |t: &NSString| types.iter().any(|x| x == &t.to_string());
        // SAFETY: the NSPasteboardType* statics are AppKit constants, always initialised once AppKit is loaded.
        let (t_string, t_rtf, t_html, t_png, t_tiff, t_file) = unsafe {
            (NSPasteboardTypeString, NSPasteboardTypeRTF, NSPasteboardTypeHTML, NSPasteboardTypePNG, NSPasteboardTypeTIFF, NSPasteboardTypeFileURL)
        };
        let mut s = Snapshot { types: types.clone(), source: frontmost(), ..Default::default() };
        // Several files copied in Finder are several pasteboard items, each with its own file URL.
        if has(t_file) {
            if let Some(items) = pb.pasteboardItems() {
                for item in items.iter() {
                    if let Some(url) = item.stringForType(t_file) {
                        if let Some(p) = path_from_file_url(&url.to_string()) {
                            s.files.push(p);
                        }
                    }
                }
            }
        }
        if has(t_string) {
            s.text = pb.stringForType(t_string).map(|x| x.to_string());
        }
        if has(t_rtf) {
            s.rtf = pb.dataForType(t_rtf).and_then(|d| String::from_utf8(d.to_vec()).ok());
        }
        if has(t_html) {
            s.html = pb.stringForType(t_html).map(|x| x.to_string());
        }
        if has(t_png) {
            s.image = pb.dataForType(t_png).map(|d| d.to_vec());
        } else if has(t_tiff) {
            s.image = pb.dataForType(t_tiff).map(|d| d.to_vec());
        }
        s
    }

    /// Puts text on the clipboard, with its formatting unless `plain`. Returns the new change count, so the watcher
    /// knows this change was ours.
    pub fn write_text(text: &str, rtf: Option<&str>, html: Option<&str>) -> isize {
        let pb = pb();
        pb.clearContents();
        // SAFETY: AppKit constants (see read).
        unsafe {
            pb.setString_forType(&NSString::from_str(text), NSPasteboardTypeString);
            if let Some(r) = rtf {
                pb.setData_forType(Some(&NSData::with_bytes(r.as_bytes())), NSPasteboardTypeRTF);
            }
            if let Some(h) = html {
                pb.setString_forType(&NSString::from_str(h), NSPasteboardTypeHTML);
            }
        }
        pb.changeCount()
    }

    pub fn write_png(png: &[u8]) -> isize {
        let pb = pb();
        pb.clearContents();
        // SAFETY: AppKit constant.
        unsafe { pb.setData_forType(Some(&NSData::with_bytes(png)), NSPasteboardTypePNG) };
        pb.changeCount()
    }

    pub fn write_files(paths: &[String]) -> isize {
        let pb = pb();
        pb.clearContents();
        let urls: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = paths
            .iter()
            .map(|p| ProtocolObject::from_retained(NSURL::fileURLWithPath(&NSString::from_str(p))))
            .collect();
        pb.writeObjects(&NSArray::from_retained_slice(&urls));
        pb.changeCount()
    }

    /// Whether MingClip may type ⌘V into other apps (Accessibility).
    pub fn ax_trusted() -> bool {
        // SAFETY: documented call, no arguments.
        unsafe { objc2_application_services::AXIsProcessTrusted() }
    }

    /// Shows macOS's Accessibility prompt (it opens System Settings).
    pub fn remember_front() {}
    pub fn restore_front() {}

    pub fn ax_request() -> bool {
        use objc2_application_services::kAXTrustedCheckOptionPrompt;
        use objc2_core_foundation::{CFBoolean, CFDictionary};
        // SAFETY: the documented options dictionary: { kAXTrustedCheckOptionPrompt: true }.
        unsafe {
            let key: &objc2_core_foundation::CFString = kAXTrustedCheckOptionPrompt;
            let dict = CFDictionary::from_slices(&[key], &[CFBoolean::new(true)]);
            objc2_application_services::AXIsProcessTrustedWithOptions(Some(dict.as_opaque()))
        }
    }

    /// Types ⌘V into the app in front. Needs Accessibility; false without it.
    pub fn send_paste() -> bool {
        use objc2_core_graphics::{CGEvent, CGEventFlags, CGEventTapLocation};
        if !ax_trusted() {
            return false;
        }
        const V: u16 = 9; // kVK_ANSI_V
        for down in [true, false] {
            let Some(e) = CGEvent::new_keyboard_event(None, V, down) else { return false };
            CGEvent::set_flags(Some(&e), CGEventFlags::MaskCommand);
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&e));
        }
        true
    }
}

#[cfg(windows)]
mod imp {
    //! Windows: the clipboard is read when its sequence number moves, like the Mac's change count. Formats map onto
    //! the same Snapshot: CF_UNICODETEXT, "Rich Text Format", "HTML Format" (kept as Windows writes it, CF_HTML),
    //! CF_HDROP files, and "PNG" or a DIB for images. Apps are named by their .exe ("keepass.exe"), which stands in
    //! for the Mac's bundle id in the ignore lists.
    use super::Snapshot;
    use std::path::Path;
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{CloseHandle, GlobalFree, HWND, LPARAM, POINT};
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardFormatNameW,
        GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
    use windows_sys::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
        VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    use windows_sys::Win32::UI::Shell::{DROPFILES, DragQueryFileW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GWL_EXSTYLE, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowTextLengthW,
        GetClassNameW, GetWindowThreadProcessId, IsWindow, IsWindowVisible, SetForegroundWindow, WS_EX_TOOLWINDOW,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn reg(name: &str) -> u32 {
        unsafe { RegisterClipboardFormatW(wide(name).as_ptr()) }
    }

    /// The clipboard, open; closed when dropped. Another app may hold it for a moment, so opening retries.
    struct Open;
    impl Drop for Open {
        fn drop(&mut self) {
            unsafe { CloseClipboard() };
        }
    }
    fn open() -> Option<Open> {
        for _ in 0..20 {
            if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
                return Some(Open);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        None
    }

    fn get_bytes(fmt: u32) -> Option<Vec<u8>> {
        unsafe {
            let h = GetClipboardData(fmt);
            if h.is_null() {
                return None;
            }
            let p = GlobalLock(h) as *const u8;
            if p.is_null() {
                return None;
            }
            let v = std::slice::from_raw_parts(p, GlobalSize(h)).to_vec();
            GlobalUnlock(h);
            Some(v)
        }
    }

    fn set_bytes(fmt: u32, data: &[u8]) -> bool {
        unsafe {
            let h = GlobalAlloc(GMEM_MOVEABLE, data.len().max(1));
            if h.is_null() {
                return false;
            }
            let p = GlobalLock(h) as *mut u8;
            if p.is_null() {
                GlobalFree(h);
                return false;
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            GlobalUnlock(h);
            if SetClipboardData(fmt, h).is_null() {
                GlobalFree(h);
                return false;
            }
            true
        }
    }

    fn utf16_string(bytes: &[u8]) -> String {
        let u: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
        String::from_utf16_lossy(&u)
    }

    fn c_string(bytes: &[u8]) -> String {
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        String::from_utf8_lossy(&bytes[..end]).into_owned()
    }

    fn format_name(f: u32) -> String {
        let std_name = match f {
            1 => "CF_TEXT",
            2 => "CF_BITMAP",
            7 => "CF_OEMTEXT",
            8 => "CF_DIB",
            13 => "CF_UNICODETEXT",
            15 => "CF_HDROP",
            16 => "CF_LOCALE",
            17 => "CF_DIBV5",
            _ => "",
        };
        if !std_name.is_empty() {
            return std_name.into();
        }
        let mut b = [0u16; 256];
        let n = unsafe { GetClipboardFormatNameW(f, b.as_mut_ptr(), b.len() as i32) };
        if n > 0 { String::from_utf16_lossy(&b[..n as usize]) } else { format!("#{f}") }
    }

    pub fn change_count() -> isize {
        unsafe { GetClipboardSequenceNumber() as isize }
    }

    fn exe_of_pid(pid: u32) -> Option<String> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let mut b = [0u16; 1024];
            let mut n = b.len() as u32;
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, b.as_mut_ptr(), &mut n);
            CloseHandle(h);
            (ok != 0).then(|| String::from_utf16_lossy(&b[..n as usize]))
        }
    }

    /// (exe file name in lower case, name): ("keepass.exe", "KeePass").
    fn app_of_window(hwnd: HWND) -> Option<(String, String)> {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid == 0 {
            return None;
        }
        let path = exe_of_pid(pid)?;
        let p = Path::new(&path);
        Some((p.file_name()?.to_string_lossy().to_lowercase(), p.file_stem()?.to_string_lossy().into_owned()))
    }

    pub fn frontmost() -> Option<(String, String)> {
        let h = unsafe { GetForegroundWindow() };
        if h.is_null() { None } else { app_of_window(h) }
    }

    unsafe extern "system" fn collect(hwnd: HWND, lp: LPARAM) -> i32 {
        unsafe {
            let out = &mut *(lp as *mut Vec<HWND>);
            let tool = (GetWindowLongW(hwnd, GWL_EXSTYLE) as u32) & WS_EX_TOOLWINDOW != 0;
            if IsWindowVisible(hwnd) != 0 && GetWindow(hwnd, GW_OWNER).is_null() && !tool && GetWindowTextLengthW(hwnd) > 0 {
                out.push(hwnd);
            }
        }
        1
    }

    /// Apps with a window on screen.
    pub fn running_apps() -> Vec<(String, String)> {
        let mut wins: Vec<HWND> = vec![];
        unsafe { EnumWindows(Some(collect), &mut wins as *mut Vec<HWND> as LPARAM) };
        let mut seen = std::collections::BTreeMap::new();
        for w in wins {
            if let Some((id, name)) = app_of_window(w) {
                seen.entry(id).or_insert(name);
            }
        }
        seen.into_iter().collect()
    }

    pub fn app_name(_id: &str) -> Option<String> {
        None
    }

    /// A DIB (BITMAPINFOHEADER or V5, then any colour table, then pixels) as a .bmp file the image crate can read.
    fn bmp_from_dib(dib: &[u8]) -> Option<Vec<u8>> {
        if dib.len() < 40 {
            return None;
        }
        let rd = |o: usize| u32::from_le_bytes(dib[o..o + 4].try_into().unwrap());
        let header = rd(0) as usize;
        let bits = u16::from_le_bytes([dib[14], dib[15]]) as u32;
        let compression = rd(16);
        let used = rd(32);
        let mut table = if bits <= 8 { (if used > 0 { used } else { 1 << bits }) as usize * 4 } else { used as usize * 4 };
        if header == 40 && compression == 3 {
            table += 12; // BI_BITFIELDS masks follow a plain header
        }
        let offset = 14 + header + table;
        let mut out = Vec::with_capacity(14 + dib.len());
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&((14 + dib.len()) as u32).to_le_bytes());
        out.extend_from_slice(&[0, 0, 0, 0]);
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        out.extend_from_slice(dib);
        Some(out)
    }

    pub fn read() -> Snapshot {
        let mut s = Snapshot { source: frontmost(), ..Default::default() };
        let Some(_open) = open() else { return s };
        let mut fmts = vec![];
        let mut f = 0u32;
        loop {
            f = unsafe { EnumClipboardFormats(f) };
            if f == 0 {
                break;
            }
            fmts.push(f);
        }
        s.types = fmts.iter().map(|&f| format_name(f)).collect();
        // An app that sets CanIncludeInClipboardHistory to 0 asks not to be kept (Windows' own history honours it).
        let cih = reg("CanIncludeInClipboardHistory");
        if fmts.contains(&cih) {
            if let Some(b) = get_bytes(cih) {
                if b.len() >= 4 && u32::from_le_bytes(b[..4].try_into().unwrap()) == 0 {
                    s.types.push("CanIncludeInClipboardHistory=0".into());
                }
            }
        }
        if fmts.contains(&(CF_HDROP as u32)) {
            unsafe {
                let h = GetClipboardData(CF_HDROP as u32);
                if !h.is_null() {
                    let n = DragQueryFileW(h, u32::MAX, std::ptr::null_mut(), 0);
                    for i in 0..n {
                        let len = DragQueryFileW(h, i, std::ptr::null_mut(), 0);
                        let mut b = vec![0u16; len as usize + 1];
                        DragQueryFileW(h, i, b.as_mut_ptr(), b.len() as u32);
                        s.files.push(String::from_utf16_lossy(&b[..len as usize]));
                    }
                }
            }
        }
        if fmts.contains(&(CF_UNICODETEXT as u32)) {
            s.text = get_bytes(CF_UNICODETEXT as u32).map(|b| utf16_string(&b));
        }
        let (rtf, html, png) = (reg("Rich Text Format"), reg("HTML Format"), reg("PNG"));
        if fmts.contains(&rtf) {
            s.rtf = get_bytes(rtf).map(|b| c_string(&b));
        }
        if fmts.contains(&html) {
            s.html = get_bytes(html).map(|b| c_string(&b));
        }
        if fmts.contains(&png) {
            s.image = get_bytes(png);
        } else if let Some(dib) = [CF_DIBV5 as u32, CF_DIB as u32].iter().find(|f| fmts.contains(f)).and_then(|&f| get_bytes(f)) {
            s.image = bmp_from_dib(&dib);
        }
        s
    }

    pub fn write_text(text: &str, rtf: Option<&str>, html: Option<&str>) -> isize {
        if let Some(_open) = open() {
            unsafe { EmptyClipboard() };
            let w: Vec<u8> = wide(text).iter().flat_map(|c| c.to_le_bytes()).collect();
            set_bytes(CF_UNICODETEXT as u32, &w);
            if let Some(r) = rtf {
                set_bytes(reg("Rich Text Format"), &[r.as_bytes(), &[0]].concat());
            }
            // only HTML that was copied on Windows (CF_HTML, with its header) goes back as HTML
            if let Some(h) = html.filter(|h| h.starts_with("Version:")) {
                set_bytes(reg("HTML Format"), &[h.as_bytes(), &[0]].concat());
            }
        }
        change_count()
    }

    pub fn write_png(png: &[u8]) -> isize {
        if let Some(_open) = open() {
            unsafe { EmptyClipboard() };
            set_bytes(reg("PNG"), png);
            // and a DIB for apps that don't read PNG: a .bmp without its 14-byte file header
            if let Ok(img) = image::load_from_memory(png) {
                let mut bmp = std::io::Cursor::new(Vec::new());
                if img.to_rgba8().write_to(&mut bmp, image::ImageFormat::Bmp).is_ok() {
                    let b = bmp.into_inner();
                    if b.len() > 14 {
                        set_bytes(CF_DIB as u32, &b[14..]);
                    }
                }
            }
        }
        change_count()
    }

    pub fn write_files(paths: &[String]) -> isize {
        if let Some(_open) = open() {
            unsafe { EmptyClipboard() };
            let head = DROPFILES { pFiles: std::mem::size_of::<DROPFILES>() as u32, pt: POINT { x: 0, y: 0 }, fNC: 0, fWide: 1 };
            let mut data: Vec<u8> =
                unsafe { std::slice::from_raw_parts(&head as *const DROPFILES as *const u8, std::mem::size_of::<DROPFILES>()) }.to_vec();
            for p in paths {
                data.extend(wide(p).iter().flat_map(|c| c.to_le_bytes()));
            }
            data.extend_from_slice(&[0, 0]);
            set_bytes(CF_HDROP as u32, &data);
        }
        change_count()
    }

    /// Windows needs no permission to type into another app.
    pub fn ax_trusted() -> bool {
        true
    }
    pub fn ax_request() -> bool {
        true
    }

    fn key(vk: u16, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 as KEYBD_EVENT_FLAGS }, time: 0, dwExtraInfo: 0 },
            },
        }
    }

    static FRONT: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

    /// Notes the window in front as the panel opens (not ours, not the taskbar or its tray), so paste can give it focus
    /// back: Windows doesn't always return focus to it when the panel hides.
    pub fn remember_front() {
        unsafe {
            let w = GetForegroundWindow();
            if w.is_null() {
                return;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(w, &mut pid);
            if pid == std::process::id() {
                return;
            }
            let mut class = [0u16; 64];
            let n = GetClassNameW(w, class.as_mut_ptr(), class.len() as i32);
            let class = String::from_utf16_lossy(&class[..n.max(0) as usize]);
            if matches!(class.as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "NotifyIconOverflowWindow" | "TopLevelWindowForOverflowXamlIsland") {
                return;
            }
            FRONT.store(w as isize, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Brings the remembered window back in front (MingClip is in front, so Windows allows it).
    pub fn restore_front() {
        let w = FRONT.load(std::sync::atomic::Ordering::Relaxed) as HWND;
        if !w.is_null() && unsafe { IsWindow(w) } != 0 {
            unsafe { SetForegroundWindow(w) };
        }
    }

    /// Types Ctrl+V into the app in front, once the hotkey's own keys are let go (or they'd be added to it).
    pub fn send_paste() -> bool {
        let held = || [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].iter().any(|&k| unsafe { GetAsyncKeyState(k as i32) } as u16 & 0x8000 != 0);
        for _ in 0..100 {
            if !held() {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        const V: u16 = 0x56;
        let inputs = [key(VK_CONTROL, false), key(V, false), key(V, true), key(VK_CONTROL, true)];
        unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) == inputs.len() as u32 }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod imp {
    use super::Snapshot;
    pub fn change_count() -> isize {
        0
    }
    pub fn frontmost() -> Option<(String, String)> {
        None
    }
    pub fn running_apps() -> Vec<(String, String)> {
        vec![]
    }
    pub fn app_name(_: &str) -> Option<String> {
        None
    }
    pub fn read() -> Snapshot {
        Snapshot::default()
    }
    pub fn write_text(_: &str, _: Option<&str>, _: Option<&str>) -> isize {
        0
    }
    pub fn write_png(_: &[u8]) -> isize {
        0
    }
    pub fn write_files(_: &[String]) -> isize {
        0
    }
    pub fn ax_trusted() -> bool {
        false
    }
    pub fn remember_front() {}
    pub fn restore_front() {}

    pub fn ax_request() -> bool {
        false
    }
    pub fn send_paste() -> bool {
        false
    }
}

pub use imp::*;

#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[test]
    fn running_apps_and_names() {
        let apps = super::running_apps();
        assert!(apps.iter().all(|(id, name)| !id.is_empty() && !name.is_empty()));
        assert_eq!(super::app_name("com.apple.finder").as_deref(), Some("Finder"));
        assert_eq!(super::app_name("com.example.not-installed"), None);
        if std::env::var_os("CI").is_some() {
            return; // a build machine may have no desktop session, so no Finder in the running apps
        }
        assert!(apps.iter().any(|(id, _)| id == "com.apple.finder"), "Finder is always running");
    }
}
