use super::icon::{self, Ink};
use super::{Action, Item, with};
use crate::popover::win32 as popover;
use std::cell::RefCell;
use std::ffi::c_void;
use std::io;
use std::ptr::{null, null_mut};

type Hwnd = *mut c_void;
type Handle = *mut c_void;
type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

const WM_DESTROY: u32 = 0x0002;
const WM_NULL: u32 = 0x0000;
const WM_TIMER: u32 = 0x0113;
const WM_SETTINGCHANGE: u32 = 0x001A;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_TRAY: u32 = 0x8000 + 1;
const NIM_ADD: u32 = 0;
const NIM_MODIFY: u32 = 1;
const NIM_DELETE: u32 = 2;
const NIF_MESSAGE: u32 = 1;
const NIF_ICON: u32 = 2;
const NIF_TIP: u32 = 4;
const MF_STRING: u32 = 0;
const MF_GRAYED: u32 = 1;
const MF_CHECKED: u32 = 8;
const MF_POPUP: u32 = 0x10;
const MF_SEPARATOR: u32 = 0x800;
const TPM_RIGHTBUTTON: u32 = 2;
const TPM_NONOTIFY: u32 = 0x80;
const TPM_RETURNCMD: u32 = 0x100;
const SM_CXSMICON: i32 = 49;
const TIMER_ID: usize = 1;
const MB_ICONERROR: u32 = 0x10;
const ICON_ID: u32 = 1;
const PER_MONITOR_AWARE_V2: isize = -4;
const PERSONALIZE_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

#[repr(C)]
struct WndClassEx {
    size: u32,
    style: u32,
    proc_: WndProc,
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

#[repr(C)]
struct NotifyIconData {
    size: u32,
    hwnd: Hwnd,
    id: u32,
    flags: u32,
    callback_message: u32,
    icon: Handle,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid: [u32; 4],
    balloon_icon: Handle,
}

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Msg([usize; 8]);

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(class: *const WndClassEx) -> u16;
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
    fn PostQuitMessage(code: i32);
    fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn PostMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn SetTimer(hwnd: Hwnd, id: usize, ms: u32, func: *const c_void) -> usize;
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn CreatePopupMenu() -> Handle;
    fn AppendMenuW(menu: Handle, flags: u32, id: usize, text: *const u16) -> i32;
    fn TrackPopupMenu(menu: Handle, flags: u32, x: i32, y: i32, reserved: i32, hwnd: Hwnd, rect: *const c_void) -> i32;
    fn DestroyMenu(menu: Handle) -> i32;
    fn GetCursorPos(point: *mut Point) -> i32;
    fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn CreateIcon(
        instance: Handle,
        width: i32,
        height: i32,
        planes: u8,
        bits: u8,
        and_bits: *const u8,
        xor_bits: *const u8,
    ) -> Handle;
    fn DestroyIcon(icon: Handle) -> i32;
    fn MessageBoxW(hwnd: Hwnd, text: *const u16, caption: *const u16, kind: u32) -> i32;
    fn SetProcessDpiAwarenessContext(context: isize) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn Shell_NotifyIconW(message: u32, data: *const NotifyIconData) -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

struct Ui {
    hwnd: Hwnd,
    icon: Handle,
    drawn: Option<(bool, Ink)>,
    ink: Ink,
    tooltip: String,
    taskbar_created: u32,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

fn taskbar_ink() -> Ink {
    match crate::registry::dword(PERSONALIZE_KEY, "SystemUsesLightTheme") {
        Some(1) => Ink::OnLight,
        _ => Ink::OnDark,
    }
}

fn make_icon(online: bool, ink: Ink) -> Handle {
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as usize;
    let bgra: Vec<u8> = icon::rgba(size, online, ink)
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[r, g, b, a]| [b, g, r, a])
        .collect();
    let mask = vec![0u8; size.div_ceil(16) * 2 * size];
    unsafe {
        CreateIcon(
            GetModuleHandleW(null()),
            size as i32,
            size as i32,
            1,
            32,
            mask.as_ptr(),
            bgra.as_ptr(),
        )
    }
}

fn notify(message: u32, ui: &Ui) {
    let mut data: NotifyIconData = unsafe { std::mem::zeroed() };
    data.size = size_of::<NotifyIconData>() as u32;
    data.hwnd = ui.hwnd;
    data.id = ICON_ID;
    data.flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.callback_message = WM_TRAY;
    data.icon = ui.icon;
    for (slot, unit) in data.tip.iter_mut().zip(ui.tooltip.encode_utf16().take(127)) {
        *slot = unit;
    }
    unsafe { Shell_NotifyIconW(message, &data) };
}

fn refresh(force: bool) {
    let Some((online, tooltip)) = with(|tray| (tray.online(), tray.tooltip())) else {
        return;
    };
    UI.with(|ui| {
        let mut ui = ui.borrow_mut();
        let Some(ui) = ui.as_mut() else { return };
        let look = (online, ui.ink);
        if !force && ui.drawn == Some(look) && ui.tooltip == tooltip {
            return;
        }
        if ui.drawn != Some(look) || ui.icon.is_null() {
            if !ui.icon.is_null() {
                unsafe { DestroyIcon(ui.icon) };
            }
            ui.icon = make_icon(online, ui.ink);
            ui.drawn = Some(look);
        }
        ui.tooltip = tooltip;
        notify(if force { NIM_ADD } else { NIM_MODIFY }, ui);
    });
}

fn label(text: &str) -> Vec<u16> {
    wide(&text.replace('&', "&&"))
}

fn build(menu: Handle, items: &[Item]) {
    for item in items {
        unsafe {
            match item {
                Item::Separator => {
                    AppendMenuW(menu, MF_SEPARATOR, 0, null());
                }
                Item::Label(text) => {
                    AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, label(text).as_ptr());
                }
                Item::Action {
                    label: text,
                    checked,
                    id,
                } => {
                    let flags = if *checked == Some(true) { MF_CHECKED } else { MF_STRING };
                    AppendMenuW(menu, flags, *id, label(text).as_ptr());
                }
                Item::Submenu { label: text, items } => {
                    let sub = CreatePopupMenu();
                    build(sub, items);
                    AppendMenuW(menu, MF_POPUP, sub as usize, label(text).as_ptr());
                }
            }
        }
    }
}

fn show_menu(hwnd: Hwnd) {
    popover::close();
    let Some(items) = with(|tray| tray.fallback_menu()) else {
        return;
    };
    let menu = unsafe { CreatePopupMenu() };
    build(menu, &items);
    let mut point = Point { x: 0, y: 0 };
    let chosen = unsafe {
        GetCursorPos(&mut point);
        SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        chosen
    };
    if chosen > 0 && with(|tray| tray.chosen(chosen as usize)).flatten() == Some(Action::Open) {
        popover::toggle(hwnd, ICON_ID);
        return;
    }
    if chosen > 0 && with(|tray| tray.activate(chosen as usize)) == Some(true) {
        unsafe { DestroyWindow(hwnd) };
        return;
    }
    refresh(false);
}

unsafe extern "system" fn window_proc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    let taskbar_created = UI.with(|ui| ui.borrow().as_ref().map_or(0, |ui| ui.taskbar_created));
    match msg {
        WM_TRAY if lparam as u32 == WM_LBUTTONUP => popover::toggle(hwnd, ICON_ID),
        WM_TRAY if lparam as u32 == WM_RBUTTONUP => show_menu(hwnd),
        WM_TIMER => {
            with(|tray| tray.tick());
            if crate::signal::interrupted() {
                unsafe { DestroyWindow(hwnd) };
            } else {
                refresh(false);
            }
        }
        WM_SETTINGCHANGE => {
            UI.with(|ui| {
                if let Some(ui) = ui.borrow_mut().as_mut() {
                    ui.ink = taskbar_ink();
                }
            });
            refresh(false);
        }
        WM_DESTROY => {
            popover::close();
            UI.with(|ui| {
                if let Some(ui) = ui.borrow().as_ref() {
                    notify(NIM_DELETE, ui);
                }
            });
            unsafe { PostQuitMessage(0) };
        }
        _ if msg == taskbar_created && msg != 0 => refresh(true),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    0
}

pub fn fatal(message: &str) {
    let (text, caption) = (wide(message), wide("Vesper"));
    unsafe { MessageBoxW(null_mut(), text.as_ptr(), caption.as_ptr(), MB_ICONERROR) };
}

pub fn run() -> io::Result<()> {
    unsafe { SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2) };
    let class_name = wide("VesperTray");
    let instance = unsafe { GetModuleHandleW(null()) };
    let class = WndClassEx {
        size: size_of::<WndClassEx>() as u32,
        style: 0,
        proc_: window_proc,
        cls_extra: 0,
        wnd_extra: 0,
        instance,
        icon: null_mut(),
        cursor: null_mut(),
        background: null_mut(),
        menu_name: null(),
        class_name: class_name.as_ptr(),
        icon_small: null_mut(),
    };
    if unsafe { RegisterClassExW(&class) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let title = wide("Vesper");
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        )
    };
    if hwnd.is_null() {
        return Err(io::Error::last_os_error());
    }
    let taskbar_created = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
    UI.with(|ui| {
        *ui.borrow_mut() = Some(Ui {
            hwnd,
            icon: null_mut(),
            drawn: None,
            ink: taskbar_ink(),
            tooltip: String::new(),
            taskbar_created,
        })
    });
    refresh(true);
    crate::signal::install();
    unsafe { SetTimer(hwnd, TIMER_ID, super::TICK.as_millis() as u32, null()) };
    let mut msg = Msg([0; 8]);
    while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    UI.with(|ui| {
        if let Some(ui) = ui.borrow_mut().take()
            && !ui.icon.is_null()
        {
            unsafe { DestroyIcon(ui.icon) };
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notify_icon_data_matches_windows_layout() {
        assert_eq!(size_of::<NotifyIconData>(), 976);
        assert_eq!(std::mem::offset_of!(NotifyIconData, tip), 40);
        assert_eq!(std::mem::offset_of!(NotifyIconData, guid), 952);
        assert_eq!(size_of::<WndClassEx>(), 80);
    }
}
