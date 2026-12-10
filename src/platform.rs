//! Win32 desktop window host for MarkOne hosting `WebView2Host` and `AppBackend`.

#![allow(non_snake_case, dead_code)]

use std::ffi::{c_char, c_void};
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::ptr::{null, null_mut};

use o3gui::clipboard;
use o3gui::filedialog::FileDialog;
use o3gui::svg::SvgScene;
use o3gui::webview::win32_wv2::to_wide_nul;

use crate::backend::{AppBackend, HostActions};
use crate::config::AppConfig;
use crate::ui_assets;
use crate::webview_host::{WM_APP_IPC, WebView2Host};

type BOOL = i32;
type DWORD = u32;
type HWND = *mut c_void;
type HINSTANCE = *mut c_void;
type HMENU = *mut c_void;
type HICON = *mut c_void;
type HBITMAP = *mut c_void;
type HDC = *mut c_void;
type LRESULT = isize;
type LPARAM = isize;
type WPARAM = usize;
type UINT = u32;
type LONG = i32;
type WORD = u16;
type HKEY = *mut c_void;

#[repr(C)]
struct POINT {
    x: LONG,
    y: LONG,
}

#[repr(C)]
struct RECT {
    left: LONG,
    top: LONG,
    right: LONG,
    bottom: LONG,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: UINT,
    wParam: WPARAM,
    lParam: LPARAM,
    time: DWORD,
    pt: POINT,
}

#[repr(C)]
struct WNDCLASSEXW {
    cbSize: UINT,
    style: UINT,
    lpfnWndProc: Option<unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT>,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: HINSTANCE,
    hIcon: HICON,
    hCursor: *mut c_void,
    hbrBackground: *mut c_void,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
    hIconSm: HICON,
}

#[repr(C)]
struct ICONINFO {
    fIcon: BOOL,
    xHotspot: DWORD,
    yHotspot: DWORD,
    hbmMask: HBITMAP,
    hbmColor: HBITMAP,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(wc: *const WNDCLASSEXW) -> WORD;
    fn CreateWindowExW(
        dwExStyle: DWORD,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: DWORD,
        x: i32,
        y: i32,
        nWidth: i32,
        nHeight: i32,
        hWndParent: HWND,
        hMenu: HMENU,
        hInstance: HINSTANCE,
        lpParam: *mut c_void,
    ) -> HWND;
    fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> BOOL;
    fn UpdateWindow(hWnd: HWND) -> BOOL;
    fn GetMessageW(lpMsg: *mut c_void, hWnd: HWND, wMsgFilterMin: UINT, wMsgFilterMax: UINT) -> BOOL;
    fn TranslateMessage(lpMsg: *const c_void) -> BOOL;
    fn DispatchMessageW(lpMsg: *const c_void) -> LRESULT;
    fn DefWindowProcW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    fn PostQuitMessage(nExitCode: i32);
    fn SetWindowLongPtrW(hWnd: HWND, nIndex: i32, dwNewLong: isize) -> isize;
    fn GetWindowLongPtrW(hWnd: HWND, nIndex: i32) -> isize;
    fn LoadCursorW(hInstance: HINSTANCE, lpCursorName: usize) -> *mut c_void;
    fn GetClientRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
    fn SetWindowTextW(hWnd: HWND, lpString: *const u16) -> BOOL;
    fn CreateIconIndirect(piconinfo: *const ICONINFO) -> HICON;
    fn DestroyIcon(hIcon: HICON) -> BOOL;
    fn MessageBoxW(hWnd: HWND, lpText: *const u16, lpCaption: *const u16, uType: UINT) -> i32;
    fn SetProcessDPIAware() -> BOOL;
    fn SetWindowPos(
        hWnd: HWND,
        hWndInsertAfter: HWND,
        X: i32,
        Y: i32,
        cx: i32,
        cy: i32,
        uFlags: UINT,
    ) -> BOOL;
    fn SystemParametersInfoW(
        uiAction: UINT,
        uiParam: UINT,
        pvParam: *mut c_void,
        fWinIni: UINT,
    ) -> BOOL;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateBitmap(nWidth: i32, nHeight: i32, nPlanes: UINT, nBitCount: UINT, lpBits: *const c_void) -> HBITMAP;
    fn DeleteObject(ho: *mut c_void) -> BOOL;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(lpModuleName: *const u16) -> HINSTANCE;
    fn GetProcAddress(hModule: HINSTANCE, lpProcName: *const c_char) -> *const c_void;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: HWND,
        dwAttribute: DWORD,
        pvAttribute: *const c_void,
        cbAttribute: DWORD,
    ) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        hwnd: HWND,
        lpOperation: *const u16,
        lpFile: *const u16,
        lpParameters: *const u16,
        lpDirectory: *const u16,
        nShowCmd: i32,
    ) -> isize;
    fn SHChangeNotify(wEventId: i32, uFlags: UINT, dwItem1: *const c_void, dwItem2: *const c_void);
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegCreateKeyExW(
        hKey: HKEY,
        lpSubKey: *const u16,
        Reserved: DWORD,
        lpClass: *mut u16,
        dwOptions: DWORD,
        samDesired: DWORD,
        lpSecurityAttributes: *const c_void,
        phkResult: *mut HKEY,
        lpdwDisposition: *mut DWORD,
    ) -> i32;
    fn RegSetValueExW(
        hKey: HKEY,
        lpValueName: *const u16,
        Reserved: DWORD,
        dwType: DWORD,
        lpData: *const u8,
        cbData: DWORD,
    ) -> i32;
    fn RegCloseKey(hKey: HKEY) -> i32;
}

const WS_OVERLAPPEDWINDOW: DWORD = 0x00CF_0000;
const WS_VISIBLE: DWORD = 0x1000_0000;
const CW_USEDEFAULT: i32 = 0x8000_0000_u32 as i32;
const SW_SHOW: i32 = 5;
const WM_DESTROY: UINT = 0x0002;
const WM_MOVE: UINT = 0x0003;
const WM_SIZE: UINT = 0x0005;
const WM_SETFOCUS: UINT = 0x0007;
const WM_DPICHANGED: UINT = 0x02E0;
const SWP_NOZORDER: UINT = 0x0004;
const SWP_NOACTIVATE: UINT = 0x0010;
const SPI_GETWORKAREA: UINT = 0x0030;
const IDC_ARROW: usize = 32512;
const GWLP_USERDATA: i32 = -21;
const DWMWA_USE_IMMERSIVE_DARK_MODE: DWORD = 20;
const DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1: DWORD = 19;
const HKEY_CURRENT_USER: HKEY = 0x8000_0001_usize as HKEY;
const KEY_WRITE: DWORD = 0x20006;
const REG_SZ: DWORD = 1;
const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;
const SHCNF_IDLIST: UINT = 0x0000;

fn enable_dpi_awareness() {
    let user32_w = to_wide_nul("user32.dll");
    let user32 = unsafe { GetModuleHandleW(user32_w.as_ptr()) };
    if !user32.is_null() {
        let proc = unsafe {
            GetProcAddress(
                user32,
                b"SetProcessDpiAwarenessContext\0".as_ptr() as *const c_char,
            )
        };
        if !proc.is_null() {
            type SetDpiCtxFn = unsafe extern "system" fn(*mut c_void) -> BOOL;
            let set_ctx: SetDpiCtxFn = unsafe { std::mem::transmute(proc) };
            // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = (HANDLE)-4
            if unsafe { set_ctx((-4_isize) as *mut c_void) } != 0 {
                return;
            }
        }
    }
    unsafe {
        SetProcessDPIAware();
    }
}

fn system_dpi() -> u32 {
    let user32_w = to_wide_nul("user32.dll");
    let user32 = unsafe { GetModuleHandleW(user32_w.as_ptr()) };
    if !user32.is_null() {
        let proc = unsafe {
            GetProcAddress(user32, b"GetDpiForSystem\0".as_ptr() as *const c_char)
        };
        if !proc.is_null() {
            type GetDpiFn = unsafe extern "system" fn() -> UINT;
            let get_dpi: GetDpiFn = unsafe { std::mem::transmute(proc) };
            let dpi = unsafe { get_dpi() };
            if dpi >= 96 {
                return dpi;
            }
        }
    }
    96
}

fn hicon_from_svg(svg_xml: &str, size: u32) -> HICON {
    let Ok(mut scene) = SvgScene::from_svg(svg_xml, size, size) else {
        return null_mut();
    };
    scene.render();
    let fb = scene.framebuffer();
    let expected = (size * size) as usize;
    if fb.len() != expected {
        return null_mut();
    }
    let color_bmp = unsafe {
        CreateBitmap(
            size as i32,
            size as i32,
            1,
            32,
            fb.as_ptr() as *const c_void,
        )
    };
    let mask_stride = ((size as usize + 15) / 16) * 2;
    let mask_bits = vec![0u8; mask_stride * size as usize];
    let mask_bmp = unsafe {
        CreateBitmap(
            size as i32,
            size as i32,
            1,
            1,
            mask_bits.as_ptr() as *const c_void,
        )
    };
    if color_bmp.is_null() || mask_bmp.is_null() {
        if !color_bmp.is_null() {
            unsafe { DeleteObject(color_bmp) };
        }
        if !mask_bmp.is_null() {
            unsafe { DeleteObject(mask_bmp) };
        }
        return null_mut();
    }
    let info = ICONINFO {
        fIcon: 1,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask_bmp,
        hbmColor: color_bmp,
    };
    let hicon = unsafe { CreateIconIndirect(&info) };
    unsafe {
        DeleteObject(color_bmp);
        DeleteObject(mask_bmp);
    }
    hicon
}

fn create_app_icon(size: u32) -> HICON {
    let raw_blk = include_str!("../assets/MarkOne_Logo_blk.svg");
    let path_tag = raw_blk
        .find("<path")
        .and_then(|start| raw_blk[start..].find("/>").map(|end| &raw_blk[start..start + end + 2]))
        .unwrap_or("");
    // Wrap the 36x28 black M1 glyph centered on a crisp white rounded badge (40x40 viewBox)
    let svg_xml = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40"><rect x="1" y="1" width="38" height="38" rx="6" ry="6" fill="#ffffff"/><g transform="translate(2, 6)" fill="#000000">{path_tag}</g></svg>"##
    );
    hicon_from_svg(&svg_xml, size)
}

fn create_exe_icon(size: u32) -> HICON {
    hicon_from_svg(include_str!("../assets/MarkOne_icon.svg"), size)
}

struct Win32HostActions {
    hwnd: HWND,
}

impl HostActions for Win32HostActions {
    fn pick_open_file(&mut self) -> Result<Option<PathBuf>, String> {
        FileDialog::open("Open Markdown")
            .parent(self.hwnd)
            .filter("Markdown Files", &["*.md", "*.markdown", "*.txt"])
            .filter("All Files", &["*.*"])
            .show()
            .map_err(|e| format!("Open dialog failed: {e:?}"))
    }

    fn pick_save_file(
        &mut self,
        title: &str,
        filter_label: &str,
        filter_ext: &str,
        default_name: &str,
    ) -> Result<Option<PathBuf>, String> {
        FileDialog::save(title)
            .parent(self.hwnd)
            .filter(filter_label, &[filter_ext])
            .filter("All Files", &["*.*"])
            .file_name(default_name)
            .show()
            .map_err(|e| format!("Save dialog failed: {e:?}"))
    }

    fn set_clipboard_text(&mut self, text: &str) -> Result<(), String> {
        clipboard::set_text(text).map_err(|e| format!("Clipboard write failed: {e:?}"))
    }

    fn get_clipboard_text(&mut self) -> Option<String> {
        clipboard::get_text()
    }

    fn set_window_title(&mut self, title: &str) {
        let wide = to_wide_nul(title);
        unsafe { SetWindowTextW(self.hwnd, wide.as_ptr()) };
    }

    fn set_dark_titlebar(&mut self, dark: bool) {
        let val: BOOL = if dark { 1 } else { 0 };
        unsafe {
            let hr = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &val as *const BOOL as *const c_void,
                size_of::<BOOL>() as DWORD,
            );
            if hr < 0 {
                let _ = DwmSetWindowAttribute(
                    self.hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1,
                    &val as *const BOOL as *const c_void,
                    size_of::<BOOL>() as DWORD,
                );
            }
        }
    }

    fn spawn_new_instance(&mut self) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| format!("Failed to locate executable: {e}"))?;
        std::process::Command::new(exe)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open new window: {e}"))
    }

    fn spawn_instance_with_file(&mut self, path: &std::path::Path) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| format!("Failed to locate executable: {e}"))?;
        std::process::Command::new(exe)
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open file in new window: {e}"))
    }

    fn register_default_md_app(&mut self) -> Result<String, String> {
        let exe = std::env::current_exe().map_err(|e| format!("Failed to locate executable: {e}"))?;
        let exe_str = exe.to_string_lossy();
        let cmd_val = format!("\"{exe_str}\" \"%1\"");

        reg_set_sz(r"Software\Classes\.md", "", "MarkOne.Markdown")?;
        reg_set_sz(r"Software\Classes\.markdown", "", "MarkOne.Markdown")?;
        reg_set_sz(r"Software\Classes\MarkOne.Markdown", "", "MarkOne Markdown Document")?;
        reg_set_sz(r"Software\Classes\MarkOne.Markdown\DefaultIcon", "", &format!("\"{exe_str}\",0"))?;
        reg_set_sz(r"Software\Classes\MarkOne.Markdown\shell\open\command", "", &cmd_val)?;

        unsafe {
            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, null(), null());
        }
        Ok("Registered MarkOne for .md and .markdown files!".into())
    }

    fn open_external_url(&mut self, url: &str) -> Result<(), String> {
        let trimmed = url.trim();
        if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
            return Err("Only http:// and https:// links can be opened externally.".into());
        }
        let op = to_wide_nul("open");
        let target = to_wide_nul(trimmed);
        let res = unsafe { ShellExecuteW(self.hwnd, op.as_ptr(), target.as_ptr(), null(), null(), SW_SHOW) };
        if res <= 32 {
            Err("Failed to launch default browser for link.".into())
        } else {
            Ok(())
        }
    }
}

fn reg_set_sz(subkey: &str, name: &str, value: &str) -> Result<(), String> {
    let subkey_w = to_wide_nul(subkey);
    let name_w = to_wide_nul(name);
    let val_w = to_wide_nul(value);
    let mut hkey: HKEY = null_mut();
    let rc = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey_w.as_ptr(),
            0,
            null_mut(),
            0,
            KEY_WRITE,
            null(),
            &mut hkey,
            null_mut(),
        )
    };
    if rc != 0 || hkey.is_null() {
        return Err(format!("Registry open failed for {subkey} (code {rc})"));
    }
    let byte_len = (val_w.len() * 2) as DWORD;
    let set_rc = unsafe {
        RegSetValueExW(
            hkey,
            if name.is_empty() { null() } else { name_w.as_ptr() },
            0,
            REG_SZ,
            val_w.as_ptr() as *const u8,
            byte_len,
        )
    };
    unsafe { RegCloseKey(hkey) };
    if set_rc != 0 {
        return Err(format!("Registry write failed for {subkey} (code {set_rc})"));
    }
    Ok(())
}

struct WindowState {
    hwnd: HWND,
    webview: WebView2Host,
    backend: AppBackend,
}

impl WindowState {
    fn drain_ipc(&mut self) {
        let mut actions = Win32HostActions { hwnd: self.hwnd };
        while let Some(raw) = self.webview.inbox.borrow_mut().pop_front() {
            if let Some(reply) = self.backend.handle_message(&raw, &mut actions) {
                let _ = self.webview.post_json(&reply);
            }
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowState;
        match msg {
            WM_APP_IPC => {
                if !state_ptr.is_null() {
                    (*state_ptr).drain_ipc();
                }
                0
            }
            WM_SIZE => {
                if !state_ptr.is_null() {
                    let w = (lparam & 0xFFFF) as u32;
                    let h = ((lparam >> 16) & 0xFFFF) as u32;
                    (*state_ptr).webview.set_bounds(w, h);
                }
                0
            }
            WM_MOVE => {
                if !state_ptr.is_null() {
                    (*state_ptr).webview.notify_parent_moved();
                }
                0
            }
            WM_SETFOCUS => {
                if !state_ptr.is_null() {
                    (*state_ptr).webview.focus();
                }
                0
            }
            WM_DPICHANGED => {
                if lparam != 0 {
                    let r = &*(lparam as *const RECT);
                    SetWindowPos(
                        hwnd,
                        null_mut(),
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

pub fn run(initial_file: Option<PathBuf>) -> Result<(), String> {
    enable_dpi_awareness();
    unsafe {
        let h_instance = GetModuleHandleW(null());
        let class_name = to_wide_nul("MarkOneWindowClass");
        let window_title = to_wide_nul("MarkOne");
        let app_icon_lg = create_exe_icon(32);
        let app_icon_sm = create_app_icon(16);

        let mut wc: WNDCLASSEXW = zeroed();
        wc.cbSize = size_of::<WNDCLASSEXW>() as UINT;
        wc.lpfnWndProc = Some(wnd_proc);
        wc.hInstance = h_instance;
        wc.hIcon = app_icon_lg;
        wc.hIconSm = app_icon_sm;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.lpszClassName = class_name.as_ptr();

        if RegisterClassExW(&wc) == 0 {
            return Err("RegisterClassExW failed".into());
        }

        let dpi = system_dpi() as f32;
        let scale = dpi / 96.0;
        let mut init_w = (1480.0 * scale).round() as i32;
        let mut init_h = (860.0 * scale).round() as i32;
        let mut wa: RECT = zeroed();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut wa) as *mut c_void, 0) != 0 {
            let max_w = (wa.right - wa.left - 32).max(800);
            let max_h = (wa.bottom - wa.top - 32).max(600);
            init_w = init_w.min(max_w);
            init_h = init_h.min(max_h);
        }

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            window_title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            init_w,
            init_h,
            null_mut(),
            null_mut(),
            h_instance,
            null_mut(),
        );
        if hwnd.is_null() {
            return Err("CreateWindowExW failed".into());
        }

        let mut rc: RECT = zeroed();
        GetClientRect(hwnd, &mut rc);
        let cw = (rc.right - rc.left).max(1) as u32;
        let ch = (rc.bottom - rc.top).max(1) as u32;

        let backend = AppBackend::new(AppConfig::default_config_path(), initial_file);
        let mut actions = Win32HostActions { hwnd };
        actions.set_dark_titlebar(backend.config.theme_dark);

        let webview = match WebView2Host::create(hwnd, cw, ch) {
            Ok(wv) => wv,
            Err(e) => {
                let err_w = to_wide_nul(&e);
                let cap_w = to_wide_nul("MarkOne Startup Error");
                MessageBoxW(hwnd, err_w.as_ptr(), cap_w.as_ptr(), 0x10);
                return Err(e);
            }
        };

        let html = ui_assets::build_ui_html();

        let state = Box::new(WindowState {
            hwnd,
            webview,
            backend,
        });
        let state_ptr = Box::into_raw(state);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);

        (*state_ptr).webview.navigate_to_string(&html)?;
        (*state_ptr).drain_ipc();

        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);

        let mut msg: MSG = zeroed();
        let msg_ptr = (&raw mut msg) as *mut c_void;
        while GetMessageW(msg_ptr, null_mut(), 0, 0) > 0 {
            TranslateMessage(msg_ptr as *const c_void);
            DispatchMessageW(msg_ptr as *const c_void);
        }

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(Box::from_raw(state_ptr));
        if !app_icon_lg.is_null() {
            DestroyIcon(app_icon_lg);
        }
        if !app_icon_sm.is_null() {
            DestroyIcon(app_icon_sm);
        }
        Ok(())
    }
}
