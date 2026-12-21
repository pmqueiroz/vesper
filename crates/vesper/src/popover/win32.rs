use super::direct2d::{Fonts, Target};
use super::layout::{HEIGHT, WIDTH, build};
use super::model::{Input, Key, Platform, Popover};
use super::theme::{Appearance, Rgba, Theme};
use crate::tray::{Request, with};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

type Hwnd = *mut c_void;
type Handle = *mut c_void;

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_TOOLWINDOW: u32 = 0x80;
const WS_EX_TOPMOST: u32 = 0x8;
const SW_SHOW: i32 = 5;
const SWP_NOZORDER: u32 = 0x4;
const SWP_NOACTIVATE: u32 = 0x10;
const WM_DESTROY: u32 = 0x0002;
const WM_ACTIVATE: u32 = 0x0006;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_KEYDOWN: u32 = 0x0100;
const WM_CHAR: u32 = 0x0102;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_TIMER: u32 = 0x0113;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_DISMISS: u32 = 0x8000 + 2;
const TME_LEAVE: u32 = 2;
const VK_BACK: usize = 0x08;
const VK_TAB: usize = 0x09;
const VK_RETURN: usize = 0x0D;
const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const VK_ESCAPE: usize = 0x1B;
const VK_SPACE: usize = 0x20;
const VK_LEFT: usize = 0x25;
const VK_UP: usize = 0x26;
const VK_RIGHT: usize = 0x27;
const VK_DOWN: usize = 0x28;
const VK_F4: usize = 0x73;
const KEY_V: usize = 0x56;
const FRAME_TIMER: usize = 2;
const FRAME_MS: u32 = 16;
const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 2;
const MONITOR_DEFAULTTONEAREST: u32 = 2;
const ABM_GETTASKBARPOS: u32 = 5;
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWCP_ROUND: u32 = 2;
const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;
const DWM_CORNER: f32 = 8.0;
const WCA_ACCENT_POLICY: u32 = 19;
const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;
const ACCENT_DRAW_ALL_BORDERS: u32 = 2;
const ACRYLIC_TINT: f32 = 0.30;
const WHEEL_STEP: f32 = 40.0;
const GAP: i32 = 12;
const EDGE: i32 = 8;
const REOPEN_GUARD: Duration = Duration::from_millis(300);
const PERSONALIZE_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WinRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct MonitorInfo {
    size: u32,
    monitor: WinRect,
    work: WinRect,
    flags: u32,
}

#[repr(C)]
struct AppBarData {
    size: u32,
    hwnd: Hwnd,
    callback: u32,
    edge: u32,
    rect: WinRect,
    param: isize,
}

#[repr(C)]
struct IconId {
    size: u32,
    hwnd: Hwnd,
    id: u32,
    guid: [u32; 4],
}

#[repr(C)]
struct Margins([i32; 4]);

#[repr(C)]
struct AccentPolicy {
    state: u32,
    flags: u32,
    gradient: u32,
    animation: u32,
}

#[repr(C)]
struct CompositionData {
    attribute: u32,
    data: *mut c_void,
    size: usize,
}

type SetCompositionAttribute = unsafe extern "system" fn(Hwnd, *mut CompositionData) -> i32;

#[repr(C)]
struct TrackMouse {
    size: u32,
    flags: u32,
    hwnd: Hwnd,
    hover: u32,
}

#[repr(C)]
struct WndClass {
    size: u32,
    style: u32,
    proc_: unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize,
    cls_extra: i32,
    wnd_extra: i32,
    instance: Handle,
    icon: Handle,
    cursor: Handle,
    background: Handle,
    menu_name: *const u16,
    class_name: *const u16,
    icon_small: Handle,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(class: *const WndClass) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Hwnd,
        menu: Handle,
        instance: Handle,
        param: *mut c_void,
    ) -> Hwnd;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn ShowWindow(hwnd: Hwnd, show: i32) -> i32;
    fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    fn SetFocus(hwnd: Hwnd) -> Hwnd;
    fn InvalidateRect(hwnd: Hwnd, rect: *const WinRect, erase: i32) -> i32;
    fn ValidateRect(hwnd: Hwnd, rect: *const WinRect) -> i32;
    fn PostMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn SetTimer(hwnd: Hwnd, id: usize, ms: u32, func: *const c_void) -> usize;
    fn KillTimer(hwnd: Hwnd, id: usize) -> i32;
    fn GetDpiForWindow(hwnd: Hwnd) -> u32;
    fn GetCursorPos(point: *mut Point) -> i32;
    fn GetKeyState(key: i32) -> i16;
    fn MonitorFromPoint(point: Point, flags: u32) -> Handle;
    fn GetMonitorInfoW(monitor: Handle, info: *mut MonitorInfo) -> i32;
    fn TrackMouseEvent(track: *mut TrackMouse) -> i32;
    fn OpenClipboard(owner: Hwnd) -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, data: Handle) -> Handle;
    fn GetClipboardData(format: u32) -> Handle;
    fn CloseClipboard() -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn GetProcAddress(module: Handle, name: *const u8) -> *mut c_void;
    fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
    fn GlobalLock(memory: Handle) -> *mut c_void;
    fn GlobalUnlock(memory: Handle) -> i32;
    fn GlobalFree(memory: Handle) -> Handle;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn Shell_NotifyIconGetRect(id: *const IconId, rect: *mut WinRect) -> i32;
    fn SHAppBarMessage(message: u32, data: *mut AppBarData) -> usize;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(hwnd: Hwnd, attribute: u32, value: *const c_void, size: u32) -> i32;
    fn DwmExtendFrameIntoClientArea(hwnd: Hwnd, margins: *const Margins) -> i32;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left,
    Top,
    Right,
    Bottom,
}

struct Open {
    hwnd: Hwnd,
    owner: Hwnd,
    target: Target,
    popover: Popover,
    theme: Theme,
    scale: f32,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
    static FONTS: RefCell<Option<Fonts>> = const { RefCell::new(None) };
    static CLOSED_AT: Cell<Option<Instant>> = const { Cell::new(None) };
    static CLASS: Cell<bool> = const { Cell::new(false) };
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

pub fn place(icon: WinRect, edge: Edge, work: WinRect, size: (i32, i32)) -> (i32, i32) {
    let (w, h) = size;
    let (x, y) = match edge {
        Edge::Bottom => (icon.right - w, work.bottom - GAP - h),
        Edge::Top => (icon.right - w, work.top + GAP),
        Edge::Left => (work.left + GAP, icon.bottom - h),
        Edge::Right => (work.right - GAP - w, icon.bottom - h),
    };
    (
        x.clamp(work.left + EDGE, (work.right - EDGE - w).max(work.left + EDGE)),
        y.clamp(work.top + EDGE, (work.bottom - EDGE - h).max(work.top + EDGE)),
    )
}

fn taskbar_edge() -> Edge {
    let mut data: AppBarData = unsafe { std::mem::zeroed() };
    data.size = size_of::<AppBarData>() as u32;
    if unsafe { SHAppBarMessage(ABM_GETTASKBARPOS, &mut data) } == 0 {
        return Edge::Bottom;
    }
    match data.edge {
        0 => Edge::Left,
        1 => Edge::Top,
        2 => Edge::Right,
        _ => Edge::Bottom,
    }
}

fn icon_rect(owner: Hwnd, id: u32) -> WinRect {
    let icon = IconId {
        size: size_of::<IconId>() as u32,
        hwnd: owner,
        id,
        guid: [0; 4],
    };
    let mut rect = WinRect::default();
    if unsafe { Shell_NotifyIconGetRect(&icon, &mut rect) } >= 0 {
        return rect;
    }
    let mut point = Point { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut point) };
    WinRect {
        left: point.x,
        top: point.y,
        right: point.x,
        bottom: point.y,
    }
}

fn work_area(icon: WinRect) -> WinRect {
    let point = Point {
        x: (icon.left + icon.right) / 2,
        y: (icon.top + icon.bottom) / 2,
    };
    let monitor = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) };
    let mut info: MonitorInfo = unsafe { std::mem::zeroed() };
    info.size = size_of::<MonitorInfo>() as u32;
    unsafe { GetMonitorInfoW(monitor, &mut info) };
    info.work
}

fn appearance() -> Appearance {
    match crate::registry::dword(PERSONALIZE_KEY, "SystemUsesLightTheme") {
        Some(1) => Appearance::Light,
        _ => Appearance::Dark,
    }
}

fn set_attribute(hwnd: Hwnd, attribute: u32, value: u32) -> bool {
    unsafe { DwmSetWindowAttribute(hwnd, attribute, (&raw const value).cast(), 4) >= 0 }
}

fn abgr(color: Rgba) -> u32 {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
    channel(color.a) << 24 | channel(color.b) << 16 | channel(color.g) << 8 | channel(color.r)
}

fn acrylic(hwnd: Hwnd, tint: Rgba) -> bool {
    let user32 = unsafe { GetModuleHandleW(wide("user32.dll").as_ptr()) };
    if user32.is_null() {
        return false;
    }
    let address = unsafe { GetProcAddress(user32, c"SetWindowCompositionAttribute".as_ptr().cast()) };
    if address.is_null() {
        return false;
    }
    let set: SetCompositionAttribute = unsafe { std::mem::transmute(address) };
    let mut policy = AccentPolicy {
        state: ACCENT_ENABLE_ACRYLICBLURBEHIND,
        flags: ACCENT_DRAW_ALL_BORDERS,
        gradient: abgr(tint),
        animation: 0,
    };
    let mut data = CompositionData {
        attribute: WCA_ACCENT_POLICY,
        data: (&raw mut policy).cast(),
        size: std::mem::size_of::<AccentPolicy>(),
    };
    unsafe { set(hwnd, &mut data) != 0 }
}

fn key(vk: usize) -> Option<Input> {
    let shift = unsafe { GetKeyState(VK_SHIFT) } < 0;
    let control = unsafe { GetKeyState(VK_CONTROL) } < 0;
    let key = match vk {
        VK_ESCAPE => Key::Escape,
        VK_RETURN => Key::Enter,
        VK_BACK => Key::Backspace,
        VK_TAB if shift => Key::BackTab,
        VK_TAB => Key::Tab,
        VK_LEFT => Key::Left,
        VK_UP => Key::Up,
        VK_RIGHT => Key::Right,
        VK_DOWN => Key::Down,
        VK_SPACE => Key::Space,
        KEY_V if control => return Some(Input::Paste(paste())),
        _ => return None,
    };
    Some(Input::Key(key))
}

fn paste() -> String {
    let mut text = String::new();
    unsafe {
        if OpenClipboard(null_mut()) == 0 {
            return text;
        }
        let data = GetClipboardData(CF_UNICODETEXT);
        let units = if data.is_null() {
            null_mut()
        } else {
            GlobalLock(data) as *const u16
        };
        if !units.is_null() {
            let length = (0..).take_while(|&index| *units.add(index) != 0).count();
            text = String::from_utf16_lossy(std::slice::from_raw_parts(units, length));
            GlobalUnlock(data);
        }
        CloseClipboard();
    }
    text
}

fn copy(owner: Hwnd, text: &str) {
    let units: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    unsafe {
        if OpenClipboard(owner) == 0 {
            return;
        }
        EmptyClipboard();
        let memory = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2);
        let target = GlobalLock(memory) as *mut u16;
        if !target.is_null() {
            std::ptr::copy_nonoverlapping(units.as_ptr(), target, units.len());
            GlobalUnlock(memory);
            if SetClipboardData(CF_UNICODETEXT, memory).is_null() {
                GlobalFree(memory);
            }
        }
        CloseClipboard();
    }
}

fn point(lparam: isize, scale: f32) -> (f32, f32) {
    let x = (lparam & 0xFFFF) as i16 as f32;
    let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
    (x / scale, y / scale)
}

fn deliver(input: Input) {
    let now = Instant::now();
    let outcome = OPEN.with(|open| {
        let mut open = open.borrow_mut();
        let open = open.as_mut()?;
        let effects = open.popover.input(input, now);
        let requests = with(|tray| tray.handle(&mut open.popover, effects, now)).unwrap_or_default();
        unsafe { InvalidateRect(open.hwnd, null(), 0) };
        Some((open.hwnd, open.owner, requests))
    });
    let Some((hwnd, owner, requests)) = outcome else { return };
    for request in requests {
        match request {
            Request::Close => unsafe {
                PostMessageW(hwnd, WM_DISMISS, 0, 0);
            },
            Request::Copy(text) => copy(hwnd, &text),
            Request::Quit => {
                close();
                unsafe { DestroyWindow(owner) };
            }
        }
    }
}

fn paint() {
    let now = Instant::now();
    OPEN.with(|open| {
        let mut open = open.borrow_mut();
        let Some(open) = open.as_mut() else { return };
        FONTS.with(|fonts| {
            let fonts = fonts.borrow();
            let Some(fonts) = fonts.as_ref() else { return };
            open.popover.scene = build(&open.popover, &open.theme, fonts, now);
            if let Err(err) = open.target.draw(&open.popover.scene, fonts) {
                eprintln!("vesper: popover: {err}");
            }
        });
        unsafe { ValidateRect(open.hwnd, null()) };
    });
}

fn frame() {
    let now = Instant::now();
    OPEN.with(|open| {
        let mut open = open.borrow_mut();
        let Some(open) = open.as_mut() else { return };
        let due = open.popover.needs_frame(now).is_some();
        if let Some(snapshot) = with(|tray| tray.snapshot()) {
            open.popover.update(snapshot, now);
        }
        if due {
            unsafe { InvalidateRect(open.hwnd, null(), 0) };
        }
    });
}

unsafe extern "system" fn popover_proc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    let scale = OPEN.with(|open| open.borrow().as_ref().map_or(1.0, |open| open.scale));
    match msg {
        WM_PAINT => paint(),
        WM_TIMER if wparam == FRAME_TIMER => frame(),
        WM_MOUSEMOVE => {
            let mut track = TrackMouse {
                size: size_of::<TrackMouse>() as u32,
                flags: TME_LEAVE,
                hwnd,
                hover: 0,
            };
            unsafe { TrackMouseEvent(&mut track) };
            let (x, y) = point(lparam, scale);
            deliver(Input::Move(x, y));
        }
        WM_MOUSELEAVE => deliver(Input::Leave),
        WM_LBUTTONDOWN => {
            let (x, y) = point(lparam, scale);
            deliver(Input::Press(x, y));
        }
        WM_LBUTTONUP => {
            let (x, y) = point(lparam, scale);
            deliver(Input::Release(x, y));
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16 as f32 / 120.0;
            deliver(Input::Scroll(-delta * WHEEL_STEP));
        }
        WM_KEYDOWN => {
            if let Some(input) = key(wparam) {
                deliver(input);
            }
        }
        WM_SYSKEYDOWN if wparam == VK_F4 => deliver(Input::Key(Key::Quit)),
        WM_CHAR => {
            let control = unsafe { GetKeyState(VK_CONTROL) } < 0;
            match char::from_u32(wparam as u32) {
                Some(c) if !control && !c.is_control() && c != ' ' => deliver(Input::Key(Key::Char(c))),
                _ => {}
            }
        }
        WM_ACTIVATE if wparam & 0xFFFF == 0 => unsafe {
            PostMessageW(hwnd, WM_DISMISS, 0, 0);
        },
        WM_DISMISS | WM_CLOSE => close(),
        WM_DESTROY => {}
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    0
}

fn register(class_name: &[u16]) {
    if CLASS.with(Cell::get) {
        return;
    }
    let class = WndClass {
        size: size_of::<WndClass>() as u32,
        style: 0,
        proc_: popover_proc,
        cls_extra: 0,
        wnd_extra: 0,
        instance: unsafe { GetModuleHandleW(null()) },
        icon: null_mut(),
        cursor: null_mut(),
        background: null_mut(),
        menu_name: null(),
        class_name: class_name.as_ptr(),
        icon_small: null_mut(),
    };
    unsafe { RegisterClassExW(&class) };
    CLASS.with(|cell| cell.set(true));
}

pub fn is_open() -> bool {
    OPEN.with(|open| open.borrow().is_some())
}

pub fn toggle(owner: Hwnd, icon_id: u32) {
    if is_open() {
        close();
        return;
    }
    if CLOSED_AT.with(Cell::get).is_some_and(|at| at.elapsed() < REOPEN_GUARD) {
        return;
    }
    if let Err(err) = open(owner, icon_id) {
        eprintln!("vesper: popover: {err}");
    }
}

fn open(owner: Hwnd, icon_id: u32) -> std::io::Result<()> {
    FONTS.with(|fonts| -> std::io::Result<()> {
        if fonts.borrow().is_none() {
            *fonts.borrow_mut() = Some(Fonts::new()?);
        }
        Ok(())
    })?;
    let now = Instant::now();
    let Some(popover) = with(|tray| {
        let devices = tray.devices();
        Popover::new(tray.snapshot(), devices, Platform::Windows, false, now)
    }) else {
        return Ok(());
    };
    let class_name = wide("VesperPopover");
    register(&class_name);
    let icon = icon_rect(owner, icon_id);
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class_name.as_ptr(),
            wide("Vesper").as_ptr(),
            WS_POPUP,
            icon.left,
            icon.top,
            1,
            1,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null_mut(),
        )
    };
    if hwnd.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let scale = dpi as f32 / 96.0;
    let size = ((WIDTH * scale).round() as i32, (HEIGHT * scale).round() as i32);
    let (x, y) = place(icon, taskbar_edge(), work_area(icon), size);
    unsafe { SetWindowPos(hwnd, null_mut(), x, y, size.0, size.1, SWP_NOZORDER | SWP_NOACTIVATE) };
    let appearance = appearance();
    let wants_glass = crate::registry::dword(PERSONALIZE_KEY, "EnableTransparency") != Some(0);
    set_attribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        (appearance == Appearance::Dark) as u32,
    );
    let rounded = set_attribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
    set_attribute(hwnd, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE);
    unsafe { DwmExtendFrameIntoClientArea(hwnd, &Margins([-1; 4])) };
    let glass_theme = Theme::new(appearance, true);
    let tint = Rgba {
        a: ACRYLIC_TINT,
        ..glass_theme.panel
    };
    let glass = wants_glass && acrylic(hwnd, tint);
    let theme = if glass {
        glass_theme.over_material(0.0)
    } else {
        Theme::new(appearance, false)
    };
    let radius = if rounded { DWM_CORNER } else { 0.0 };
    let target = match Target::new(hwnd, size.0 as u32, size.1 as u32, dpi as f32) {
        Ok(target) => target,
        Err(err) => {
            unsafe { DestroyWindow(hwnd) };
            return Err(err);
        }
    };
    OPEN.with(|cell| {
        *cell.borrow_mut() = Some(Open {
            hwnd,
            owner,
            target,
            popover,
            theme: theme.with_radius(radius),
            scale,
        })
    });
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
        SetTimer(hwnd, FRAME_TIMER, FRAME_MS, null());
    }
    Ok(())
}

pub fn close() {
    let Some(open) = OPEN.with(|cell| cell.borrow_mut().take()) else {
        return;
    };
    CLOSED_AT.with(|cell| cell.set(Some(Instant::now())));
    unsafe {
        KillTimer(open.hwnd, FRAME_TIMER);
        DestroyWindow(open.hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sits_above_the_taskbar_next_to_the_icon() {
        let work = WinRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        };
        let icon = WinRect {
            left: 1700,
            top: 1040,
            right: 1724,
            bottom: 1064,
        };
        assert_eq!(place(icon, Edge::Bottom, work, (340, 565)), (1384, 455));
        let top = WinRect { top: 48, ..work };
        let icon_top = WinRect {
            top: 12,
            bottom: 36,
            ..icon
        };
        assert_eq!(place(icon_top, Edge::Top, top, (340, 565)), (1384, 60));
        let corner = WinRect { right: 1915, ..icon };
        assert_eq!(place(corner, Edge::Bottom, work, (340, 565)).0, 1572);
    }

    #[test]
    fn packs_the_acrylic_tint_as_abgr() {
        assert_eq!(
            abgr(Rgba {
                r: 1.0,
                g: 0.5,
                b: 0.0,
                a: 0.25
            }),
            0x4000_80FF
        );
    }

    #[test]
    fn reads_signed_mouse_coordinates() {
        assert_eq!(point(0x0010_0020, 2.0), (16.0, 8.0));
        assert_eq!(point(0xFFF6_FFF6u32 as isize, 1.0), (-10.0, -10.0));
    }
}
