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

#[cfg(not(target_os = "macos"))]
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
        assert!(apps.iter().any(|(id, _)| id == "com.apple.finder"), "Finder is always running");
        assert!(apps.iter().all(|(id, name)| !id.is_empty() && !name.is_empty()));
        assert_eq!(super::app_name("com.apple.finder").as_deref(), Some("Finder"));
        assert_eq!(super::app_name("com.example.not-installed"), None);
    }
}
