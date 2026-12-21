use super::icon::{self, Ink};
use super::{Item, with};
use crate::objc::{
    Class, Id, NSRunLoopCommonModes, Sel, class, msg, ns_string, objc_autoreleasePoolPop, objc_autoreleasePoolPush,
    sel, subclass,
};
use crate::popover::appkit as popover;
use std::cell::RefCell;
use std::ffi::c_void;
use std::io;

const ACTIVATION_ACCESSORY: isize = 1;
const VARIABLE_LENGTH: f64 = -1.0;
const STATE_ON: isize = 1;
const LEFT_MOUSE_UP_MASK: usize = 1 << 2;
const RIGHT_MOUSE_UP_MASK: usize = 1 << 4;
const RIGHT_MOUSE_UP: usize = 4;
const CONTROL: usize = 1 << 18;
const GLYPH_POINTS: usize = 18;
const GLYPH_SCALES: [usize; 2] = [1, 2];

#[repr(C)]
#[derive(Clone, Copy)]
struct Size {
    width: f64,
    height: f64,
}

struct Ui {
    status_item: Id,
    menu: Id,
    online: Option<bool>,
    tooltip: String,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

fn bitmap(pixels: usize, online: bool) -> Id {
    let alloc = msg!(Id; class(c"NSBitmapImageRep"), c"alloc");
    let rep = msg!(Id; alloc,
        c"initWithBitmapDataPlanes:pixelsWide:pixelsHigh:bitsPerSample:samplesPerPixel:hasAlpha:isPlanar:colorSpaceName:bytesPerRow:bitsPerPixel:",
        std::ptr::null_mut::<*mut u8>() => *mut *mut u8, pixels as isize => isize, pixels as isize => isize,
        8isize => isize, 4isize => isize, true => bool, false => bool,
        ns_string("NSDeviceRGBColorSpace") => Id, (pixels * 4) as isize => isize, 32isize => isize);
    if rep.is_null() {
        return rep;
    }
    let data = msg!(*mut u8; rep, c"bitmapData");
    let rgba = icon::rgba(pixels, online, Ink::Template);
    unsafe { std::ptr::copy_nonoverlapping(rgba.as_ptr(), data, rgba.len()) };
    msg!(Id; rep, c"autorelease")
}

fn glyph(online: bool) -> Id {
    let points = Size {
        width: GLYPH_POINTS as f64,
        height: GLYPH_POINTS as f64,
    };
    let alloc = msg!(Id; class(c"NSImage"), c"alloc");
    let image = msg!(Id; alloc, c"initWithSize:", points => Size);
    if image.is_null() {
        return image;
    }
    for scale in GLYPH_SCALES {
        let rep = bitmap(GLYPH_POINTS * scale, online);
        if !rep.is_null() {
            msg!((); rep, c"setSize:", points => Size);
            msg!((); image, c"addRepresentation:", rep => Id);
        }
    }
    msg!((); image, c"setTemplate:", true => bool);
    msg!((); image, c"setAccessibilityDescription:", ns_string("Vesper") => Id);
    msg!(Id; image, c"autorelease")
}

fn refresh() {
    let Some((online, tooltip)) = with(|tray| (tray.online(), tray.tooltip())) else {
        return;
    };
    UI.with(|ui| {
        let mut ui = ui.borrow_mut();
        let Some(ui) = ui.as_mut() else { return };
        let button = msg!(Id; ui.status_item, c"button");
        if ui.online != Some(online) {
            ui.online = Some(online);
            let image = glyph(online);
            if image.is_null() {
                msg!((); button, c"setTitle:", ns_string(if online { "Vesper ●" } else { "Vesper" }) => Id);
            } else {
                msg!((); button, c"setImage:", image => Id);
            }
        }
        if ui.tooltip != tooltip {
            msg!((); button, c"setToolTip:", ns_string(&tooltip) => Id);
            ui.tooltip = tooltip;
        }
    });
}

fn fill(menu: Id, items: &[Item], handler: Id) {
    msg!((); menu, c"removeAllItems");
    msg!((); menu, c"setAutoenablesItems:", false => bool);
    for item in items {
        let entry = match item {
            Item::Separator => msg!(Id; class(c"NSMenuItem"), c"separatorItem"),
            Item::Label(text) => {
                let entry = new_item(text, std::ptr::null_mut());
                msg!((); entry, c"setEnabled:", false => bool);
                entry
            }
            Item::Action { label, checked, id } => {
                let entry = new_item(label, sel(c"activate:"));
                msg!((); entry, c"setTarget:", handler => Id);
                msg!((); entry, c"setTag:", *id as isize => isize);
                if *checked == Some(true) {
                    msg!((); entry, c"setState:", STATE_ON => isize);
                }
                entry
            }
            Item::Submenu { label, items } => {
                let entry = new_item(label, std::ptr::null_mut());
                let alloc = msg!(Id; class(c"NSMenu"), c"alloc");
                let sub = msg!(Id; alloc, c"initWithTitle:", ns_string(label) => Id);
                fill(sub, items, handler);
                msg!((); entry, c"setSubmenu:", sub => Id);
                msg!((); sub, c"release");
                entry
            }
        };
        msg!((); menu, c"addItem:", entry => Id);
    }
}

fn new_item(title: &str, action: Sel) -> Id {
    let alloc = msg!(Id; class(c"NSMenuItem"), c"alloc");
    let item = msg!(Id; alloc, c"initWithTitle:action:keyEquivalent:",
        ns_string(title) => Id, action => Sel, ns_string("") => Id);
    msg!(Id; item, c"autorelease")
}

fn quit() {
    super::exit();
}

fn status_item() -> Option<(Id, Id)> {
    UI.with(|ui| ui.borrow().as_ref().map(|ui| (ui.status_item, ui.menu)))
}

unsafe extern "C" fn click(_: Id, _: Sel, _: Id) {
    let Some((status_item, menu)) = status_item() else {
        return;
    };
    let app = msg!(Id; class(c"NSApplication"), c"sharedApplication");
    let event = msg!(Id; app, c"currentEvent");
    let secondary = !event.is_null()
        && (msg!(usize; event, c"type") == RIGHT_MOUSE_UP || msg!(usize; event, c"modifierFlags") & CONTROL != 0);
    if secondary {
        popover::close();
        msg!((); status_item, c"popUpStatusItemMenu:", menu => Id);
    } else {
        popover::toggle(status_item);
    }
}

unsafe extern "C" fn menu_needs_update(this: Id, _: Sel, menu: Id) {
    if let Some(items) = with(|tray| tray.fallback_menu()) {
        fill(menu, &items, this);
    }
}

unsafe extern "C" fn activate(_: Id, _: Sel, sender: Id) {
    let tag = msg!(isize; sender, c"tag") as usize;
    if with(|tray| tray.chosen(tag)).flatten() == Some(super::Action::Open) {
        if let Some((status_item, _)) = status_item() {
            popover::toggle(status_item);
        }
    } else if with(|tray| tray.activate(tag)) == Some(true) {
        quit();
    }
    refresh();
}

unsafe extern "C" fn tick(_: Id, _: Sel, _: Id) {
    with(|tray| tray.tick());
    if crate::signal::interrupted() {
        quit();
    }
    refresh();
}

fn handler_class() -> Class {
    subclass(
        c"VesperTrayHandler",
        c"NSObject",
        &[
            (c"menuNeedsUpdate:", menu_needs_update as *const c_void, c"v@:@"),
            (c"activate:", activate as *const c_void, c"v@:@"),
            (c"tick:", tick as *const c_void, c"v@:@"),
            (c"click:", click as *const c_void, c"v@:@"),
        ],
    )
}

pub fn run() -> io::Result<()> {
    let pool = unsafe { objc_autoreleasePoolPush() };
    let app = msg!(Id; class(c"NSApplication"), c"sharedApplication");
    msg!(bool; app, c"setActivationPolicy:", ACTIVATION_ACCESSORY => isize);

    let handler = msg!(Id; handler_class(), c"new");
    let bar = msg!(Id; class(c"NSStatusBar"), c"systemStatusBar");
    let status_item = msg!(Id; bar, c"statusItemWithLength:", VARIABLE_LENGTH => f64);
    msg!(Id; status_item, c"retain");

    let alloc = msg!(Id; class(c"NSMenu"), c"alloc");
    let menu = msg!(Id; alloc, c"initWithTitle:", ns_string("Vesper") => Id);
    msg!((); menu, c"setDelegate:", handler => Id);
    let button = msg!(Id; status_item, c"button");
    msg!((); button, c"setTarget:", handler => Id);
    msg!((); button, c"setAction:", sel(c"click:") => Sel);
    msg!(isize; button, c"sendActionOn:", LEFT_MOUSE_UP_MASK | RIGHT_MOUSE_UP_MASK => usize);

    UI.with(|ui| {
        *ui.borrow_mut() = Some(Ui {
            status_item,
            menu,
            online: None,
            tooltip: String::new(),
        })
    });
    refresh();
    crate::signal::install();

    let timer = msg!(Id; class(c"NSTimer"), c"timerWithTimeInterval:target:selector:userInfo:repeats:",
        super::TICK.as_secs_f64() => f64, handler => Id, sel(c"tick:") => Sel,
        std::ptr::null_mut() => Id, true => bool);
    let run_loop = msg!(Id; class(c"NSRunLoop"), c"currentRunLoop");
    let modes = unsafe { NSRunLoopCommonModes };
    msg!((); run_loop, c"addTimer:forMode:", timer => Id, modes => Id);
    unsafe { objc_autoreleasePoolPop(pool) };

    msg!((); app, c"run");
    Ok(())
}
