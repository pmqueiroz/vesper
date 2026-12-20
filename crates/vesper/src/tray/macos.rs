use super::{Item, with};
use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_void};
use std::io;

type Id = *mut c_void;
type Sel = *mut c_void;
type Class = *mut c_void;

const ACTIVATION_ACCESSORY: isize = 1;
const VARIABLE_LENGTH: f64 = -1.0;
const UTF8: usize = 4;
const STATE_ON: isize = 1;

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Class;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
    fn objc_allocateClassPair(superclass: Class, name: *const c_char, extra: usize) -> Class;
    fn objc_registerClassPair(class: Class);
    fn class_addMethod(class: Class, sel: Sel, imp: *const c_void, types: *const c_char) -> bool;
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

#[link(name = "Foundation", kind = "framework")]
unsafe extern "C" {
    static NSRunLoopCommonModes: Id;
}

fn class(name: &CStr) -> Class {
    unsafe { objc_getClass(name.as_ptr()) }
}

fn sel(name: &CStr) -> Sel {
    unsafe { sel_registerName(name.as_ptr()) }
}

macro_rules! msg {
    ($ret:ty; $obj:expr, $sel:expr $(, $arg:expr => $ty:ty)*) => {{
        let send: unsafe extern "C" fn(Id, Sel $(, $ty)*) -> $ret =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { send($obj, sel($sel) $(, $arg)*) }
    }};
}

fn ns_string(text: &str) -> Id {
    let alloc = msg!(Id; class(c"NSString"), c"alloc");
    let string = msg!(Id; alloc, c"initWithBytes:length:encoding:",
        text.as_ptr() => *const u8, text.len() => usize, UTF8 => usize);
    msg!(Id; string, c"autorelease")
}

struct Ui {
    status_item: Id,
    online: Option<bool>,
    tooltip: String,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

fn symbol(online: bool) -> Id {
    let name = if online { "speaker.wave.2.fill" } else { "speaker.slash" };
    let image = msg!(Id; class(c"NSImage"), c"imageWithSystemSymbolName:accessibilityDescription:",
        ns_string(name) => Id, ns_string("Vesper") => Id);
    if !image.is_null() {
        msg!((); image, c"setTemplate:", true => bool);
    }
    image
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
            let image = symbol(online);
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
    if let Some(tray) = super::TRAY.with(|tray| tray.borrow_mut().take()) {
        tray.stop();
    }
    std::process::exit(0);
}

unsafe extern "C" fn menu_needs_update(this: Id, _: Sel, menu: Id) {
    if let Some(items) = with(|tray| tray.menu()) {
        fill(menu, &items, this);
    }
}

unsafe extern "C" fn activate(_: Id, _: Sel, sender: Id) {
    let tag = msg!(isize; sender, c"tag");
    if with(|tray| tray.activate(tag as usize)) == Some(true) {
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
    let class = unsafe { objc_allocateClassPair(class(c"NSObject"), c"VesperTrayHandler".as_ptr(), 0) };
    let handlers: [(&CStr, *const c_void); 3] = [
        (c"menuNeedsUpdate:", menu_needs_update as *const c_void),
        (c"activate:", activate as *const c_void),
        (c"tick:", tick as *const c_void),
    ];
    for (name, imp) in handlers {
        unsafe { class_addMethod(class, sel(name), imp, c"v@:@".as_ptr()) };
    }
    unsafe { objc_registerClassPair(class) };
    class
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
    msg!((); status_item, c"setMenu:", menu => Id);

    UI.with(|ui| {
        *ui.borrow_mut() = Some(Ui {
            status_item,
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
