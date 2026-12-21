use super::layout::{HEIGHT, RADIUS, WIDTH, build};
use super::model::{Input, Key, Platform, Popover};
use super::quartz::{Quartz, Text};
use super::theme::{Appearance, Theme};
use crate::objc::{Id, NSRunLoopCommonModes, NsPoint, NsRect, Sel, class, msg, ns_string, rect, string_of, subclass};
use crate::tray::{Request, with};
use std::cell::{Cell, RefCell};
use std::ffi::{CStr, c_void};
use std::time::{Duration, Instant};

const BORDERLESS: usize = 0;
const NONACTIVATING: usize = 1 << 7;
const BUFFERED: usize = 2;
const POP_UP_MENU_LEVEL: isize = 101;
const MATERIAL_FULL_SCREEN_UI: isize = 15;
const BLENDING_BEHIND_WINDOW: isize = 0;
const STATE_ACTIVE: isize = 1;
const RESIZE_STRETCH: isize = 1;
const MATERIAL_TINT: f32 = 0.12;
const WIDTH_SIZABLE: usize = 2;
const HEIGHT_SIZABLE: usize = 16;
const COMMAND: usize = 1 << 20;
const SHIFT: usize = 1 << 17;
const GAP: f64 = 8.0;
const EDGE: f64 = 8.0;
const FRAME: f64 = 1.0 / 60.0;
const REOPEN_GUARD: Duration = Duration::from_millis(300);

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    static NSPasteboardTypeString: Id;
}

#[repr(C)]
struct NsSize {
    w: f64,
    h: f64,
}

#[repr(C)]
struct NsEdgeInsets {
    top: f64,
    left: f64,
    bottom: f64,
    right: f64,
}

struct Open {
    panel: Id,
    view: Id,
    timer: Id,
    popover: Popover,
    theme: Theme,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
    static CLOSED_AT: Cell<Option<Instant>> = const { Cell::new(None) };
    static DELEGATE: Cell<Id> = const { Cell::new(std::ptr::null_mut()) };
}

unsafe extern "C" fn yes_imp(_: Id, _: Sel) -> bool {
    true
}

unsafe extern "C" fn yes_with(_: Id, _: Sel, _: Id) -> bool {
    true
}

unsafe extern "C" fn draw_rect(_: Id, _: Sel, _: NsRect) {
    OPEN.with(|open| {
        let mut open = open.borrow_mut();
        let Some(open) = open.as_mut() else { return };
        let context = msg!(Id; class(c"NSGraphicsContext"), c"currentContext");
        let cg = msg!(*mut c_void; context, c"CGContext");
        let now = Instant::now();
        open.popover.scene = build(&open.popover, &open.theme, &Text, now);
        Quartz::new(cg).draw(&open.popover.scene);
    });
}

fn location(view: Id, event: Id) -> (f32, f32) {
    let point = msg!(NsPoint; event, c"locationInWindow");
    let local = msg!(NsPoint; view, c"convertPoint:fromView:", point => NsPoint, std::ptr::null_mut::<c_void>() => Id);
    (local.x as f32, local.y as f32)
}

fn key(code: u16, flags: usize, text: &str) -> Option<Input> {
    let command = flags & COMMAND != 0;
    let key = match code {
        53 => Key::Escape,
        36 | 76 => Key::Enter,
        51 => Key::Backspace,
        48 if flags & SHIFT != 0 => Key::BackTab,
        48 => Key::Tab,
        123 => Key::Left,
        124 => Key::Right,
        125 => Key::Down,
        126 => Key::Up,
        49 => Key::Space,
        12 if command => Key::Quit,
        9 if command => return Some(Input::Paste(paste())),
        _ => match text.chars().next() {
            Some(c) if !command && !c.is_control() => Key::Char(c),
            _ => return None,
        },
    };
    Some(Input::Key(key))
}

fn paste() -> String {
    let board = msg!(Id; class(c"NSPasteboard"), c"generalPasteboard");
    let kind = unsafe { NSPasteboardTypeString };
    string_of(msg!(Id; board, c"stringForType:", kind => Id))
}

fn copy(text: &str) {
    let board = msg!(Id; class(c"NSPasteboard"), c"generalPasteboard");
    msg!(isize; board, c"clearContents");
    let (text, kind) = (ns_string(text), unsafe { NSPasteboardTypeString });
    msg!(bool; board, c"setString:forType:", text => Id, kind => Id);
}

fn deliver(input: Input) {
    let now = Instant::now();
    let requests = OPEN.with(|open| {
        let mut open = open.borrow_mut();
        let open = open.as_mut()?;
        let effects = open.popover.input(input, now);
        let requests = with(|tray| tray.handle(&mut open.popover, effects, now));
        msg!((); open.view, c"setNeedsDisplay:", true => bool);
        requests
    });
    for request in requests.unwrap_or_default() {
        match request {
            Request::Close => close(),
            Request::Copy(text) => copy(&text),
            Request::Quit => crate::tray::exit(),
        }
    }
}

unsafe extern "C" fn mouse_down(this: Id, _: Sel, event: Id) {
    let (x, y) = location(this, event);
    deliver(Input::Press(x, y));
}

unsafe extern "C" fn mouse_up(this: Id, _: Sel, event: Id) {
    let (x, y) = location(this, event);
    deliver(Input::Release(x, y));
}

unsafe extern "C" fn mouse_moved(this: Id, _: Sel, event: Id) {
    let (x, y) = location(this, event);
    deliver(Input::Move(x, y));
}

unsafe extern "C" fn mouse_exited(_: Id, _: Sel, _: Id) {
    deliver(Input::Leave);
}

unsafe extern "C" fn scroll_wheel(_: Id, _: Sel, event: Id) {
    let delta = msg!(f64; event, c"scrollingDeltaY");
    let precise = msg!(bool; event, c"hasPreciseScrollingDeltas");
    let delta = if precise { delta } else { delta * 10.0 };
    deliver(Input::Scroll(-delta as f32));
}

unsafe extern "C" fn key_down(_: Id, _: Sel, event: Id) {
    let code = msg!(u16; event, c"keyCode");
    let flags = msg!(usize; event, c"modifierFlags");
    let text = string_of(msg!(Id; event, c"characters"));
    if let Some(input) = key(code, flags, &text) {
        deliver(input);
    }
}

unsafe extern "C" fn resigned(_: Id, _: Sel, _: Id) {
    close();
}

unsafe extern "C" fn frame(_: Id, _: Sel, _: Id) {
    let now = Instant::now();
    OPEN.with(|open| {
        let mut open = open.borrow_mut();
        let Some(open) = open.as_mut() else { return };
        let due = open.popover.needs_frame(now).is_some();
        if let Some(snapshot) = with(|tray| tray.snapshot()) {
            open.popover.update(snapshot, now);
        }
        msg!((); open.panel, c"setAlphaValue:", open.popover.opened.value(now) as f64 => f64);
        if due {
            msg!((); open.view, c"setNeedsDisplay:", true => bool);
        }
    });
}

fn panel_class() -> Id {
    subclass(
        c"VesperPopoverPanel",
        c"NSPanel",
        &[(c"canBecomeKeyWindow", yes_imp as *const c_void, c"c@:")],
    )
}

fn view_class() -> Id {
    let events: [(&CStr, *const c_void); 6] = [
        (c"mouseDown:", mouse_down as *const c_void),
        (c"mouseUp:", mouse_up as *const c_void),
        (c"mouseMoved:", mouse_moved as *const c_void),
        (c"mouseExited:", mouse_exited as *const c_void),
        (c"scrollWheel:", scroll_wheel as *const c_void),
        (c"keyDown:", key_down as *const c_void),
    ];
    let mut methods: Vec<(&CStr, *const c_void, &CStr)> =
        events.iter().map(|&(name, imp)| (name, imp, c"v@:@")).collect();
    methods.extend([
        (c"isFlipped", yes_imp as *const c_void, c"c@:"),
        (c"acceptsFirstResponder", yes_imp as *const c_void, c"c@:"),
        (c"acceptsFirstMouse:", yes_with as *const c_void, c"c@:@"),
        (
            c"drawRect:",
            draw_rect as *const c_void,
            c"v@:{CGRect={CGPoint=dd}{CGSize=dd}}",
        ),
    ]);
    subclass(c"VesperPopoverView", c"NSView", &methods)
}

fn delegate() -> Id {
    let existing = DELEGATE.with(Cell::get);
    if !existing.is_null() {
        return existing;
    }
    let class = subclass(
        c"VesperPopoverDelegate",
        c"NSObject",
        &[
            (c"windowDidResignKey:", resigned as *const c_void, c"v@:@"),
            (c"frame:", frame as *const c_void, c"v@:@"),
        ],
    );
    let created = msg!(Id; class, c"new");
    DELEGATE.with(|cell| cell.set(created));
    created
}

fn flag(selector: &CStr) -> bool {
    let workspace = msg!(Id; class(c"NSWorkspace"), c"sharedWorkspace");
    msg!(bool; workspace, selector)
}

fn appearance() -> Appearance {
    let app = msg!(Id; class(c"NSApplication"), c"sharedApplication");
    let current = msg!(Id; app, c"effectiveAppearance");
    if string_of(msg!(Id; current, c"name")).contains("Dark") {
        Appearance::Dark
    } else {
        Appearance::Light
    }
}

pub fn place(button: NsRect, visible: NsRect) -> NsPoint {
    let (w, h) = (WIDTH as f64, HEIGHT as f64);
    let x = (button.x + button.w / 2.0 - w / 2.0).clamp(
        visible.x + EDGE,
        (visible.x + visible.w - EDGE - w).max(visible.x + EDGE),
    );
    let y = (button.y - GAP - h).clamp(
        visible.y + EDGE,
        (visible.y + visible.h - EDGE - h).max(visible.y + EDGE),
    );
    NsPoint { x, y }
}

pub fn is_open() -> bool {
    OPEN.with(|open| open.borrow().is_some())
}

pub fn toggle(status_item: Id) {
    if is_open() {
        close();
        return;
    }
    if CLOSED_AT.with(Cell::get).is_some_and(|at| at.elapsed() < REOPEN_GUARD) {
        return;
    }
    open(status_item);
}

fn open(status_item: Id) {
    let now = Instant::now();
    let Some(popover) = with(|tray| {
        let devices = tray.devices();
        Popover::new(
            tray.snapshot(),
            devices,
            Platform::Mac,
            flag(c"accessibilityDisplayShouldReduceMotion"),
            now,
        )
    }) else {
        return;
    };
    let translucent = !flag(c"accessibilityDisplayShouldReduceTransparency");
    let theme = if translucent {
        Theme::new(appearance(), true).over_material(MATERIAL_TINT)
    } else {
        Theme::new(appearance(), false)
    };
    let button = msg!(Id; status_item, c"button");
    let button_window = msg!(Id; button, c"window");
    let anchor = rect(button_window, c"frame");
    let screen = msg!(Id; button_window, c"screen");
    let visible = if screen.is_null() {
        anchor
    } else {
        rect(screen, c"visibleFrame")
    };
    let origin = place(anchor, visible);
    let frame = NsRect {
        x: origin.x,
        y: origin.y,
        w: WIDTH as f64,
        h: HEIGHT as f64,
    };
    let bounds = NsRect {
        x: 0.0,
        y: 0.0,
        ..frame
    };
    let alloc = msg!(Id; panel_class(), c"alloc");
    let panel = msg!(Id; alloc, c"initWithContentRect:styleMask:backing:defer:",
        frame => NsRect, BORDERLESS | NONACTIVATING => usize, BUFFERED => usize, false => bool);
    msg!((); panel, c"setLevel:", POP_UP_MENU_LEVEL => isize);
    msg!((); panel, c"setOpaque:", false => bool);
    let clear = msg!(Id; class(c"NSColor"), c"clearColor");
    msg!((); panel, c"setBackgroundColor:", clear => Id);
    msg!((); panel, c"setHasShadow:", true => bool);
    msg!((); panel, c"setHidesOnDeactivate:", false => bool);
    msg!((); panel, c"setAcceptsMouseMovedEvents:", true => bool);
    msg!((); panel, c"setReleasedWhenClosed:", false => bool);
    msg!((); panel, c"setDelegate:", delegate() => Id);
    msg!((); panel, c"setAlphaValue:", popover.opened.value(now) as f64 => f64);
    let root = if translucent {
        let alloc = msg!(Id; class(c"NSVisualEffectView"), c"alloc");
        let effect = msg!(Id; alloc, c"initWithFrame:", bounds => NsRect);
        msg!((); effect, c"setMaterial:", MATERIAL_FULL_SCREEN_UI => isize);
        msg!((); effect, c"setBlendingMode:", BLENDING_BEHIND_WINDOW => isize);
        msg!((); effect, c"setState:", STATE_ACTIVE => isize);
        let mask = rounded_mask();
        msg!((); effect, c"setMaskImage:", mask => Id);
        msg!((); mask, c"release");
        effect
    } else {
        let alloc = msg!(Id; class(c"NSView"), c"alloc");
        msg!(Id; alloc, c"initWithFrame:", bounds => NsRect)
    };
    let alloc = msg!(Id; view_class(), c"alloc");
    let view = msg!(Id; alloc, c"initWithFrame:", bounds => NsRect);
    msg!((); view, c"setAutoresizingMask:", WIDTH_SIZABLE | HEIGHT_SIZABLE => usize);
    msg!((); root, c"addSubview:", view => Id);
    msg!((); panel, c"setContentView:", root => Id);
    msg!((); view, c"release");
    msg!((); root, c"release");
    let timer = msg!(Id; class(c"NSTimer"), c"timerWithTimeInterval:target:selector:userInfo:repeats:",
        FRAME => f64, delegate() => Id, crate::objc::sel(c"frame:") => Sel,
        std::ptr::null_mut::<c_void>() => Id, true => bool);
    let run_loop = msg!(Id; class(c"NSRunLoop"), c"currentRunLoop");
    let modes = unsafe { NSRunLoopCommonModes };
    msg!((); run_loop, c"addTimer:forMode:", timer => Id, modes => Id);
    OPEN.with(|cell| {
        *cell.borrow_mut() = Some(Open {
            panel,
            view,
            timer,
            popover,
            theme,
        })
    });
    msg!((); panel, c"makeKeyAndOrderFront:", std::ptr::null_mut::<c_void>() => Id);
    msg!(bool; panel, c"makeFirstResponder:", view => Id);
    msg!((); panel, c"invalidateShadow");
}

pub fn close() {
    let Some(open) = OPEN.with(|cell| cell.borrow_mut().take()) else {
        return;
    };
    CLOSED_AT.with(|cell| cell.set(Some(Instant::now())));
    msg!((); open.timer, c"invalidate");
    msg!((); open.panel, c"setDelegate:", std::ptr::null_mut::<c_void>() => Id);
    msg!((); open.panel, c"orderOut:", std::ptr::null_mut::<c_void>() => Id);
    msg!(Id; open.panel, c"autorelease");
}

fn rounded_mask() -> Id {
    let radius = RADIUS as f64;
    let side = radius * 2.0 + 1.0;
    let alloc = msg!(Id; class(c"NSImage"), c"alloc");
    let image = msg!(Id; alloc, c"initWithSize:", NsSize { w: side, h: side } => NsSize);
    msg!((); image, c"lockFocus");
    let black = msg!(Id; class(c"NSColor"), c"blackColor");
    msg!((); black, c"set");
    let shape = NsRect {
        x: 0.0,
        y: 0.0,
        w: side,
        h: side,
    };
    let path = msg!(Id; class(c"NSBezierPath"), c"bezierPathWithRoundedRect:xRadius:yRadius:",
        shape => NsRect, radius => f64, radius => f64);
    msg!((); path, c"fill");
    msg!((); image, c"unlockFocus");
    let insets = NsEdgeInsets {
        top: radius,
        left: radius,
        bottom: radius,
        right: radius,
    };
    msg!((); image, c"setCapInsets:", insets => NsEdgeInsets);
    msg!((); image, c"setResizingMode:", RESIZE_STRETCH => isize);
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hangs_below_the_menu_bar_item_inside_the_screen() {
        let visible = NsRect {
            x: 0.0,
            y: 0.0,
            w: 1440.0,
            h: 875.0,
        };
        let button = NsRect {
            x: 1200.0,
            y: 875.0,
            w: 30.0,
            h: 24.0,
        };
        assert_eq!(place(button, visible), NsPoint { x: 1045.0, y: 302.0 });
        let corner = NsRect { x: 1420.0, ..button };
        assert_eq!(place(corner, visible).x, 1440.0 - 8.0 - 340.0);
    }

    #[test]
    fn maps_keys() {
        assert_eq!(key(53, 0, "\u{1b}"), Some(Input::Key(Key::Escape)));
        assert_eq!(key(48, SHIFT, "\t"), Some(Input::Key(Key::BackTab)));
        assert_eq!(key(12, COMMAND, "q"), Some(Input::Key(Key::Quit)));
        assert_eq!(key(21, 0, "4"), Some(Input::Key(Key::Char('4'))));
        assert_eq!(key(0, COMMAND, "a"), None);
    }
}
