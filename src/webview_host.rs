//! Win32 WebView2 host built on `o3gui::webview::win32_wv2` COM bindings.
//! Queues incoming `WebMessageReceived` JSON payloads and posts `WM_APP_IPC`
//! to the parent `HWND` so modal file dialogs never run inside a COM callback.

#![allow(non_snake_case, dead_code)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::{c_char, c_void};
use std::path::PathBuf;
use std::ptr;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use o3gui::webview::win32_wv2::{
    CreateCoreWebView2EnvironmentWithOptionsFn, EnvCompletedHandler,
    ICoreWebView2, ICoreWebView2Controller,
    ICoreWebView2CreateCoreWebView2ControllerCompletedHandler,
    ICoreWebView2CreateCoreWebView2ControllerCompletedHandlerVtbl, ICoreWebView2Environment,
    ICoreWebView2WebMessageReceivedEventHandler, IUnknownVtbl, RECT, WebMessageReceivedHandler,
    to_wide_nul,
};

pub const WM_APP_IPC: u32 = 0x8001;

type BOOL = i32;
type DWORD = u32;
type HWND = *mut c_void;
type HMODULE = *mut c_void;
type HRESULT = i32;
type LPARAM = isize;
type WPARAM = usize;
type UINT = u32;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct EventRegistrationToken {
    value: i64,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: UINT,
    wParam: WPARAM,
    lParam: LPARAM,
    time: DWORD,
    pt_x: i32,
    pt_y: i32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(lpLibFileName: *const u16) -> HMODULE;
    fn GetProcAddress(hModule: HMODULE, lpProcName: *const c_char) -> *const c_void;
    fn FreeLibrary(hLibModule: HMODULE) -> BOOL;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn PostMessageW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> BOOL;
    fn PeekMessageW(
        lpMsg: *mut c_void,
        hWnd: HWND,
        wMsgFilterMin: UINT,
        wMsgFilterMax: UINT,
        wRemoveMsg: UINT,
    ) -> BOOL;
    fn TranslateMessage(lpMsg: *const c_void) -> BOOL;
    fn DispatchMessageW(lpMsg: *const c_void) -> isize;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(pvReserved: *mut c_void, dwCoInit: DWORD) -> HRESULT;
    fn CoUninitialize();
}

const COINIT_APARTMENTTHREADED: DWORD = 0x2;
const PM_REMOVE: UINT = 0x0001;
const COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC: i32 = 0;

struct ComStaGuard {
    should_uninit: bool,
}

impl ComStaGuard {
    fn init() -> Result<Self, String> {
        let hr = unsafe { CoInitializeEx(ptr::null_mut(), COINIT_APARTMENTTHREADED) };
        if hr >= 0 {
            Ok(Self { should_uninit: true })
        } else if hr == -2147417850_i32 {
            // RPC_E_CHANGED_MODE (already initialized)
            Ok(Self {
                should_uninit: false,
            })
        } else {
            Err(format!("CoInitializeEx failed: 0x{hr:08x}"))
        }
    }
}

impl Drop for ComStaGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

fn find_loader_dll_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            paths.push(dir.join("WebView2Loader.dll"));
        }
    }
    paths.push(PathBuf::from("WebView2Loader.dll"));
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        paths.push(PathBuf::from(&local).join("PowerToys").join("WebView2Loader.dll"));
    }
    paths.push(PathBuf::from(
        r"C:\Program Files\Common Files\Adobe\Microsoft\EdgeWebView\WebView2Loader.dll",
    ));
    paths.push(PathBuf::from(
        r"C:\Program Files\Logi\LogiPluginService\WebView2Loader.dll",
    ));
    paths
}

fn user_data_folder() -> String {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if !local.trim().is_empty() {
            return PathBuf::from(local)
                .join("MarkOne")
                .join("WebView2")
                .to_string_lossy()
                .to_string();
        }
    }
    std::env::temp_dir()
        .join("MarkOne_WebView2")
        .to_string_lossy()
        .to_string()
}

#[derive(Default)]
struct ReadySlots {
    controller: Option<*mut ICoreWebView2Controller>,
    webview: Option<*mut ICoreWebView2>,
    hr: HRESULT,
}

unsafe impl Send for ReadySlots {}

#[repr(C)]
struct CtrlCompletedHandler {
    lpVtbl: *const ICoreWebView2CreateCoreWebView2ControllerCompletedHandlerVtbl,
    ref_count: std::sync::atomic::AtomicU32,
    on_ready: std::cell::UnsafeCell<Option<Box<dyn FnMut(HRESULT, *mut ICoreWebView2Controller)>>>,
}

static CTRL_VTBL: ICoreWebView2CreateCoreWebView2ControllerCompletedHandlerVtbl =
    ICoreWebView2CreateCoreWebView2ControllerCompletedHandlerVtbl {
        base: IUnknownVtbl {
            QueryInterface: ctrl_qi,
            AddRef: ctrl_addref,
            Release: ctrl_release,
        },
        Invoke: ctrl_invoke,
    };

impl CtrlCompletedHandler {
    fn new(
        on_ready: Box<dyn FnMut(HRESULT, *mut ICoreWebView2Controller)>,
    ) -> *mut ICoreWebView2CreateCoreWebView2ControllerCompletedHandler {
        let boxed = Box::new(Self {
            lpVtbl: &CTRL_VTBL,
            ref_count: std::sync::atomic::AtomicU32::new(1),
            on_ready: std::cell::UnsafeCell::new(Some(on_ready)),
        });
        Box::into_raw(boxed) as *mut ICoreWebView2CreateCoreWebView2ControllerCompletedHandler
    }
}

unsafe extern "system" fn ctrl_qi(
    this: *mut c_void,
    riid: *const o3gui::webview::win32_wv2::Guid,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if ppv.is_null() {
        return -2147467261_i32; // E_POINTER
    }
    unsafe { *ppv = ptr::null_mut() };
    if this.is_null() || riid.is_null() {
        return -2147467262_i32; // E_NOINTERFACE
    }
    let iid = unsafe { *riid };
    if iid == o3gui::webview::win32_wv2::IID_IUNKNOWN
        || iid == o3gui::webview::win32_wv2::IID_ICOREWEBVIEW2_CREATE_CONTROLLER_COMPLETED_HANDLER
    {
        unsafe {
            *ppv = this;
            ctrl_addref(this);
        }
        0
    } else {
        -2147467262_i32
    }
}

unsafe extern "system" fn ctrl_addref(this: *mut c_void) -> u32 {
    if this.is_null() {
        return 0;
    }
    let h = unsafe { &*(this as *const CtrlCompletedHandler) };
    h.ref_count.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1
}

unsafe extern "system" fn ctrl_release(this: *mut c_void) -> u32 {
    if this.is_null() {
        return 0;
    }
    let h = unsafe { &*(this as *const CtrlCompletedHandler) };
    let rem = h.ref_count.fetch_sub(1, std::sync::atomic::Ordering::AcqRel) - 1;
    if rem == 0 {
        drop(unsafe { Box::from_raw(this as *mut CtrlCompletedHandler) });
    }
    rem
}

unsafe extern "system" fn ctrl_invoke(
    this: *mut ICoreWebView2CreateCoreWebView2ControllerCompletedHandler,
    error_code: HRESULT,
    created_controller: *mut ICoreWebView2Controller,
) -> HRESULT {
    if this.is_null() {
        return -2147467261_i32;
    }
    let raw = this as *mut CtrlCompletedHandler;
    let cb_opt = unsafe { (*(*(&raw const (*raw).on_ready)).get()).take() };
    if let Some(mut cb) = cb_opt {
        cb(error_code, created_controller);
    }
    0
}

pub struct WebView2Host {
    _com: ComStaGuard,
    loader_module: HMODULE,
    controller: *mut ICoreWebView2Controller,
    webview: *mut ICoreWebView2,
    msg_handler: *mut ICoreWebView2WebMessageReceivedEventHandler,
    msg_token: EventRegistrationToken,
    pub inbox: Rc<RefCell<VecDeque<String>>>,
}

impl WebView2Host {
    pub fn create(parent: HWND, width: u32, height: u32) -> Result<Self, String> {
        let com = ComStaGuard::init()?;

        let mut module: HMODULE = ptr::null_mut();
        for candidate in find_loader_dll_paths() {
            let wide = to_wide_nul(&candidate.to_string_lossy());
            let m = unsafe { LoadLibraryW(wide.as_ptr()) };
            if !m.is_null() {
                module = m;
                break;
            }
        }
        if module.is_null() {
            return Err("WebView2Loader.dll could not be loaded. Ensure Microsoft Edge WebView2 Runtime is installed.".into());
        }

        let proc = unsafe {
            GetProcAddress(
                module,
                b"CreateCoreWebView2EnvironmentWithOptions\0".as_ptr() as *const c_char,
            )
        };
        if proc.is_null() {
            unsafe { FreeLibrary(module) };
            return Err("CreateCoreWebView2EnvironmentWithOptions not found in WebView2Loader.dll".into());
        }
        let create_env_fn: CreateCoreWebView2EnvironmentWithOptionsFn =
            unsafe { std::mem::transmute(proc) };

        let shared = Arc::new(Mutex::new(ReadySlots::default()));
        let shared_env = Arc::clone(&shared);
        let shared_ctrl = Arc::clone(&shared);
        let last_hr = Arc::new(std::sync::atomic::AtomicI32::new(0));

        let env_handler = EnvCompletedHandler::new(
            None,
            last_hr,
            Box::new(move |hr, env: *mut ICoreWebView2Environment| {
                if hr < 0 || env.is_null() {
                    if let Ok(mut g) = shared_env.lock() {
                        g.hr = hr;
                    }
                    return;
                }
                let shared_ctrl_inner = Arc::clone(&shared_ctrl);
                let ctrl_handler = CtrlCompletedHandler::new(
                    Box::new(move |chr, ctrl: *mut ICoreWebView2Controller| {
                        if chr < 0 || ctrl.is_null() {
                            if let Ok(mut g) = shared_ctrl_inner.lock() {
                                g.hr = chr;
                            }
                            return;
                        }
                        let mut wv: *mut ICoreWebView2 = ptr::null_mut();
                        let ghr = unsafe { ((*(*ctrl).lpVtbl).get_CoreWebView2)(ctrl, &mut wv) };
                        unsafe {
                            ((*(*ctrl).lpVtbl).base.AddRef)(ctrl as *mut c_void);
                        }
                        if let Ok(mut g) = shared_ctrl_inner.lock() {
                            g.hr = ghr;
                            g.controller = Some(ctrl);
                            g.webview = (!wv.is_null()).then_some(wv);
                        }
                    }),
                );
                let c_hr = unsafe {
                    ((*(*env).lpVtbl).CreateCoreWebView2Controller)(env, parent, ctrl_handler)
                };
                unsafe { ((*(*ctrl_handler).lpVtbl).base.Release)(ctrl_handler as *mut c_void) };
                if c_hr < 0 {
                    // already released above
                }
            }),
        );

        let udf = to_wide_nul(&user_data_folder());
        let hr = unsafe { create_env_fn(ptr::null(), udf.as_ptr(), ptr::null_mut(), env_handler) };
        unsafe { ((*(*env_handler).lpVtbl).base.Release)(env_handler as *mut c_void) };
        if hr < 0 {
            unsafe { FreeLibrary(module) };
            return Err(format!("CreateCoreWebView2EnvironmentWithOptions failed: 0x{hr:08x}"));
        }

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let done = shared
                .lock()
                .map(|g| g.controller.is_some() || g.hr < 0)
                .unwrap_or(true);
            if done || std::time::Instant::now() >= deadline {
                break;
            }
            let mut msg: MSG = unsafe { std::mem::zeroed() };
            let msg_ptr = (&raw mut msg) as *mut c_void;
            if unsafe { PeekMessageW(msg_ptr, ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
                unsafe {
                    TranslateMessage(msg_ptr as *const c_void);
                    DispatchMessageW(msg_ptr as *const c_void);
                }
            } else {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }

        let (controller, webview, init_hr) = {
            let g = shared.lock().map_err(|_| "WebView2 lock poisoned".to_string())?;
            (g.controller, g.webview, g.hr)
        };
        let (Some(controller), Some(webview)) = (controller, webview) else {
            unsafe { FreeLibrary(module) };
            return Err(format!(
                "WebView2 controller initialization timed out or failed (hr=0x{init_hr:08x})"
            ));
        };

        let bounds = RECT {
            left: 0,
            top: 0,
            right: width.max(1) as i32,
            bottom: height.max(1) as i32,
        };
        unsafe {
            let _ = ((*(*controller).lpVtbl).put_Bounds)(controller, bounds);
            let _ = ((*(*controller).lpVtbl).put_IsVisible)(controller, 1);
        }

        let inbox = Rc::new(RefCell::new(VecDeque::new()));
        let inbox_cb = Rc::clone(&inbox);
        let msg_handler = WebMessageReceivedHandler::new(
            None,
            Box::new(move |json_str| {
                inbox_cb.borrow_mut().push_back(json_str);
                unsafe {
                    PostMessageW(parent, WM_APP_IPC, 0, 0);
                }
            }),
        );
        let mut msg_token = EventRegistrationToken::default();
        let add_hr = unsafe {
            ((*(*webview).lpVtbl).add_WebMessageReceived)(
                webview,
                msg_handler,
                &mut msg_token as *mut EventRegistrationToken as *mut _,
            )
        };
        if add_hr < 0 {
            unsafe {
                ((*(*msg_handler).lpVtbl).base.Release)(msg_handler as *mut c_void);
            }
        }

        Ok(Self {
            _com: com,
            loader_module: module,
            controller,
            webview,
            msg_handler: if add_hr >= 0 { msg_handler } else { ptr::null_mut() },
            msg_token,
            inbox,
        })
    }

    pub fn navigate_to_string(&self, html: &str) -> Result<(), String> {
        let wide = to_wide_nul(html);
        let hr = unsafe { ((*(*self.webview).lpVtbl).NavigateToString)(self.webview, wide.as_ptr()) };
        if hr < 0 {
            Err(format!("NavigateToString failed: 0x{hr:08x}"))
        } else {
            Ok(())
        }
    }

    pub fn post_json(&self, json: &str) -> Result<(), String> {
        let wide = to_wide_nul(json);
        let hr =
            unsafe { ((*(*self.webview).lpVtbl).PostWebMessageAsJson)(self.webview, wide.as_ptr()) };
        if hr < 0 {
            Err(format!("PostWebMessageAsJson failed: 0x{hr:08x}"))
        } else {
            Ok(())
        }
    }

    pub fn set_bounds(&self, width: u32, height: u32) {
        if self.controller.is_null() {
            return;
        }
        let bounds = RECT {
            left: 0,
            top: 0,
            right: width.max(1) as i32,
            bottom: height.max(1) as i32,
        };
        unsafe {
            let _ = ((*(*self.controller).lpVtbl).put_Bounds)(self.controller, bounds);
        }
    }

    pub fn notify_parent_moved(&self) {
        if !self.controller.is_null() {
            unsafe {
                let _ = ((*(*self.controller).lpVtbl).NotifyParentWindowPositionChanged)(
                    self.controller,
                );
            }
        }
    }

    pub fn focus(&self) {
        if !self.controller.is_null() {
            unsafe {
                let _ = ((*(*self.controller).lpVtbl).MoveFocus)(
                    self.controller,
                    COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC,
                );
            }
        }
    }
}

impl Drop for WebView2Host {
    fn drop(&mut self) {
        if !self.webview.is_null() {
            if !self.msg_handler.is_null() {
                unsafe {
                    let token_arg: o3gui::webview::win32_wv2::EventRegistrationToken =
                        std::mem::transmute_copy(&self.msg_token);
                    let _ = ((*(*self.webview).lpVtbl).remove_WebMessageReceived)(
                        self.webview,
                        token_arg,
                    );
                    ((*(*self.msg_handler).lpVtbl).base.Release)(self.msg_handler as *mut c_void);
                }
                self.msg_handler = ptr::null_mut();
            }
            unsafe {
                ((*(*self.webview).lpVtbl).base.Release)(self.webview as *mut c_void);
            }
            self.webview = ptr::null_mut();
        }
        if !self.controller.is_null() {
            unsafe {
                let _ = ((*(*self.controller).lpVtbl).Close)(self.controller);
                ((*(*self.controller).lpVtbl).base.Release)(self.controller as *mut c_void);
            }
            self.controller = ptr::null_mut();
        }
        if !self.loader_module.is_null() {
            unsafe { FreeLibrary(self.loader_module) };
            self.loader_module = ptr::null_mut();
        }
    }
}
