//! Window helpers: show/hide/toggle and applying saved window settings.

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::atomic::{AtomicU8, Ordering};
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_NCRENDERING_ENABLED,
    DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows::Win32::Graphics::Gdi::{CreateRectRgn, CreateRoundRectRgn, SetWindowRgn, HRGN};
use windows::Win32::{
    Foundation::{COLORREF, HWND, RECT},
    UI::WindowsAndMessaging::{
        FindWindowExW, GetClassNameW, GetClientRect, GetWindowLongW, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId, IsWindowVisible, GetWindow, GW_HWNDFIRST, GW_HWNDNEXT,
        SetLayeredWindowAttributes, SetWindowLongW, SetWindowPos, GWL_EXSTYLE, GWL_STYLE,
        LWA_ALPHA, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_POPUP, WS_SIZEBOX,
    },
    Graphics::Gdi::GetWindowRgnBox,
};
use crate::models::AppSettings;

/// Current native window alpha (0-255) and an animation generation counter so
/// a newer fade cancels any older in-flight fade.
static CURRENT_ALPHA: AtomicU8 = AtomicU8::new(255);

/// Permanent non-client-area kill via window subclassing.
/// Even if tao/wry re-applies WS_CAPTION on focus changes, DWM can never draw
/// a caption/border because WM_NCCALCSIZE returns 0 (client fills the whole
/// window). This is the root-cause fix for the blur "title-bar ghost".
const SUBCLASS_ID: usize = 0x544B_50; // "TKP"
const NC_FRAME_BITS: i32 = 0x00C0_0000 // WS_CAPTION
    | 0x0008_0000 // WS_SYSMENU
    | 0x0004_0000 // WS_THICKFRAME
    | 0x0002_0000 // WS_MINIMIZEBOX
    | 0x0001_0000 // WS_MAXIMIZEBOX
    | 0x0080_0000 // WS_BORDER
    | 0x0040_0000; // WS_DLGFRAME

#[link(name = "comctl32")]
unsafe extern "system" {
    fn SetWindowSubclass(
        hwnd: HWND,
        pfn: Option<
            unsafe extern "system" fn(
                HWND,
                u32,
                usize,
                isize,
                usize,
                usize,
            ) -> isize,
        >,
        uid_subclass: usize,
        dw_ref_data: usize,
    ) -> i32;
    fn DefSubclassProc(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize;
}

unsafe extern "system" fn borderless_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: usize,
    lparam: isize,
    _uid: usize,
    _data: usize,
) -> isize {
    const WM_NCCALCSIZE: u32 = 131;
    const WM_NCPAINT: u32 = 133;
    const WM_NCACTIVATE: u32 = 134;
    const WM_ERASEBKGND: u32 = 20;
    const WM_WINDOWPOSCHANGED: u32 = 71;
    match msg {
        WM_NCCALCSIZE => {
            // No non-client area: the client is the entire window.
            return 0;
        }
        WM_NCPAINT => {
            // Never paint a native frame.
            return 0;
        }
        WM_NCACTIVATE => {
            // Never draw an active/inactive caption.
            return 1;
        }
        WM_ERASEBKGND => {
            return 1;
        }
        WM_WINDOWPOSCHANGED => {
            // tao/wry can re-apply frame bits after focus/resize; strip them
            // immediately and keep the window layered.
            let style = GetWindowLongW(hwnd, GWL_STYLE);
            if style & NC_FRAME_BITS != 0 {
                let _ = SetWindowLongW(
                    hwnd,
                    GWL_STYLE,
                    (style | WS_POPUP.0 as i32) & !NC_FRAME_BITS,
                );
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
            if ex & WS_EX_LAYERED.0 as i32 == 0 {
                let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as i32);
            }
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

pub fn main_window(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    app.get_webview_window("main")
}

pub fn show_window(app: &AppHandle) {
    if let Some(win) = main_window(app) {
        let _ = win.show();
        let _ = win.set_focus();
        reassert_after_show(app);
    }
}

pub fn hide_window(app: &AppHandle) {
    if let Some(win) = main_window(app) {
        let _ = win.hide();
    }
}

pub fn toggle_window(app: &AppHandle) {
    if let Some(win) = main_window(app) {
        let visible = win.is_visible().unwrap_or(false);
        if visible {
            let _ = win.hide();
        } else {
            let _ = win.show();
            let _ = win.set_focus();
            reassert_after_show(app);
        }
    }
}

/// tao re-applies the taskbar style (WS_EX_APPWINDOW) when a window is shown,
/// which would pop TokenPulse back into the taskbar. Re-assert the pure
/// popup + taskbar-hidden style right away AND again shortly after, so any
/// async re-application is caught (this also keeps it out of the taskbar after
/// clicking the tray icon).
fn reassert_after_show(app: &AppHandle) {
    if let Some(win) = main_window(app) {
        reassert_borderless(&win);
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(150));
        if let Some(win) = main_window(&handle) {
            reassert_borderless(&win);
        }
    });
}

pub fn apply_window_settings(app: &AppHandle, settings: &AppSettings) {
    if let Some(win) = main_window(app) {
        let _ = win.set_always_on_top(settings.always_on_top);
        let rounded = true; // Window shape is locked to rounded (product decision).
        // Force a SINGLE borderless layer: Tauri/tao may create the window
        // with WS_CAPTION|WS_SYSMENU even when decorations:false, which puts a
        // native title bar + min/max/close buttons behind the panel. Strip it.
        let _ = win.set_decorations(false);
        make_borderless_popup(&win);
        // tao's set_size is async and may re-apply decorations, so re-assert
        // the borderless popup AFTER it, then size the window.
        let (w, h) = window_size_px(&settings.window_size);
        let _ = win.set_size(tauri::LogicalSize::new(w, h));
        make_borderless_popup(&win);
        // Transparent WebView background from the FIRST frame (kills the white
        // startup flash / white rectangle).
        let _ = win.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)));
        // Remove the native resize border (WS_SIZEBOX) so no rectangular frame
        // or white bars show around the rounded shell.
        set_window_corner_preference(&win, rounded);
        apply_window_region(&win, rounded);
        set_window_opacity(&win, settings.opacity);
        // Final re-assert: guarantees the pure-popup + taskbar-hidden style
        // survives every settings application (desktop mode included).
        reassert_borderless(&win);
    }
}

/// Logical window size for the three presets (Compact / Normal / Expanded).
pub fn window_size_px(preset: &str) -> (f64, f64) {
    match preset {
        "compact" => (300.0, 380.0),
        "expanded" => (540.0, 680.0),
        _ => (360.0, 460.0),
    }
}

/// Re-assert the borderless popup style (called again after async operations
/// such as set_size / restore / resize, which may re-apply decorations).
pub fn reassert_borderless(win: &tauri::WebviewWindow) {
    let _ = win.set_decorations(false);
    make_borderless_popup(win);
}

/// Lightweight periodic guard: if a native frame/title bar (WS_CAPTION etc.)
/// was re-added by tao/Tauri after an async operation, strip it again. Only
/// touches the window when frame bits are actually present, so it is a no-op
/// (and lag-free) the rest of the time.
pub fn reassert_borderless_if_needed(win: &tauri::WebviewWindow) {
    let handle = match win.window_handle() {
        Ok(h) => h,
        Err(_) => return,
    };
    let hwnd = match handle.as_raw() {
        RawWindowHandle::Win32(h) => HWND(h.hwnd.get() as *mut _),
        _ => return,
    };
    unsafe {
        const FRAME_BITS: i32 = 0x00C0_0000 // WS_CAPTION
            | 0x0008_0000 // WS_SYSMENU
            | 0x0004_0000 // WS_THICKFRAME
            | 0x0002_0000 // WS_MINIMIZEBOX
            | 0x0001_0000 // WS_MAXIMIZEBOX
            | 0x0080_0000 // WS_BORDER
            | 0x0040_0000; // WS_DLGFRAME
        let style = GetWindowLongW(hwnd, GWL_STYLE);
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        if style & FRAME_BITS != 0 || ex & WS_EX_LAYERED.0 as i32 == 0 {
            crate::logging::info(&format!(
                "borderless guard restored layered/frame (style=0x{style:08X} ex=0x{ex:08X})"
            ));
            make_borderless_popup(win);
            apply_window_region(win, true);
        }
    }
}

/// Dump the runtime window state to the log (HWND, rects, styles, DPI, region
/// result) so the white-corner bug can be verified from real values instead of
/// guesses.
pub fn dump_window_state(win: &tauri::WebviewWindow) {
    use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
    let handle = match win.window_handle() {
        Ok(h) => h,
        Err(_) => return,
    };
    let hwnd = match handle.as_raw() {
        RawWindowHandle::Win32(h) => HWND(h.hwnd.get() as *mut _),
        _ => return,
    };
    let mut wr = RECT::default();
    let mut cr = RECT::default();
    unsafe {
        let _ = GetWindowRect(hwnd, &mut wr);
        let _ = GetClientRect(hwnd, &mut cr);
    }
    let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) };
    let ex = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) };
    let scale = win.scale_factor().unwrap_or(1.0);
    let visible = win.is_visible().unwrap_or(false);
    crate::logging::info(&format!(
        "window-state hwnd={:?} visible={visible} scale={scale:.2}\n  window_rect=({},{})-({},{}) client_rect=({},{})-({},{})\n  style=0x{style:08X} ex=0x{ex:08X}",
        hwnd,
        wr.left, wr.top, wr.right, wr.bottom,
        cr.left, cr.top, cr.right, cr.bottom
    ));
}

/// Deep diagnostic for the white-corner bug: dump the main window's region
/// box (is the rounded region actually applied?) and EVERY child window
/// (class / rect) — the WebView2 child is the usual suspect for a white
/// rectangle showing through the rounded corners.
pub fn dump_window_state_deep(win: &tauri::WebviewWindow) {
    let handle = match win.window_handle() {
        Ok(h) => h,
        Err(_) => return,
    };
    let hwnd = match handle.as_raw() {
        RawWindowHandle::Win32(h) => HWND(h.hwnd.get() as *mut _),
        _ => return,
    };
    let mut wr = RECT::default();
    let mut cr = RECT::default();
    unsafe {
        let _ = GetWindowRect(hwnd, &mut wr);
        let _ = GetClientRect(hwnd, &mut cr);
    }
    // Region state: is the rounded region actually set, and how big is it?
    let mut rgn_box = RECT::default();
    let region_type = unsafe { GetWindowRgnBox(hwnd, &mut rgn_box) };
    crate::logging::info(&format!(
        "window-deep hwnd={hwnd:?} region_type={region_type:?} region_box=({},{})-({},{})\n  window_rect=({},{})-({},{}) client_rect=({},{})-({},{})",
        rgn_box.left, rgn_box.top, rgn_box.right, rgn_box.bottom,
        wr.left, wr.top, wr.right, wr.bottom, cr.left, cr.top, cr.right, cr.bottom
    ));
    // Enumerate child windows (WebView2 lives in a child window).
    unsafe {
        let mut child: Option<HWND> = None;
        loop {
            child = match FindWindowExW(Some(hwnd), child, None, None) {
                Ok(h) => Some(h),
                Err(_) => break,
            };
            let Some(c) = child else { break };
            let mut w2 = RECT::default();
            let _ = GetWindowRect(c, &mut w2);
            let mut cls = [0u16; 128];
            let n = GetClassNameW(c, &mut cls);
            let class = String::from_utf16_lossy(&cls[..n.max(0) as usize]);
            let st = GetWindowLongW(c, GWL_STYLE);
            let mut cb = RECT::default();
            let ct = GetWindowRgnBox(c, &mut cb);
            crate::logging::info(&format!(
                "  child hwnd={c:?} class='{class}' rect=({},{})-({},{}) style=0x{st:08X} region_type={ct:?} region_box=({},{})-({},{})",
                w2.left, w2.top, w2.right, w2.bottom, cb.left, cb.top, cb.right, cb.bottom
            ));
        }
    }
}

/// Strip the native frame styles (WS_CAPTION / WS_SYSMENU / WS_SIZEBOX) so the
/// window is a pure borderless popup — exactly one visual layer.
fn make_borderless_popup(win: &tauri::WebviewWindow) {
    // Disable the undecorated-window DWM shadow. tao reserves shadow insets
    // (~7px per side) in WM_NCCALCSIZE for undecorated windows WITH shadows,
    // which makes Client != Window and leaves a visible frame/shadow margin
    // around the panel. shadow(false) removes both the inset and the shadow.
    let _ = win.set_shadow(false);
    let handle = match win.window_handle() {
        Ok(h) => h,
        Err(_) => return,
    };
    let hwnd = match handle.as_raw() {
        RawWindowHandle::Win32(h) => HWND(h.hwnd.get() as *mut _),
        _ => return,
    };
    unsafe {
        let _ = SetWindowSubclass(hwnd, Some(borderless_wndproc), SUBCLASS_ID, 0);
        let style = GetWindowLongW(hwnd, GWL_STYLE);
        const WS_CAPTION: i32 = 0x00C0_0000;
        const WS_SYSMENU: i32 = 0x0008_0000;
        const WS_THICKFRAME: i32 = 0x0004_0000;
        const WS_MINIMIZEBOX: i32 = 0x0002_0000;
        const WS_MAXIMIZEBOX: i32 = 0x0001_0000;
        const WS_BORDER: i32 = 0x0080_0000;
        const WS_DLGFRAME: i32 = 0x0040_0000;
        // Turn it into a PURE popup: set WS_POPUP and clear EVERY frame bit
        // (caption, system menu, size/thick frame, min/max buttons, border,
        // dialog frame). Leaving any of these behind keeps a native
        // non-client area that renders as the outer window frame around the
        // panel — Window must equal Client.
        let new_style = (style | WS_POPUP.0 as i32)
            & !(WS_CAPTION
                | WS_SYSMENU
                | WS_THICKFRAME
                | WS_MINIMIZEBOX
                | WS_MAXIMIZEBOX
                | WS_BORDER
                | WS_DLGFRAME
                | WS_SIZEBOX.0 as i32);
        let _ = SetWindowLongW(hwnd, GWL_STYLE, new_style);
        // Drop edge-style ex bits that add a 3D client edge, remove the
        // taskbar entry (WS_EX_APPWINDOW) and mark it as a tool window so it
        // never appears in the bottom/side taskbar.
        const WS_EX_CLIENTEDGE: i32 = 0x0000_0200;
        const WS_EX_WINDOWEDGE: i32 = 0x0000_0100;
        const WS_EX_DLGMODALFRAME: i32 = 0x0000_0001;
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        // ALWAYS keep WS_EX_LAYERED: tao strips it when the window is shown
        // (it re-applies its own cached ex-style). Without layered the
        // transparent window becomes opaque and the blurred content exposes a
        // title-bar-like ghost behind the panel.
        let _ = SetWindowLongW(
            hwnd,
            GWL_EXSTYLE,
            (ex | WS_EX_TOOLWINDOW.0 as i32 | WS_EX_LAYERED.0 as i32)
                & !(WS_EX_CLIENTEDGE
                    | WS_EX_WINDOWEDGE
                    | WS_EX_DLGMODALFRAME
                    | WS_EX_APPWINDOW.0 as i32),
        );
        // Re-establish the layered alpha immediately (LWA_ALPHA only applies
        // while the window is layered).
        let _ = SetLayeredWindowAttributes(
            hwnd,
            COLORREF(0),
            CURRENT_ALPHA.load(Ordering::SeqCst),
            LWA_ALPHA,
        );
        // Recalculate the non-client area so the client expands to the full
        // window (no leftover frame ring).
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        // Disable DWM non-client rendering so NO native frame border/shadow is
        // painted in the layer below the transparent panel. Without this,
        // Windows 11 can still draw a thin window frame outline around the
        // (transparent) window bounds — the "window border" visible under the
        // rounded shell. DWMNCRP_DISABLED = 1, DWMWA_NCRENDERING_POLICY = 2.
        let nc_policy: i32 = 1; // DWMNCRP_DISABLED
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            &nc_policy as *const i32 as *const std::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

/// Clip the native window to a rounded rectangle so the rounded CSS shell has
/// NO rectangular native frame / corner sticking out. Sharp = full rectangle.
pub fn apply_window_region(win: &tauri::WebviewWindow, rounded: bool) -> bool {
    let handle = match win.window_handle() {
        Ok(h) => h,
        Err(_) => return false,
    };
    let hwnd = match handle.as_raw() {
        RawWindowHandle::Win32(h) => HWND(h.hwnd.get() as *mut _),
        _ => return false,
    };
    // Use Tauri's DPI-safe physical inner size instead of raw Win32 rects:
    // background threads can observe a slightly different (1px) client size
    // around DPI scaling, which left a stale region and a hairline white edge.
    let size = win.inner_size().unwrap_or_default();
    let w = size.width.max(0) as i32;
    let h = size.height.max(0) as i32;
    if w == 0 || h == 0 {
        return false;
    }
    unsafe {
        // A non-NULL region also disables Windows 11 automatic corner rounding,
        // so Sharp is guaranteed to be a true rectangle.
        let scale = win.scale_factor().unwrap_or(1.0);
        let radius = ((16.0 * scale).round() as i32).max(1);
        let region: Option<HRGN> = if rounded {
            Some(CreateRoundRectRgn(0, 0, w, h, radius, radius))
        } else {
            Some(CreateRectRgn(0, 0, w, h))
        };
        let _ = SetWindowRgn(hwnd, region, true);

        // Clip EVERY child window (the WebView2 lives in a child HWND) to the
        // SAME rounded shape. The WebView2 renders an opaque rectangle; if its
        // DirectComposition surface ignores the parent region, its white
        // corners show outside the rounded panel. Giving each child its own
        // rounded region clips that surface directly.
        let mut child: Option<HWND> = None;
        loop {
            child = match FindWindowExW(Some(hwnd), child, None, None) {
                Ok(h) => Some(h),
                Err(_) => break,
            };
            let Some(c) = child else { break };
            let child_region = if rounded {
                CreateRoundRectRgn(0, 0, w, h, radius, radius)
            } else {
                CreateRectRgn(0, 0, w, h)
            };
            let _ = SetWindowRgn(c, Some(child_region), true);
        }
    }
    true
}

/// Set the native Windows 11 corner preference so "Sharp" is truly square
/// (no OS-rounded corners) and "Rounded" matches our CSS radius without
/// double-rounding artifacts at the transparent window edges.
pub fn set_window_corner_preference(win: &tauri::WebviewWindow, rounded: bool) {
    const DWMWCP_DONOTROUND: i32 = 1;
    const DWMWCP_ROUND: i32 = 2;
    let handle = match win.window_handle() {
        Ok(h) => h,
        Err(_) => return,
    };
    let hwnd = match handle.as_raw() {
        RawWindowHandle::Win32(h) => HWND(h.hwnd.get() as *mut _),
        _ => return,
    };
    let pref: i32 = if rounded { DWMWCP_ROUND } else { DWMWCP_DONOTROUND };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const i32 as *const std::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

/// Sets the top-level window opacity using Win32 layered-window APIs.
/// (Tauri 2.x does not expose an opacity API on Windows.)
pub fn set_window_opacity(win: &tauri::WebviewWindow, opacity: f64) {
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    set_native_alpha(win, alpha);
}

fn set_native_alpha(win: &tauri::WebviewWindow, alpha: u8) {
    let handle = match win.window_handle() {
        Ok(h) => h,
        Err(_) => return,
    };
    let hwnd = match handle.as_raw() {
        RawWindowHandle::Win32(h) => HWND(h.hwnd.get() as *mut _),
        _ => return,
    };
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as i32);
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
    }
    CURRENT_ALPHA.store(alpha, Ordering::SeqCst);
}

/// Focus/unfocus dimming: keep the native alpha fixed at the user's setting
/// and dim the WebView CONTENT via a `focus-opacity` event instead. Changing
/// the native layered alpha (SetLayeredWindowAttributes) on every focus change
/// can make DWM/tao re-draw the non-client frame — that is the title-bar ghost
/// that appears on blur. Content opacity never touches the native frame.
pub fn apply_focus_opacity(app: &AppHandle, focused: bool, settings: &AppSettings) {
    let Some(win) = main_window(app) else {
        return;
    };
    set_window_opacity(&win, settings.opacity);
    if !settings.always_on_top {
        let _ = app.emit("focus-opacity", 1.0_f64);
        return;
    }
    let base = settings.opacity.clamp(0.0, 1.0);
    let target = if focused {
        base
    } else if base > 0.95 {
        0.90
    } else {
        (base - 0.05).max(0.60)
    };
    let ratio = if base > 0.0 { (target / base).clamp(0.0, 1.0) } else { 1.0 };
    let _ = app.emit("focus-opacity", ratio);
}

/// Dump the main window's style AND every top-level window owned by this
/// process (debugging the blur ghost): the ghost may come from a hidden second
/// frame/title window that renders behind the panel.
pub fn dump_style(win: &tauri::WebviewWindow, tag: &str) {
    let handle = match win.window_handle() {
        Ok(h) => h,
        Err(_) => return,
    };
    let hwnd = match handle.as_raw() {
        RawWindowHandle::Win32(h) => HWND(h.hwnd.get() as *mut _),
        _ => return,
    };
    let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) };
    let ex = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) };
    let mut ncrender: i32 = -1;
    let _ = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_ENABLED,
            &mut ncrender as *mut i32 as *mut std::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        )
    };
    let mut corner: i32 = -1;
    let _ = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &mut corner as *mut i32 as *mut std::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        )
    };
    crate::logging::info(&format!(
        "focus-style[{tag}] main_style=0x{style:08X} ex=0x{ex:08X} layered={} ncrender={ncrender} corner={corner}",
        ex & WS_EX_LAYERED.0 as i32 != 0
    ));
    let pid = std::process::id() as u32;
    unsafe {
        let mut h = GetWindow(hwnd, GW_HWNDFIRST).unwrap_or_default();
        while !h.0.is_null() {
            let mut wpid = 0u32;
            let _ = GetWindowThreadProcessId(h, Some(&mut wpid as *mut u32));
            if wpid == pid {
                let mut title = [0u16; 256];
                let tn = GetWindowTextW(h, &mut title);
                let t = String::from_utf16_lossy(&title[..tn.max(0) as usize]);
                let mut cls = [0u16; 128];
                let cn = GetClassNameW(h, &mut cls);
                let c = String::from_utf16_lossy(&cls[..cn.max(0) as usize]);
                let mut r = RECT::default();
                let _ = GetWindowRect(h, &mut r);
                let st = GetWindowLongW(h, GWL_STYLE);
                let xe = GetWindowLongW(h, GWL_EXSTYLE);
                let vis = IsWindowVisible(h).as_bool();
                crate::logging::info(&format!(
                    "winlist[{tag}] hwnd={h:?} class='{c}' title='{t}' vis={vis} rect=({},{})-({},{}) style=0x{st:08X} ex=0x{xe:08X}",
                    r.left, r.top, r.right, r.bottom
                ));
            }
            h = GetWindow(h, GW_HWNDNEXT).unwrap_or_default();
        }
    }
}
