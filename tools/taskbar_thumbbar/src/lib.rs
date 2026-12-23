#![allow(non_snake_case, non_camel_case_types)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::Duration;

type HWND = isize;
type HICON = isize;
type HBITMAP = isize;
type HDC = isize;
type HFONT = isize;
type HHOOK = isize;
type HINSTANCE = isize;
type HGDIOBJ = isize;
type HRESULT = i32;
type LRESULT = isize;
type WPARAM = usize;
type LPARAM = isize;
type UINT = u32;
type DWORD = u32;
type BOOL = i32;
type BSTR = *const u16;
type BYTE = u8;
type COLORREF = u32;

const GWLP_WNDPROC: i32 = -4;
const WM_COMMAND: UINT = 0x0111;
const WM_QUIT: UINT = 0x0012;
const WM_MOUSEWHEEL: UINT = 0x020A;
const WM_TIMER: UINT = 0x0113;
const WM_APP: UINT = 0x8000;
const WM_SHOW_OVERLAY: UINT = WM_APP + 1;
const TIMER_HIDE_OVERLAY: usize = 1;
const THBN_CLICKED: u16 = 0x1800;
const WH_MOUSE_LL: i32 = 14;
const GA_ROOT: UINT = 2;
const WHEEL_DELTA: i32 = 120;

const WS_POPUP: DWORD = 0x8000_0000;
const WS_EX_LAYERED: DWORD = 0x0008_0000;
const WS_EX_TRANSPARENT: DWORD = 0x0000_0020;
const WS_EX_TOOLWINDOW: DWORD = 0x0000_0080;
const WS_EX_TOPMOST: DWORD = 0x0000_0008;
const WS_EX_NOACTIVATE: DWORD = 0x0800_0000;
const HWND_TOPMOST: HWND = -1;
const SWP_NOACTIVATE: UINT = 0x0010;
const SW_HIDE: i32 = 0;
const SW_SHOWNOACTIVATE: i32 = 4;
const ULW_ALPHA: DWORD = 0x02;
const AC_SRC_OVER: BYTE = 0x00;
const AC_SRC_ALPHA: BYTE = 0x01;
const FW_BOLD: i32 = 700;
const DEFAULT_CHARSET: DWORD = 1;
const OUT_DEFAULT_PRECIS: DWORD = 0;
const CLIP_DEFAULT_PRECIS: DWORD = 0;
const ANTIALIASED_QUALITY: DWORD = 4;
const DEFAULT_PITCH: DWORD = 0;
const TRANSPARENT: i32 = 1;
const DT_CENTER: UINT = 0x0000_0001;
const DT_VCENTER: UINT = 0x0000_0004;
const DT_SINGLELINE: UINT = 0x0000_0020;

const COINIT_APARTMENTTHREADED: DWORD = 0x2;
const CLSCTX_INPROC_SERVER: DWORD = 0x1;

const THB_ICON: DWORD = 0x2;
const THB_TOOLTIP: DWORD = 0x4;
const THB_FLAGS: DWORD = 0x8;
const THBF_ENABLED: DWORD = 0x0;

const BI_RGB: DWORD = 0;
const DIB_RGB_COLORS: UINT = 0;

pub const CMD_PREV: u32 = 1001;
pub const CMD_PLAY_PAUSE: u32 = 1002;
pub const CMD_NEXT: u32 = 1003;
pub const CMD_SEEK_BACK: u32 = 1004;
pub const CMD_SEEK_FORWARD: u32 = 1005;

#[repr(C)]
#[derive(Copy, Clone)]
struct GUID {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const CLSID_TASKBAR_LIST: GUID = GUID {
    data1: 0x56FDF344,
    data2: 0xFD6D,
    data3: 0x11d0,
    data4: [0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90],
};

const IID_ITASKBAR_LIST3: GUID = GUID {
    data1: 0xEA1AFB91,
    data2: 0x9E28,
    data3: 0x4B86,
    data4: [0x90, 0xE9, 0x9E, 0x9F, 0x8A, 0x5E, 0xEF, 0xAF],
};

const CLSID_CUI_AUTOMATION: GUID = GUID {
    data1: 0xFF48DBA4,
    data2: 0x60EF,
    data3: 0x4201,
    data4: [0xAA, 0x87, 0x54, 0x10, 0x3E, 0xEF, 0x59, 0x4E],
};

const IID_IUI_AUTOMATION: GUID = GUID {
    data1: 0x30CBE57D,
    data2: 0xD9D0,
    data3: 0x452A,
    data4: [0xAB, 0x13, 0x7A, 0xC5, 0xAC, 0x48, 0x25, 0xEE],
};

#[repr(C)]
struct THUMBBUTTON {
    dwMask: DWORD,
    iId: UINT,
    iBitmap: UINT,
    hIcon: HICON,
    szTip: [u16; 260],
    dwFlags: DWORD,
}

#[repr(C)]
struct BITMAPV5HEADER {
    bV5Size: DWORD,
    bV5Width: i32,
    bV5Height: i32,
    bV5Planes: u16,
    bV5BitCount: u16,
    bV5Compression: DWORD,
    bV5SizeImage: DWORD,
    bV5XPelsPerMeter: i32,
    bV5YPelsPerMeter: i32,
    bV5ClrUsed: DWORD,
    bV5ClrImportant: DWORD,
    bV5RedMask: DWORD,
    bV5GreenMask: DWORD,
    bV5BlueMask: DWORD,
    bV5AlphaMask: DWORD,
    bV5CSType: DWORD,
    bV5Endpoints: [i32; 9],
    bV5GammaRed: DWORD,
    bV5GammaGreen: DWORD,
    bV5GammaBlue: DWORD,
    bV5Intent: DWORD,
    bV5ProfileData: DWORD,
    bV5ProfileSize: DWORD,
    bV5Reserved: DWORD,
}

#[repr(C)]
struct ICONINFO {
    fIcon: BOOL,
    xHotspot: DWORD,
    yHotspot: DWORD,
    hbmMask: HBITMAP,
    hbmColor: HBITMAP,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct SIZE {
    cx: i32,
    cy: i32,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct BLENDFUNCTION {
    BlendOp: BYTE,
    BlendFlags: BYTE,
    SourceConstantAlpha: BYTE,
    AlphaFormat: BYTE,
}

#[repr(C)]
struct MSLLHOOKSTRUCT {
    pt: POINT,
    mouseData: DWORD,
    flags: DWORD,
    time: DWORD,
    dwExtraInfo: usize,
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
struct WNDCLASSW {
    style: UINT,
    lpfnWndProc: unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: HINSTANCE,
    hIcon: HICON,
    hCursor: isize,
    hbrBackground: isize,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
}

#[repr(C)]
struct ITaskbarList3Vtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    hr_init: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    add_tab: unsafe extern "system" fn(*mut c_void, HWND) -> HRESULT,
    delete_tab: unsafe extern "system" fn(*mut c_void, HWND) -> HRESULT,
    activate_tab: unsafe extern "system" fn(*mut c_void, HWND) -> HRESULT,
    set_active_alt: unsafe extern "system" fn(*mut c_void, HWND) -> HRESULT,
    mark_fullscreen_window: unsafe extern "system" fn(*mut c_void, HWND, BOOL) -> HRESULT,
    set_progress_value: unsafe extern "system" fn(*mut c_void, HWND, u64, u64) -> HRESULT,
    set_progress_state: unsafe extern "system" fn(*mut c_void, HWND, i32) -> HRESULT,
    register_tab: unsafe extern "system" fn(*mut c_void, HWND, HWND) -> HRESULT,
    unregister_tab: unsafe extern "system" fn(*mut c_void, HWND) -> HRESULT,
    set_tab_order: unsafe extern "system" fn(*mut c_void, HWND, HWND) -> HRESULT,
    set_tab_active: unsafe extern "system" fn(*mut c_void, HWND, HWND, DWORD) -> HRESULT,
    thumb_bar_add_buttons: unsafe extern "system" fn(*mut c_void, HWND, UINT, *const THUMBBUTTON) -> HRESULT,
    thumb_bar_update_buttons: unsafe extern "system" fn(*mut c_void, HWND, UINT, *const THUMBBUTTON) -> HRESULT,
    thumb_bar_set_image_list: unsafe extern "system" fn(*mut c_void, HWND, isize) -> HRESULT,
    set_overlay_icon: unsafe extern "system" fn(*mut c_void, HWND, HICON, *const u16) -> HRESULT,
    set_thumbnail_tooltip: unsafe extern "system" fn(*mut c_void, HWND, *const u16) -> HRESULT,
    set_thumbnail_clip: unsafe extern "system" fn(*mut c_void, HWND, *const c_void) -> HRESULT,
}

#[repr(C)]
struct ITaskbarList3 {
    vtbl: *const ITaskbarList3Vtbl,
}

// IUnknown vtable helper for raw COM vtable slots verified against UIAutomationClient.h
#[repr(C)]
struct RawComObject {
    vtbl: *const usize,
}

unsafe fn com_release(obj: *mut c_void) {
    if obj.is_null() {
        return;
    }
    let vtbl = (*(obj as *mut RawComObject)).vtbl;
    let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vtbl.add(2));
    release(obj);
}

unsafe fn uia_element_from_point(uia: *mut c_void, pt: POINT) -> *mut c_void {
    let vtbl = (*(uia as *mut RawComObject)).vtbl;
    // IUIAutomationVtbl[7] = ElementFromPoint
    let f: unsafe extern "system" fn(*mut c_void, POINT, *mut *mut c_void) -> HRESULT =
        std::mem::transmute(*vtbl.add(7));
    let mut elem: *mut c_void = std::ptr::null_mut();
    let hr = f(uia, pt, &mut elem);
    if hr >= 0 { elem } else { std::ptr::null_mut() }
}

unsafe fn uia_get_raw_view_walker(uia: *mut c_void) -> *mut c_void {
    let vtbl = (*(uia as *mut RawComObject)).vtbl;
    // IUIAutomationVtbl[16] = get_RawViewWalker
    let f: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT =
        std::mem::transmute(*vtbl.add(16));
    let mut walker: *mut c_void = std::ptr::null_mut();
    let hr = f(uia, &mut walker);
    if hr >= 0 { walker } else { std::ptr::null_mut() }
}

unsafe fn uia_walker_get_parent(walker: *mut c_void, elem: *mut c_void) -> *mut c_void {
    let vtbl = (*(walker as *mut RawComObject)).vtbl;
    // IUIAutomationTreeWalkerVtbl[3] = GetParentElement
    let f: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT =
        std::mem::transmute(*vtbl.add(3));
    let mut parent: *mut c_void = std::ptr::null_mut();
    let hr = f(walker, elem, &mut parent);
    if hr >= 0 { parent } else { std::ptr::null_mut() }
}

unsafe fn uia_elem_get_name(elem: *mut c_void) -> String {
    let vtbl = (*(elem as *mut RawComObject)).vtbl;
    // IUIAutomationElementVtbl[23] = get_CurrentName
    let f: unsafe extern "system" fn(*mut c_void, *mut BSTR) -> HRESULT =
        std::mem::transmute(*vtbl.add(23));
    let mut bstr: BSTR = std::ptr::null();
    let hr = f(elem, &mut bstr);
    if hr >= 0 && !bstr.is_null() {
        bstr_to_string(bstr)
    } else {
        String::new()
    }
}

unsafe fn uia_elem_get_rect(elem: *mut c_void) -> Option<RECT> {
    let vtbl = (*(elem as *mut RawComObject)).vtbl;
    // IUIAutomationElementVtbl[43] = get_CurrentBoundingRectangle
    let f: unsafe extern "system" fn(*mut c_void, *mut RECT) -> HRESULT =
        std::mem::transmute(*vtbl.add(43));
    let mut rect = RECT::default();
    let hr = f(elem, &mut rect);
    if hr >= 0 && rect.right > rect.left && rect.bottom > rect.top {
        Some(rect)
    } else {
        None
    }
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(pvReserved: *mut c_void, dwCoInit: DWORD) -> HRESULT;
    fn CoUninitialize();
    fn CoCreateInstance(
        rclsid: *const GUID,
        pUnkOuter: *mut c_void,
        dwClsContext: DWORD,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> HRESULT;
}

#[link(name = "oleaut32")]
extern "system" {
    fn SysStringLen(pbstr: BSTR) -> UINT;
    fn SysFreeString(bstrString: BSTR);
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> DWORD;
    fn GetModuleHandleW(lpModuleName: *const u16) -> HINSTANCE;
}

#[link(name = "user32")]
extern "system" {
    fn SetWindowLongPtrW(hWnd: HWND, nIndex: i32, dwNewLong: isize) -> isize;
    fn CallWindowProcW(lpPrevWndFunc: isize, hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    fn DefWindowProcW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    fn RegisterWindowMessageW(lpString: *const u16) -> UINT;
    fn RegisterClassW(lpWndClass: *const WNDCLASSW) -> u16;
    fn CreateWindowExW(
        dwExStyle: DWORD,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: DWORD,
        X: i32,
        Y: i32,
        nWidth: i32,
        nHeight: i32,
        hWndParent: HWND,
        hMenu: isize,
        hInstance: HINSTANCE,
        lpParam: *mut c_void,
    ) -> HWND;
    fn DestroyWindow(hWnd: HWND) -> BOOL;
    fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> BOOL;
    fn SetWindowPos(hWnd: HWND, hWndInsertAfter: HWND, X: i32, Y: i32, cx: i32, cy: i32, uFlags: UINT) -> BOOL;
    fn UpdateLayeredWindow(
        hWnd: HWND,
        hdcDst: HDC,
        pptDst: *const POINT,
        psize: *const SIZE,
        hdcSrc: HDC,
        pptSrc: *const POINT,
        crKey: COLORREF,
        pblend: *const BLENDFUNCTION,
        dwFlags: DWORD,
    ) -> BOOL;
    fn SetTimer(hWnd: HWND, nIDEvent: usize, uElapse: UINT, lpTimerFunc: isize) -> usize;
    fn KillTimer(hWnd: HWND, uIDEvent: usize) -> BOOL;
    fn GetDC(hWnd: HWND) -> HDC;
    fn ReleaseDC(hWnd: HWND, hDC: HDC) -> i32;
    fn CreateIconIndirect(piconinfo: *const ICONINFO) -> HICON;
    fn DestroyIcon(hIcon: HICON) -> BOOL;
    fn SetWindowsHookExW(
        idHook: i32,
        lpfn: unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT,
        hmod: HINSTANCE,
        dwThreadId: DWORD,
    ) -> HHOOK;
    fn UnhookWindowsHookEx(hhk: HHOOK) -> BOOL;
    fn CallNextHookEx(hhk: HHOOK, nCode: i32, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    fn GetMessageW(lpMsg: *mut MSG, hWnd: HWND, wMsgFilterMin: UINT, wMsgFilterMax: UINT) -> BOOL;
    fn TranslateMessage(lpMsg: *const MSG) -> BOOL;
    fn DispatchMessageW(lpMsg: *const MSG) -> LRESULT;
    fn PostThreadMessageW(idThread: DWORD, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> BOOL;
    fn PostMessageW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> BOOL;
    fn GetCursorPos(lpPoint: *mut POINT) -> BOOL;
    fn WindowFromPoint(Point: POINT) -> HWND;
    fn GetAncestor(hwnd: HWND, gaFlags: UINT) -> HWND;
    fn GetClassNameW(hWnd: HWND, lpClassName: *mut u16, nMaxCount: i32) -> i32;
    fn GetWindowTextW(hWnd: HWND, lpString: *mut u16, nMaxCount: i32) -> i32;
    fn GetWindowRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
    fn DrawTextW(hdc: HDC, lpchText: *const u16, cchText: i32, lprc: *mut RECT, format: UINT) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateDIBSection(
        hdc: HDC,
        pbmi: *const BITMAPV5HEADER,
        usage: UINT,
        ppvBits: *mut *mut c_void,
        hSection: isize,
        offset: DWORD,
    ) -> HBITMAP;
    fn CreateBitmap(nWidth: i32, nHeight: i32, nPlanes: UINT, nBitCount: UINT, lpBits: *const c_void) -> HBITMAP;
    fn CreateCompatibleDC(hdc: HDC) -> HDC;
    fn DeleteDC(hdc: HDC) -> BOOL;
    fn SelectObject(hdc: HDC, h: HGDIOBJ) -> HGDIOBJ;
    fn DeleteObject(ho: HGDIOBJ) -> BOOL;
    fn CreateFontW(
        cHeight: i32,
        cWidth: i32,
        cEscapement: i32,
        cOrientation: i32,
        cWeight: i32,
        bItalic: DWORD,
        bUnderline: DWORD,
        bStrikeOut: DWORD,
        iCharSet: DWORD,
        iOutPrecision: DWORD,
        iClipPrecision: DWORD,
        iQuality: DWORD,
        iPitchAndFamily: DWORD,
        pszFaceName: *const u16,
    ) -> HFONT;
    fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    fn SetTextColor(hdc: HDC, color: COLORREF) -> COLORREF;
}

static TARGET_HWND: AtomicIsize = AtomicIsize::new(0);
static OLD_WNDPROC: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_PTR: AtomicUsize = AtomicUsize::new(0);
static MSG_TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static PENDING_CMD: AtomicU32 = AtomicU32::new(0);
static NEED_REINIT: AtomicBool = AtomicBool::new(false);
static IS_PAUSED: AtomicBool = AtomicBool::new(false);
static BUTTONS_ADDED: AtomicBool = AtomicBool::new(false);

static WHEEL_STOP: AtomicBool = AtomicBool::new(false);
static WHEEL_STARTED: AtomicBool = AtomicBool::new(false);
static HOVER_IS_MPV_PREVIEW: AtomicBool = AtomicBool::new(false);
static WHEEL_ACCUM: AtomicI32 = AtomicI32::new(0);
static PENDING_WHEEL_STEPS: AtomicI32 = AtomicI32::new(0);
static HOOK_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static OVERLAY_HWND: AtomicIsize = AtomicIsize::new(0);
static OVERLAY_VOLUME: AtomicI32 = AtomicI32::new(0);
static PREVIEW_RECT: Mutex<RECT> = Mutex::new(RECT {
    left: 0,
    top: 0,
    right: 0,
    bottom: 0,
});
static WHEEL_THREADS: Mutex<Option<(JoinHandle<()>, JoinHandle<()>)>> = Mutex::new(None);

static ICON_PREV: AtomicIsize = AtomicIsize::new(0);
static ICON_PLAY: AtomicIsize = AtomicIsize::new(0);
static ICON_PAUSE: AtomicIsize = AtomicIsize::new(0);
static ICON_NEXT: AtomicIsize = AtomicIsize::new(0);
static ICON_SEEK_BACK: AtomicIsize = AtomicIsize::new(0);
static ICON_SEEK_FORWARD: AtomicIsize = AtomicIsize::new(0);

unsafe extern "system" fn custom_wndproc(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_COMMAND {
        let hi = ((wparam >> 16) & 0xFFFF) as u16;
        if hi == THBN_CLICKED {
            let cmd_id = (wparam & 0xFFFF) as u32;
            PENDING_CMD.store(cmd_id, Ordering::Release);
            return 0;
        }
    }

    let tb_created = MSG_TASKBAR_CREATED.load(Ordering::Relaxed);
    if tb_created != 0 && msg == tb_created {
        NEED_REINIT.store(true, Ordering::Release);
    }

    let old_proc = OLD_WNDPROC.load(Ordering::Acquire);
    if old_proc != 0 {
        CallWindowProcW(old_proc, hwnd, msg, wparam, lparam)
    } else {
        0
    }
}

unsafe extern "system" fn overlay_wndproc(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_SHOW_OVERLAY {
        let vol = OVERLAY_VOLUME.load(Ordering::Acquire);
        render_volume_overlay(hwnd, vol);
        SetTimer(hwnd, TIMER_HIDE_OVERLAY, 950, 0);
        return 0;
    }
    if msg == WM_TIMER && wparam == TIMER_HIDE_OVERLAY {
        KillTimer(hwnd, TIMER_HIDE_OVERLAY);
        ShowWindow(hwnd, SW_HIDE);
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn render_volume_overlay(hwnd: HWND, volume: i32) {
    let rect = match PREVIEW_RECT.lock() {
        Ok(g) => *g,
        Err(_) => return,
    };
    let card_w = rect.right - rect.left;
    let card_h = rect.bottom - rect.top;
    if card_w < 40 || card_h < 30 {
        return;
    }

    // Scale relative to standard 100% DPI thumbnail width so high-DPI displays keep proportions
    let scale = (card_w as f32 / 220.0).clamp(1.0, 2.0);
    let w = ((card_w * 7) / 10).clamp((126.0 * scale).round() as i32, (168.0 * scale).round() as i32);
    let h = (64.0 * scale).round() as i32;
    let gap = (84.0 * scale).round() as i32;
    let r = 10.0 * scale;
    let font_h = (42.0 * scale).round() as i32;

    let x = rect.left + (card_w - w) / 2;
    // Place above both the taskbar preview card and Windows' multi-line hover tooltip
    let mut y = rect.top - h - gap;
    if y < 8 {
        y = rect.bottom + (8.0 * scale).round() as i32;
    }

    let mut header: BITMAPV5HEADER = std::mem::zeroed();
    header.bV5Size = std::mem::size_of::<BITMAPV5HEADER>() as DWORD;
    header.bV5Width = w;
    header.bV5Height = -h; // top-down
    header.bV5Planes = 1;
    header.bV5BitCount = 32;
    header.bV5Compression = BI_RGB;
    header.bV5RedMask = 0x00FF_0000;
    header.bV5GreenMask = 0x0000_FF00;
    header.bV5BlueMask = 0x0000_00FF;
    header.bV5AlphaMask = 0xFF00_0000;

    let screen_dc = GetDC(0);
    let mem_dc = CreateCompatibleDC(screen_dc);
    let mut bg_bits: *mut c_void = std::ptr::null_mut();
    let hbm_bg = CreateDIBSection(screen_dc, &header, DIB_RGB_COLORS, &mut bg_bits, 0, 0);
    let mut txt_bits: *mut c_void = std::ptr::null_mut();
    let hbm_txt = CreateDIBSection(screen_dc, &header, DIB_RGB_COLORS, &mut txt_bits, 0, 0);
    if hbm_bg == 0 || bg_bits.is_null() || hbm_txt == 0 || txt_bits.is_null() {
        if hbm_bg != 0 {
            DeleteObject(hbm_bg);
        }
        if hbm_txt != 0 {
            DeleteObject(hbm_txt);
        }
        DeleteDC(mem_dc);
        ReleaseDC(0, screen_dc);
        return;
    }

    let count = (w * h) as usize;
    let bg_pixels = std::slice::from_raw_parts_mut(bg_bits as *mut u32, count);
    let txt_pixels = std::slice::from_raw_parts_mut(txt_bits as *mut u32, count);
    for p in txt_pixels.iter_mut() {
        *p = 0;
    }

    // Draw dark translucent rounded card with subtle white border
    let fw = w as f32;
    let fh = h as f32;
    for py in 0..h {
        for px in 0..w {
            let cx = (px as f32 + 0.5) - fw * 0.5;
            let cy = (py as f32 + 0.5) - fh * 0.5;
            let qx = cx.abs() - (fw * 0.5 - r);
            let qy = cy.abs() - (fh * 0.5 - r);
            let ox = qx.max(0.0);
            let oy = qy.max(0.0);
            let dist = (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r;
            if dist > 0.5 {
                bg_pixels[(py * w + px) as usize] = 0;
            } else {
                let cov = clamp01(0.5 - dist);
                let is_border = dist > -1.5;
                let (base_a, rgb) = if is_border { (0.45f32, 255u32) } else { (0.92f32, 16u32) };
                let alpha = cov * base_a;
                let a = (alpha * 255.0).round() as u32;
                let pr = (rgb as f32 * alpha).round() as u32;
                bg_pixels[(py * w + px) as usize] = (a << 24) | (pr << 16) | (pr << 8) | pr;
            }
        }
    }

    // Render crisp white text onto a separate zeroed DIB so GDI cannot clobber background alpha
    let old_bm = SelectObject(mem_dc, hbm_txt);
    let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
    let hfont = CreateFontW(
        -font_h,
        0,
        0,
        0,
        FW_BOLD,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        ANTIALIASED_QUALITY,
        DEFAULT_PITCH,
        face.as_ptr(),
    );
    let old_font = if hfont != 0 { SelectObject(mem_dc, hfont) } else { 0 };

    SetBkMode(mem_dc, TRANSPARENT);
    SetTextColor(mem_dc, 0x00FF_FFFF);
    let text: Vec<u16> = format!("{}%", volume).encode_utf16().collect();
    let mut text_rect = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    DrawTextW(mem_dc, text.as_ptr(), text.len() as i32, &mut text_rect, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

    // Porter-Duff source-over composite of white text mask onto dark rounded card
    for i in 0..count {
        let tp = txt_pixels[i];
        let tr = (tp >> 16) & 0xFF;
        let tg = (tp >> 8) & 0xFF;
        let tb = tp & 0xFF;
        let ta_u = tr.max(tg).max(tb);
        if ta_u == 0 {
            continue;
        }
        let ta = ta_u as f32 / 255.0;
        let bp = bg_pixels[i];
        let ba = ((bp >> 24) & 0xFF) as f32 / 255.0;
        let br = ((bp >> 16) & 0xFF) as f32;
        let bg = ((bp >> 8) & 0xFF) as f32;
        let bb = (bp & 0xFF) as f32;

        let out_a = ta + ba * (1.0 - ta);
        let out_r = (255.0 * ta + br * (1.0 - ta)).round().clamp(0.0, 255.0) as u32;
        let out_g = (255.0 * ta + bg * (1.0 - ta)).round().clamp(0.0, 255.0) as u32;
        let out_b = (255.0 * ta + bb * (1.0 - ta)).round().clamp(0.0, 255.0) as u32;
        let out_au = (out_a * 255.0).round().clamp(0.0, 255.0) as u32;
        bg_pixels[i] = (out_au << 24) | (out_r << 16) | (out_g << 8) | out_b;
    }

    SelectObject(mem_dc, hbm_bg);
    let pt_dst = POINT { x, y };
    let size = SIZE { cx: w, cy: h };
    let pt_src = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA,
    };
    UpdateLayeredWindow(hwnd, screen_dc, &pt_dst, &size, mem_dc, &pt_src, 0, &blend, ULW_ALPHA);
    SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);

    if hfont != 0 {
        SelectObject(mem_dc, old_font);
        DeleteObject(hfont);
    }
    SelectObject(mem_dc, old_bm);
    DeleteObject(hbm_bg);
    DeleteObject(hbm_txt);
    DeleteDC(mem_dc);
    ReleaseDC(0, screen_dc);
}

unsafe fn create_overlay_window() -> HWND {
    let class_name: Vec<u16> = "MpvThumbVolOverlay\0".encode_utf16().collect();
    let hinst = GetModuleHandleW(std::ptr::null());
    let wc = WNDCLASSW {
        style: 0,
        lpfnWndProc: overlay_wndproc,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: 0,
        hCursor: 0,
        hbrBackground: 0,
        lpszMenuName: std::ptr::null(),
        lpszClassName: class_name.as_ptr(),
    };
    RegisterClassW(&wc);
    CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
        class_name.as_ptr(),
        class_name.as_ptr(),
        WS_POPUP,
        0,
        0,
        140,
        64,
        0,
        0,
        hinst,
        std::ptr::null_mut(),
    )
}

unsafe extern "system" fn ll_mouse_proc(n_code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if n_code >= 0 && wparam == WM_MOUSEWHEEL as usize && HOVER_IS_MPV_PREVIEW.load(Ordering::Acquire) {
        let info = &*(lparam as *const MSLLHOOKSTRUCT);
        let delta = ((info.mouseData >> 16) & 0xFFFF) as i16 as i32;
        if delta != 0 {
            let total = WHEEL_ACCUM.fetch_add(delta, Ordering::AcqRel) + delta;
            let steps = total / WHEEL_DELTA;
            if steps != 0 {
                WHEEL_ACCUM.fetch_sub(steps * WHEEL_DELTA, Ordering::AcqRel);
                PENDING_WHEEL_STEPS.fetch_add(steps, Ordering::AcqRel);
            }
            return 1;
        }
    }
    CallNextHookEx(0, n_code, wparam, lparam)
}

unsafe fn get_window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

unsafe fn get_window_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

unsafe fn bstr_to_string(bstr: BSTR) -> String {
    if bstr.is_null() {
        return String::new();
    }
    let len = SysStringLen(bstr) as usize;
    let slice = std::slice::from_raw_parts(bstr, len);
    let s = String::from_utf16_lossy(slice);
    SysFreeString(bstr);
    s
}

fn title_matches(acc_name: &str, mpv_title: &str) -> bool {
    let name = acc_name.trim();
    let target = mpv_title.trim();
    if name.is_empty() || target.is_empty() {
        return false;
    }
    if name == target {
        return true;
    }
    if let Some(rest) = name.strip_prefix(target) {
        if rest.is_empty() {
            return true;
        }
        if let Some(ch) = rest.chars().next() {
            if ch.is_whitespace() || ch == '-' || ch == '—' || ch == '·' || ch == '(' || ch == '[' {
                return true;
            }
        }
    }
    for suffix in ["...", "…"] {
        if let Some(prefix) = name.strip_suffix(suffix) {
            let p = prefix.trim();
            if p.chars().count() >= 6 && target.starts_with(p) {
                return true;
            }
        }
    }
    false
}

fn is_taskbar_preview_class(cls: &str) -> bool {
    cls == "TaskListThumbnailWnd" || cls == "XamlExplorerHostIslandWindow"
}

unsafe fn is_point_on_mpv_thumbnail(
    uia: *mut c_void,
    walker: *mut c_void,
    pt: POINT,
    target_hwnd: HWND,
) -> Option<RECT> {
    let hwnd = WindowFromPoint(pt);
    if hwnd == 0 {
        return None;
    }
    let root = GetAncestor(hwnd, GA_ROOT);
    if root == 0 {
        return None;
    }
    let cls = get_window_class(root);
    if !is_taskbar_preview_class(&cls) {
        return None;
    }

    let mpv_title = get_window_title(target_hwnd);
    if mpv_title.is_empty() {
        return None;
    }

    if uia.is_null() || walker.is_null() {
        return None;
    }

    let elem = uia_element_from_point(uia, pt);
    if elem.is_null() {
        return None;
    }

    let mut cur = elem;
    let mut matched_rect: Option<RECT> = None;

    for depth in 0..9 {
        let name = uia_elem_get_name(cur);
        if !name.is_empty() && title_matches(&name, &mpv_title) {
            matched_rect = uia_elem_get_rect(cur).or_else(|| {
                let mut r = RECT::default();
                if GetWindowRect(root, &mut r) != 0 && r.right > r.left && r.bottom > r.top {
                    Some(r)
                } else {
                    None
                }
            });
            break;
        }
        if depth == 8 {
            break;
        }
        let parent = uia_walker_get_parent(walker, cur);
        com_release(cur);
        if parent.is_null() {
            cur = std::ptr::null_mut();
            break;
        }
        cur = parent;
    }

    if !cur.is_null() {
        com_release(cur);
    }

    matched_rect
}

fn ensure_wheel_threads() {
    if WHEEL_STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    WHEEL_STOP.store(false, Ordering::Release);

    let hook_handle = std::thread::spawn(|| unsafe {
        HOOK_THREAD_ID.store(GetCurrentThreadId(), Ordering::Release);
        let overlay = create_overlay_window();
        OVERLAY_HWND.store(overlay, Ordering::Release);

        let hhook = SetWindowsHookExW(WH_MOUSE_LL, ll_mouse_proc, 0, 0);
        let mut msg: MSG = std::mem::zeroed();
        while !WHEEL_STOP.load(Ordering::Acquire) {
            let ret = GetMessageW(&mut msg, 0, 0, 0);
            if ret <= 0 || msg.message == WM_QUIT {
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if hhook != 0 {
            UnhookWindowsHookEx(hhook);
        }
        let ov = OVERLAY_HWND.swap(0, Ordering::AcqRel);
        if ov != 0 {
            DestroyWindow(ov);
        }
        HOOK_THREAD_ID.store(0, Ordering::Release);
    });

    let watch_handle = std::thread::spawn(|| unsafe {
        let co_hr = CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED);
        let mut uia: *mut c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(
            &CLSID_CUI_AUTOMATION,
            std::ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_IUI_AUTOMATION,
            &mut uia,
        );
        let walker = if hr >= 0 && !uia.is_null() {
            uia_get_raw_view_walker(uia)
        } else {
            uia = std::ptr::null_mut();
            std::ptr::null_mut()
        };

        while !WHEEL_STOP.load(Ordering::Acquire) {
            let target = TARGET_HWND.load(Ordering::Acquire);
            if target != 0 {
                let mut pt = POINT::default();
                if GetCursorPos(&mut pt) != 0 {
                    if let Some(rect) = is_point_on_mpv_thumbnail(uia, walker, pt, target) {
                        if let Ok(mut g) = PREVIEW_RECT.lock() {
                            *g = rect;
                        }
                        HOVER_IS_MPV_PREVIEW.store(true, Ordering::Release);
                    } else {
                        HOVER_IS_MPV_PREVIEW.store(false, Ordering::Release);
                        WHEEL_ACCUM.store(0, Ordering::Release);
                    }
                }
            } else {
                HOVER_IS_MPV_PREVIEW.store(false, Ordering::Release);
            }
            std::thread::sleep(Duration::from_millis(60));
        }

        HOVER_IS_MPV_PREVIEW.store(false, Ordering::Release);
        if !walker.is_null() {
            com_release(walker);
        }
        if !uia.is_null() {
            com_release(uia);
        }
        if co_hr >= 0 {
            CoUninitialize();
        }
    });

    if let Ok(mut guard) = WHEEL_THREADS.lock() {
        *guard = Some((hook_handle, watch_handle));
    }
}

fn stop_wheel_threads() {
    WHEEL_STOP.store(true, Ordering::Release);
    HOVER_IS_MPV_PREVIEW.store(false, Ordering::Release);
    let tid = HOOK_THREAD_ID.load(Ordering::Acquire);
    if tid != 0 {
        unsafe {
            PostThreadMessageW(tid, WM_QUIT, 0, 0);
        }
    }
    if let Ok(mut guard) = WHEEL_THREADS.lock() {
        if let Some((h1, h2)) = guard.take() {
            let _ = h1.join();
            let _ = h2.join();
        }
    }
    WHEEL_STARTED.store(false, Ordering::Release);
}

fn fill_tip(buf: &mut [u16; 260], text: &str) {
    for (i, ch) in text.encode_utf16().take(259).enumerate() {
        buf[i] = ch;
    }
}

fn clamp01(v: f32) -> f32 {
    if v < 0.0 { 0.0 } else if v > 1.0 { 1.0 } else { v }
}

fn dist_point_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let dx = bx - ax;
    let dy = by - ay;
    let len_sq = dx * dx + dy * dy;
    if len_sq == 0.0 {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let t = clamp01(((px - ax) * dx + (py - ay) * dy) / len_sq);
    let proj_x = ax + t * dx;
    let proj_y = ay + t * dy;
    ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt()
}

fn point_in_triangle(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32) -> f32 {
    let e1 = (bx - ax) * (py - ay) - (by - ay) * (px - ax);
    let e2 = (cx - bx) * (py - by) - (cy - by) * (px - bx);
    let e3 = (ax - cx) * (py - cy) - (ay - cy) * (px - cx);
    let inside = (e1 >= 0.0 && e2 >= 0.0 && e3 >= 0.0) || (e1 <= 0.0 && e2 <= 0.0 && e3 <= 0.0);

    let d1 = dist_point_to_segment(px, py, ax, ay, bx, by);
    let d2 = dist_point_to_segment(px, py, bx, by, cx, cy);
    let d3 = dist_point_to_segment(px, py, cx, cy, ax, ay);
    let d = d1.min(d2).min(d3);
    if inside { d } else { -d }
}

fn sd_rect(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let hx = (x1 - x0) * 0.5;
    let hy = (y1 - y0) * 0.5;
    let dx = (px - cx).abs() - hx;
    let dy = (py - cy).abs() - hy;
    let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
    let inside = dx.max(dy).min(0.0);
    -(outside + inside)
}

fn seek_icon_distance(px: f32, py: f32, forward: bool) -> f32 {
    let arrow_x = if forward { 32.0 - px } else { px };
    let radius = (arrow_x - 16.0).hypot(py - 16.0);
    let ring = 1.25 - (radius - 11.5).abs();
    let ring_with_gap = ring.min((arrow_x - 11.0).max(py - 13.0));
    let arrow = point_in_triangle(arrow_x, py, 3.0, 10.0, 12.0, 3.5, 12.0, 14.0);

    let five = sd_rect(px, py, 12.0, 10.0, 20.0, 12.0)
        .max(sd_rect(px, py, 12.0, 10.0, 14.0, 16.5))
        .max(sd_rect(px, py, 12.0, 14.5, 20.0, 16.5))
        .max(sd_rect(px, py, 18.0, 14.5, 20.0, 22.0))
        .max(sd_rect(px, py, 12.0, 20.0, 20.0, 22.0));

    ring_with_gap.max(arrow).max(five)
}

unsafe fn create_monotone_icon(kind: u32) -> HICON {
    const SIZE: i32 = 32;
    let mut header: BITMAPV5HEADER = std::mem::zeroed();
    header.bV5Size = std::mem::size_of::<BITMAPV5HEADER>() as DWORD;
    header.bV5Width = SIZE;
    header.bV5Height = -SIZE;
    header.bV5Planes = 1;
    header.bV5BitCount = 32;
    header.bV5Compression = BI_RGB;
    header.bV5RedMask = 0x00FF_0000;
    header.bV5GreenMask = 0x0000_FF00;
    header.bV5BlueMask = 0x0000_00FF;
    header.bV5AlphaMask = 0xFF00_0000;

    let hdc = GetDC(0);
    let mut bits_ptr: *mut c_void = std::ptr::null_mut();
    let hbm_color = CreateDIBSection(hdc, &header, DIB_RGB_COLORS, &mut bits_ptr, 0, 0);
    ReleaseDC(0, hdc);
    if hbm_color == 0 || bits_ptr.is_null() {
        return 0;
    }

    let pixels = std::slice::from_raw_parts_mut(bits_ptr as *mut u32, (SIZE * SIZE) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let sd = match kind {
                1 => point_in_triangle(px, py, 9.5, 6.5, 25.5, 16.0, 9.5, 25.5),
                2 => {
                    let left = sd_rect(px, py, 8.5, 7.0, 13.5, 25.0);
                    let right = sd_rect(px, py, 18.5, 7.0, 23.5, 25.0);
                    left.max(right)
                }
                3 => {
                    let bar = sd_rect(px, py, 6.5, 7.5, 9.5, 24.5);
                    let tri = point_in_triangle(px, py, 24.5, 7.5, 11.5, 16.0, 24.5, 24.5);
                    bar.max(tri)
                }
                4 => {
                    let tri = point_in_triangle(px, py, 7.5, 7.5, 20.5, 16.0, 7.5, 24.5);
                    let bar = sd_rect(px, py, 22.5, 7.5, 25.5, 24.5);
                    tri.max(bar)
                }
                5 => seek_icon_distance(px, py, false),
                6 => seek_icon_distance(px, py, true),
                _ => -10.0,
            };
            let alpha = clamp01(sd + 0.65);
            let a = (alpha * 255.0).round() as u32;
            let rgb = (alpha * 255.0).round() as u32;
            pixels[(y * SIZE + x) as usize] = (a << 24) | (rgb << 16) | (rgb << 8) | rgb;
        }
    }

    let hbm_mask = CreateBitmap(SIZE, SIZE, 1, 1, std::ptr::null());
    let info = ICONINFO {
        fIcon: 1,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hbm_mask,
        hbmColor: hbm_color,
    };
    let hicon = CreateIconIndirect(&info);
    if hbm_mask != 0 {
        DeleteObject(hbm_mask);
    }
    DeleteObject(hbm_color);
    hicon
}

unsafe fn ensure_icons() {
    if ICON_PLAY.load(Ordering::Relaxed) == 0 {
        ICON_PLAY.store(create_monotone_icon(1), Ordering::Relaxed);
    }
    if ICON_PAUSE.load(Ordering::Relaxed) == 0 {
        ICON_PAUSE.store(create_monotone_icon(2), Ordering::Relaxed);
    }
    if ICON_PREV.load(Ordering::Relaxed) == 0 {
        ICON_PREV.store(create_monotone_icon(3), Ordering::Relaxed);
    }
    if ICON_NEXT.load(Ordering::Relaxed) == 0 {
        ICON_NEXT.store(create_monotone_icon(4), Ordering::Relaxed);
    }
    if ICON_SEEK_BACK.load(Ordering::Relaxed) == 0 {
        ICON_SEEK_BACK.store(create_monotone_icon(5), Ordering::Relaxed);
    }
    if ICON_SEEK_FORWARD.load(Ordering::Relaxed) == 0 {
        ICON_SEEK_FORWARD.store(create_monotone_icon(6), Ordering::Relaxed);
    }
}

fn build_button(id: u32, icon: &AtomicIsize, tip: &str) -> THUMBBUTTON {
    let mut button = THUMBBUTTON {
        dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
        iId: id,
        iBitmap: 0,
        hIcon: icon.load(Ordering::Relaxed),
        szTip: [0; 260],
        dwFlags: THBF_ENABLED,
    };
    fill_tip(&mut button.szTip, tip);
    button
}

fn build_buttons(paused: bool) -> [THUMBBUTTON; 5] {
    let (playback_icon, playback_tip) = if paused {
        (&ICON_PLAY, "再生")
    } else {
        (&ICON_PAUSE, "一時停止")
    };

    [
        build_button(CMD_PREV, &ICON_PREV, "前へ"),
        build_button(CMD_SEEK_BACK, &ICON_SEEK_BACK, "5秒戻る"),
        build_button(CMD_PLAY_PAUSE, playback_icon, playback_tip),
        build_button(CMD_SEEK_FORWARD, &ICON_SEEK_FORWARD, "5秒進む"),
        build_button(CMD_NEXT, &ICON_NEXT, "次へ"),
    ]
}

unsafe fn apply_buttons(add: bool) -> HRESULT {
    let ptr = TASKBAR_PTR.load(Ordering::Acquire) as *mut ITaskbarList3;
    let hwnd = TARGET_HWND.load(Ordering::Acquire);
    if ptr.is_null() || hwnd == 0 {
        return -1;
    }
    let paused = IS_PAUSED.load(Ordering::Acquire);
    let buttons = build_buttons(paused);
    let vtbl = &*(*ptr).vtbl;
    if add {
        let hr = (vtbl.thumb_bar_add_buttons)(ptr as *mut c_void, hwnd, buttons.len() as UINT, buttons.as_ptr());
        if hr >= 0 {
            BUTTONS_ADDED.store(true, Ordering::Release);
        }
        hr
    } else {
        (vtbl.thumb_bar_update_buttons)(ptr as *mut c_void, hwnd, buttons.len() as UINT, buttons.as_ptr())
    }
}

#[no_mangle]
pub extern "C" fn thumbbar_init(hwnd: isize, paused: i32) -> i32 {
    if hwnd == 0 {
        return -1;
    }
    unsafe {
        ensure_icons();
        let _ = CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED);

        if TASKBAR_PTR.load(Ordering::Acquire) == 0 {
            let mut raw_ptr: *mut c_void = std::ptr::null_mut();
            let hr = CoCreateInstance(
                &CLSID_TASKBAR_LIST,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_ITASKBAR_LIST3,
                &mut raw_ptr,
            );
            if hr < 0 || raw_ptr.is_null() {
                return hr;
            }
            let tb = raw_ptr as *mut ITaskbarList3;
            let hr_init = ((*(*tb).vtbl).hr_init)(raw_ptr);
            if hr_init < 0 {
                ((*(*tb).vtbl).release)(raw_ptr);
                return hr_init;
            }
            TASKBAR_PTR.store(raw_ptr as usize, Ordering::Release);
        }

        if MSG_TASKBAR_CREATED.load(Ordering::Relaxed) == 0 {
            let name: Vec<u16> = "TaskbarButtonCreated\0".encode_utf16().collect();
            let msg_id = RegisterWindowMessageW(name.as_ptr());
            MSG_TASKBAR_CREATED.store(msg_id, Ordering::Relaxed);
        }

        if TARGET_HWND.load(Ordering::Acquire) != hwnd {
            let prev_hwnd = TARGET_HWND.load(Ordering::Acquire);
            let prev_proc = OLD_WNDPROC.load(Ordering::Acquire);
            if prev_hwnd != 0 && prev_proc != 0 {
                SetWindowLongPtrW(prev_hwnd, GWLP_WNDPROC, prev_proc);
            }
            TARGET_HWND.store(hwnd, Ordering::Release);
            let old = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, custom_wndproc as *const () as usize as isize);
            OLD_WNDPROC.store(old, Ordering::Release);
            BUTTONS_ADDED.store(false, Ordering::Release);
        }

        IS_PAUSED.store(paused != 0, Ordering::Release);
        let add = !BUTTONS_ADDED.load(Ordering::Acquire);
        let hr = apply_buttons(add);
        if hr >= 0 {
            ensure_wheel_threads();
        }
        hr
    }
}

#[no_mangle]
pub extern "C" fn thumbbar_set_paused(paused: i32) -> i32 {
    IS_PAUSED.store(paused != 0, Ordering::Release);
    if !BUTTONS_ADDED.load(Ordering::Acquire) {
        return 0;
    }
    unsafe { apply_buttons(false) }
}

#[no_mangle]
pub extern "C" fn thumbbar_poll_command() -> u32 {
    if NEED_REINIT.swap(false, Ordering::AcqRel) {
        unsafe {
            BUTTONS_ADDED.store(false, Ordering::Release);
            let _ = apply_buttons(true);
        }
    }
    PENDING_CMD.swap(0, Ordering::AcqRel)
}

#[no_mangle]
pub extern "C" fn thumbbar_poll_wheel_steps() -> i32 {
    PENDING_WHEEL_STEPS.swap(0, Ordering::AcqRel)
}

#[no_mangle]
pub extern "C" fn thumbbar_show_volume(volume: i32) {
    OVERLAY_VOLUME.store(volume, Ordering::Release);
    let ov = OVERLAY_HWND.load(Ordering::Acquire);
    if ov != 0 {
        unsafe {
            PostMessageW(ov, WM_SHOW_OVERLAY, 0, 0);
        }
    }
}

#[no_mangle]
pub extern "C" fn thumbbar_cleanup() {
    stop_wheel_threads();
    unsafe {
        let hwnd = TARGET_HWND.swap(0, Ordering::AcqRel);
        let old = OLD_WNDPROC.swap(0, Ordering::AcqRel);
        if hwnd != 0 && old != 0 {
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, old);
        }
        BUTTONS_ADDED.store(false, Ordering::Release);

        let ptr = TASKBAR_PTR.swap(0, Ordering::AcqRel) as *mut ITaskbarList3;
        if !ptr.is_null() {
            ((*(*ptr).vtbl).release)(ptr as *mut c_void);
        }

        for icon in [
            &ICON_PLAY, &ICON_PAUSE, &ICON_PREV, &ICON_NEXT, &ICON_SEEK_BACK, &ICON_SEEK_FORWARD,
        ] {
            let h = icon.swap(0, Ordering::AcqRel);
            if h != 0 {
                DestroyIcon(h);
            }
        }
    }
}
