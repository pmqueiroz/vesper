use super::cairo::{self, Image, Painter};
use super::layout::{HEIGHT, WIDTH, build};
use super::model::{Input, Key, Platform, Popover};
use super::theme::{Appearance, Theme};
use crate::tray::{Request, Tray};
use audio::linux::dl::Library;
use std::ffi::{CStr, c_char, c_int, c_long, c_uint, c_ulong, c_void};
use std::io;
use std::time::{Duration, Instant};

type Display = *mut c_void;
type Window = c_ulong;
type Atom = c_ulong;

const TRUE_COLOR: c_int = 4;
const INPUT_OUTPUT: c_uint = 1;
const CW_BACK_PIXEL: c_ulong = 1 << 1;
const CW_BORDER_PIXEL: c_ulong = 1 << 3;
const CW_OVERRIDE_REDIRECT: c_ulong = 1 << 9;
const CW_EVENT_MASK: c_ulong = 1 << 11;
const CW_COLORMAP: c_ulong = 1 << 13;
const KEY_PRESS_MASK: c_long = 1;
const BUTTON_PRESS_MASK: c_long = 1 << 2;
const BUTTON_RELEASE_MASK: c_long = 1 << 3;
const LEAVE_WINDOW_MASK: c_long = 1 << 5;
const POINTER_MOTION_MASK: c_long = 1 << 6;
const EXPOSURE_MASK: c_long = 1 << 15;
const GRAB_MODE_ASYNC: c_int = 1;
const CURRENT_TIME: c_ulong = 0;
const KEY_PRESS: c_int = 2;
const BUTTON_PRESS: c_int = 4;
const BUTTON_RELEASE: c_int = 5;
const MOTION_NOTIFY: c_int = 6;
const LEAVE_NOTIFY: c_int = 8;
const EXPOSE: c_int = 12;
const SELECTION_REQUEST: c_int = 30;
const SELECTION_NOTIFY: c_int = 31;
const PROP_MODE_REPLACE: c_int = 0;
const XA_ATOM: Atom = 4;
const XA_CARDINAL: Atom = 6;
const ANY_PROPERTY_TYPE: Atom = 0;
const CONTROL_MASK: c_uint = 1 << 2;
const SHIFT_MASK: c_uint = 1;
const WHEEL_STEP: f32 = 40.0;
const GAP: i32 = 12;
const EDGE: i32 = 8;

#[repr(C, align(8))]
struct Event([u8; 192]);

impl Event {
    fn int(&self, at: usize) -> i32 {
        i32::from_ne_bytes(self.0[at..at + 4].try_into().unwrap())
    }

    fn ulong(&self, at: usize) -> c_ulong {
        c_ulong::from_ne_bytes(self.0[at..at + 8].try_into().unwrap())
    }

    fn set_int(&mut self, at: usize, value: i32) {
        self.0[at..at + 4].copy_from_slice(&value.to_ne_bytes());
    }

    fn set_ulong(&mut self, at: usize, value: c_ulong) {
        self.0[at..at + 8].copy_from_slice(&value.to_ne_bytes());
    }
}

#[repr(C)]
struct VisualInfo {
    visual: *mut c_void,
    id: c_ulong,
    screen: c_int,
    depth: c_int,
    class: c_int,
    red: c_ulong,
    green: c_ulong,
    blue: c_ulong,
    colormap_size: c_int,
    bits_per_rgb: c_int,
}

#[repr(C)]
struct WindowAttributes {
    background_pixmap: c_ulong,
    background_pixel: c_ulong,
    border_pixmap: c_ulong,
    border_pixel: c_ulong,
    bit_gravity: c_int,
    win_gravity: c_int,
    backing_store: c_int,
    backing_planes: c_ulong,
    backing_pixel: c_ulong,
    save_under: c_int,
    event_mask: c_long,
    do_not_propagate_mask: c_long,
    override_redirect: c_int,
    colormap: c_ulong,
    cursor: c_ulong,
}

struct Api {
    _lib: Library,
    _cairo: Library,
    open_display: unsafe extern "C" fn(*const c_char) -> Display,
    default_screen: unsafe extern "C" fn(Display) -> c_int,
    root_window: unsafe extern "C" fn(Display, c_int) -> Window,
    display_width: unsafe extern "C" fn(Display, c_int) -> c_int,
    display_height: unsafe extern "C" fn(Display, c_int) -> c_int,
    match_visual: unsafe extern "C" fn(Display, c_int, c_int, c_int, *mut VisualInfo) -> c_int,
    create_colormap: unsafe extern "C" fn(Display, Window, *mut c_void, c_int) -> c_ulong,
    create_window: unsafe extern "C" fn(
        Display,
        Window,
        c_int,
        c_int,
        c_uint,
        c_uint,
        c_uint,
        c_int,
        c_uint,
        *mut c_void,
        c_ulong,
        *mut WindowAttributes,
    ) -> Window,
    destroy_window: unsafe extern "C" fn(Display, Window) -> c_int,
    map_raised: unsafe extern "C" fn(Display, Window) -> c_int,
    grab_pointer: unsafe extern "C" fn(Display, Window, c_int, c_uint, c_int, c_int, Window, c_ulong, c_ulong) -> c_int,
    ungrab_pointer: unsafe extern "C" fn(Display, c_ulong) -> c_int,
    grab_keyboard: unsafe extern "C" fn(Display, Window, c_int, c_int, c_int, c_ulong) -> c_int,
    ungrab_keyboard: unsafe extern "C" fn(Display, c_ulong) -> c_int,
    pending: unsafe extern "C" fn(Display) -> c_int,
    next_event: unsafe extern "C" fn(Display, *mut Event) -> c_int,
    send_event: unsafe extern "C" fn(Display, Window, c_int, c_long, *mut Event) -> c_int,
    lookup_string: unsafe extern "C" fn(*mut Event, *mut c_char, c_int, *mut c_ulong, *mut c_void) -> c_int,
    flush: unsafe extern "C" fn(Display) -> c_int,
    query_pointer: unsafe extern "C" fn(
        Display,
        Window,
        *mut Window,
        *mut Window,
        *mut c_int,
        *mut c_int,
        *mut c_int,
        *mut c_int,
        *mut c_uint,
    ) -> c_int,
    intern_atom: unsafe extern "C" fn(Display, *const c_char, c_int) -> Atom,
    change_property: unsafe extern "C" fn(Display, Window, Atom, Atom, c_int, c_int, *const u8, c_int) -> c_int,
    get_property: unsafe extern "C" fn(
        Display,
        Window,
        Atom,
        c_long,
        c_long,
        c_int,
        Atom,
        *mut Atom,
        *mut c_int,
        *mut c_ulong,
        *mut c_ulong,
        *mut *mut u8,
    ) -> c_int,
    free: unsafe extern "C" fn(*mut c_void) -> c_int,
    set_selection_owner: unsafe extern "C" fn(Display, Atom, Window, c_ulong) -> c_int,
    get_selection_owner: unsafe extern "C" fn(Display, Atom) -> Window,
    convert_selection: unsafe extern "C" fn(Display, Atom, Atom, Atom, Window, c_ulong) -> c_int,
    resource_manager: unsafe extern "C" fn(Display) -> *const c_char,
    xlib_surface_create: unsafe extern "C" fn(Display, Window, *mut c_void, c_int, c_int) -> *mut c_void,
}

fn load() -> io::Result<Api> {
    let lib = Library::open(c"libX11.so.6")?;
    let cairo = Library::open(c"libcairo.so.2")?;
    unsafe {
        Ok(Api {
            open_display: lib.get(c"XOpenDisplay")?,
            default_screen: lib.get(c"XDefaultScreen")?,
            root_window: lib.get(c"XRootWindow")?,
            display_width: lib.get(c"XDisplayWidth")?,
            display_height: lib.get(c"XDisplayHeight")?,
            match_visual: lib.get(c"XMatchVisualInfo")?,
            create_colormap: lib.get(c"XCreateColormap")?,
            create_window: lib.get(c"XCreateWindow")?,
            destroy_window: lib.get(c"XDestroyWindow")?,
            map_raised: lib.get(c"XMapRaised")?,
            grab_pointer: lib.get(c"XGrabPointer")?,
            ungrab_pointer: lib.get(c"XUngrabPointer")?,
            grab_keyboard: lib.get(c"XGrabKeyboard")?,
            ungrab_keyboard: lib.get(c"XUngrabKeyboard")?,
            pending: lib.get(c"XPending")?,
            next_event: lib.get(c"XNextEvent")?,
            send_event: lib.get(c"XSendEvent")?,
            lookup_string: lib.get(c"XLookupString")?,
            flush: lib.get(c"XFlush")?,
            query_pointer: lib.get(c"XQueryPointer")?,
            intern_atom: lib.get(c"XInternAtom")?,
            change_property: lib.get(c"XChangeProperty")?,
            get_property: lib.get(c"XGetWindowProperty")?,
            free: lib.get(c"XFree")?,
            set_selection_owner: lib.get(c"XSetSelectionOwner")?,
            get_selection_owner: lib.get(c"XGetSelectionOwner")?,
            convert_selection: lib.get(c"XConvertSelection")?,
            resource_manager: lib.get(c"XResourceManagerString")?,
            xlib_surface_create: cairo.get(c"cairo_xlib_surface_create")?,
            _lib: lib,
            _cairo: cairo,
        })
    }
}

struct Atoms {
    clipboard: Atom,
    utf8: Atom,
    targets: Atom,
    paste: Atom,
    blur: Atom,
    compositor: Atom,
}

struct Open {
    window: Window,
    surface: *mut c_void,
    cr: *mut c_void,
    popover: Popover,
    theme: Theme,
    dirty: bool,
}

pub struct X11 {
    api: Api,
    display: Display,
    screen: c_int,
    root: Window,
    owner: Window,
    visual: VisualInfo,
    colormap: c_ulong,
    atoms: Atoms,
    scale: f32,
    clipboard: Option<String>,
    open: Option<Open>,
}

fn dpi_scale(resources: &str, gdk: Option<String>) -> f32 {
    let dpi = resources
        .lines()
        .find_map(|line| line.strip_prefix("Xft.dpi:"))
        .and_then(|value| value.trim().parse::<f32>().ok());
    let gdk = gdk.and_then(|value| value.parse::<f32>().ok());
    gdk.or(dpi.map(|dpi| dpi / 96.0)).unwrap_or(1.0).clamp(1.0, 4.0)
}

pub fn place(anchor: (i32, i32), size: (i32, i32), area: (i32, i32, i32, i32)) -> (i32, i32) {
    let (ax, ay) = anchor;
    let (w, h) = size;
    let (left, top, width, height) = area;
    let x = (ax - w / 2).clamp(left + EDGE, (left + width - EDGE - w).max(left + EDGE));
    let below = ay + GAP;
    let above = ay - GAP - h;
    let y = if ay > top + height / 2 { above } else { below };
    (x, y.clamp(top + EDGE, (top + height - EDGE - h).max(top + EDGE)))
}

fn key(sym: c_ulong, state: c_uint, text: &str) -> Option<Input> {
    let control = state & CONTROL_MASK != 0;
    let shift = state & SHIFT_MASK != 0;
    let key = match sym {
        0xff1b => Key::Escape,
        0xff0d | 0xff8d => Key::Enter,
        0xff08 => Key::Backspace,
        0xff09 if shift => Key::BackTab,
        0xff09 => Key::Tab,
        0xfe20 => Key::BackTab,
        0xff51 => Key::Left,
        0xff52 => Key::Up,
        0xff53 => Key::Right,
        0xff54 => Key::Down,
        0x20 => Key::Space,
        0x71 | 0x51 if control => Key::Quit,
        _ => match text.chars().next() {
            Some(c) if !control && !c.is_control() => Key::Char(c),
            _ => return None,
        },
    };
    Some(Input::Key(key))
}

impl X11 {
    pub fn connect() -> io::Result<X11> {
        cairo::api()?;
        let api = load()?;
        let display = unsafe { (api.open_display)(std::ptr::null()) };
        if display.is_null() {
            return Err(io::Error::other("cannot open the X display"));
        }
        let screen = unsafe { (api.default_screen)(display) };
        let root = unsafe { (api.root_window)(display, screen) };
        let mut visual: VisualInfo = unsafe { std::mem::zeroed() };
        if unsafe { (api.match_visual)(display, screen, 32, TRUE_COLOR, &mut visual) } == 0 {
            return Err(io::Error::other("the X server has no 32-bit visual"));
        }
        let colormap = unsafe { (api.create_colormap)(display, root, visual.visual, 0) };
        let atom = |name: &CStr| unsafe { (api.intern_atom)(display, name.as_ptr(), 0) };
        let compositor = std::ffi::CString::new(format!("_NET_WM_CM_S{screen}")).unwrap();
        let atoms = Atoms {
            clipboard: atom(c"CLIPBOARD"),
            utf8: atom(c"UTF8_STRING"),
            targets: atom(c"TARGETS"),
            paste: atom(c"VESPER_PASTE"),
            blur: atom(c"_KDE_NET_WM_BLUR_BEHIND_REGION"),
            compositor: atom(&compositor),
        };
        let resources = unsafe { (api.resource_manager)(display) };
        let resources = if resources.is_null() {
            String::new()
        } else {
            unsafe { CStr::from_ptr(resources) }.to_string_lossy().into_owned()
        };
        let mut x11 = X11 {
            api,
            display,
            screen,
            root,
            owner: 0,
            visual,
            colormap,
            atoms,
            scale: dpi_scale(&resources, std::env::var("GDK_SCALE").ok()),
            clipboard: None,
            open: None,
        };
        x11.owner = x11.create(0, 0, 1, 1, EXPOSURE_MASK);
        Ok(x11)
    }

    fn create(&self, x: i32, y: i32, w: u32, h: u32, events: c_long) -> Window {
        let mut attributes: WindowAttributes = unsafe { std::mem::zeroed() };
        attributes.colormap = self.colormap;
        attributes.override_redirect = 1;
        attributes.event_mask = events;
        let mask = CW_BACK_PIXEL | CW_BORDER_PIXEL | CW_OVERRIDE_REDIRECT | CW_EVENT_MASK | CW_COLORMAP;
        unsafe {
            (self.api.create_window)(
                self.display,
                self.root,
                x,
                y,
                w,
                h,
                0,
                32,
                INPUT_OUTPUT,
                self.visual.visual,
                mask,
                &mut attributes,
            )
        }
    }

    fn pointer(&self) -> (i32, i32) {
        let (mut root, mut child) = (0, 0);
        let (mut x, mut y, mut wx, mut wy, mut mask) = (0, 0, 0, 0, 0);
        unsafe {
            (self.api.query_pointer)(
                self.display,
                self.root,
                &mut root,
                &mut child,
                &mut x,
                &mut y,
                &mut wx,
                &mut wy,
                &mut mask,
            )
        };
        (x, y)
    }

    fn work_area(&self) -> (i32, i32, i32, i32) {
        let full = unsafe {
            (
                0,
                0,
                (self.api.display_width)(self.display, self.screen),
                (self.api.display_height)(self.display, self.screen),
            )
        };
        let atom = unsafe { (self.api.intern_atom)(self.display, c"_NET_WORKAREA".as_ptr(), 1) };
        if atom == 0 {
            return full;
        }
        let (mut kind, mut format, mut count, mut after) = (0, 0, 0, 0);
        let mut data: *mut u8 = std::ptr::null_mut();
        let status = unsafe {
            (self.api.get_property)(
                self.display,
                self.root,
                atom,
                0,
                4,
                0,
                XA_CARDINAL,
                &mut kind,
                &mut format,
                &mut count,
                &mut after,
                &mut data,
            )
        };
        if status != 0 || data.is_null() || count < 4 || format != 32 {
            return full;
        }
        let values = unsafe { std::slice::from_raw_parts(data.cast::<c_long>(), 4) };
        let area = (values[0] as i32, values[1] as i32, values[2] as i32, values[3] as i32);
        unsafe { (self.api.free)(data.cast()) };
        area
    }

    fn composited(&self) -> bool {
        unsafe { (self.api.get_selection_owner)(self.display, self.atoms.compositor) != 0 }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn open(&mut self, anchor: Option<(i32, i32)>, appearance: Appearance, popover: Popover) {
        if self.open.is_some() {
            return;
        }
        let anchor = anchor
            .filter(|&(x, y)| x > 0 || y > 0)
            .unwrap_or_else(|| self.pointer());
        let size = (
            (WIDTH * self.scale).round() as i32,
            (HEIGHT * self.scale).round() as i32,
        );
        let (x, y) = place(anchor, size, self.work_area());
        let events = KEY_PRESS_MASK
            | BUTTON_PRESS_MASK
            | BUTTON_RELEASE_MASK
            | POINTER_MOTION_MASK
            | LEAVE_WINDOW_MASK
            | EXPOSURE_MASK;
        let window = self.create(x, y, size.0 as u32, size.1 as u32, events);
        let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| desktop.contains("KDE"));
        let composited = self.composited();
        let theme = match (composited, kde) {
            (true, true) => {
                unsafe {
                    (self.api.change_property)(
                        self.display,
                        window,
                        self.atoms.blur,
                        XA_CARDINAL,
                        32,
                        PROP_MODE_REPLACE,
                        std::ptr::null(),
                        0,
                    )
                };
                Theme::new(appearance, true)
            }
            (true, false) => Theme::new(appearance, true).without_blur(),
            (false, _) => Theme::new(appearance, false),
        };
        let surface =
            unsafe { (self.api.xlib_surface_create)(self.display, window, self.visual.visual, size.0, size.1) };
        let cr = unsafe { (cairo::api().unwrap().create)(surface) };
        unsafe {
            (self.api.map_raised)(self.display, window);
            (self.api.grab_pointer)(
                self.display,
                window,
                1,
                (BUTTON_PRESS_MASK | BUTTON_RELEASE_MASK | POINTER_MOTION_MASK) as c_uint,
                GRAB_MODE_ASYNC,
                GRAB_MODE_ASYNC,
                0,
                0,
                CURRENT_TIME,
            );
            (self.api.grab_keyboard)(self.display, window, 1, GRAB_MODE_ASYNC, GRAB_MODE_ASYNC, CURRENT_TIME);
            (self.api.flush)(self.display);
        }
        self.open = Some(Open {
            window,
            surface,
            cr,
            popover,
            theme,
            dirty: true,
        });
    }

    pub fn close(&mut self) {
        let Some(open) = self.open.take() else { return };
        let cairo = cairo::api().unwrap();
        unsafe {
            (self.api.ungrab_pointer)(self.display, CURRENT_TIME);
            (self.api.ungrab_keyboard)(self.display, CURRENT_TIME);
            (cairo.destroy)(open.cr);
            (cairo.surface_destroy)(open.surface);
            (self.api.destroy_window)(self.display, open.window);
            (self.api.flush)(self.display);
        }
    }

    fn copy(&mut self, text: String) {
        self.clipboard = Some(text);
        unsafe {
            (self.api.set_selection_owner)(self.display, self.atoms.clipboard, self.owner, CURRENT_TIME);
            (self.api.flush)(self.display);
        }
    }

    fn request_paste(&self) {
        unsafe {
            (self.api.convert_selection)(
                self.display,
                self.atoms.clipboard,
                self.atoms.utf8,
                self.atoms.paste,
                self.owner,
                CURRENT_TIME,
            );
            (self.api.flush)(self.display);
        }
    }

    fn read_paste(&self) -> Option<String> {
        let (mut kind, mut format, mut count, mut after) = (0, 0, 0, 0);
        let mut data: *mut u8 = std::ptr::null_mut();
        let status = unsafe {
            (self.api.get_property)(
                self.display,
                self.owner,
                self.atoms.paste,
                0,
                256,
                1,
                ANY_PROPERTY_TYPE,
                &mut kind,
                &mut format,
                &mut count,
                &mut after,
                &mut data,
            )
        };
        if status != 0 || data.is_null() {
            return None;
        }
        let text = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(data, count as usize) }).into_owned();
        unsafe { (self.api.free)(data.cast()) };
        Some(text)
    }

    fn answer_selection(&self, event: &Event) {
        let requestor = event.ulong(40);
        let target = event.ulong(56);
        let mut property = event.ulong(64);
        let text = self.clipboard.clone().unwrap_or_default();
        unsafe {
            if target == self.atoms.targets {
                let offered = [self.atoms.targets, self.atoms.utf8];
                (self.api.change_property)(
                    self.display,
                    requestor,
                    property,
                    XA_ATOM,
                    32,
                    PROP_MODE_REPLACE,
                    offered.as_ptr().cast(),
                    offered.len() as c_int,
                );
            } else if target == self.atoms.utf8 && self.clipboard.is_some() {
                (self.api.change_property)(
                    self.display,
                    requestor,
                    property,
                    self.atoms.utf8,
                    8,
                    PROP_MODE_REPLACE,
                    text.as_ptr(),
                    text.len() as c_int,
                );
            } else {
                property = 0;
            }
        }
        let mut reply = Event([0; 192]);
        reply.set_int(0, SELECTION_NOTIFY);
        reply.set_ulong(32, requestor);
        reply.set_ulong(40, event.ulong(48));
        reply.set_ulong(48, target);
        reply.set_ulong(56, property);
        reply.set_ulong(64, event.ulong(72));
        unsafe {
            (self.api.send_event)(self.display, requestor, 0, 0, &mut reply);
            (self.api.flush)(self.display);
        }
    }

    fn translate(&mut self, event: &mut Event) -> Option<Input> {
        let open = self.open.as_ref()?;
        let window = event.ulong(32);
        let local = |event: &Event| (event.int(64) as f32 / self.scale, event.int(68) as f32 / self.scale);
        let inside = |(x, y): (f32, f32)| (0.0..WIDTH).contains(&x) && (0.0..HEIGHT).contains(&y);
        match event.int(0) {
            MOTION_NOTIFY if window == open.window => Some(Input::Move(local(event).0, local(event).1)),
            LEAVE_NOTIFY => Some(Input::Leave),
            BUTTON_PRESS => {
                let point = local(event);
                match event.int(84) {
                    4 => Some(Input::Scroll(-WHEEL_STEP)),
                    5 => Some(Input::Scroll(WHEEL_STEP)),
                    1 if window != open.window || !inside(point) => Some(Input::Key(Key::Escape)),
                    1 => Some(Input::Press(point.0, point.1)),
                    _ => None,
                }
            }
            BUTTON_RELEASE if event.int(84) == 1 => {
                let point = local(event);
                Some(Input::Release(point.0, point.1))
            }
            KEY_PRESS => {
                let mut buffer = [0 as c_char; 16];
                let mut sym: c_ulong = 0;
                let length = unsafe {
                    (self.api.lookup_string)(
                        event,
                        buffer.as_mut_ptr(),
                        buffer.len() as c_int,
                        &mut sym,
                        std::ptr::null_mut(),
                    )
                };
                let bytes: Vec<u8> = buffer[..length.max(0) as usize].iter().map(|&b| b as u8).collect();
                let state = event.int(80) as c_uint;
                if state & CONTROL_MASK != 0 && matches!(sym, 0x76 | 0x56) {
                    self.request_paste();
                    return None;
                }
                key(sym, state, &String::from_utf8_lossy(&bytes))
            }
            _ => None,
        }
    }

    pub fn pump(&mut self, tray: &mut Tray, now: Instant) -> bool {
        let mut quit = false;
        while unsafe { (self.api.pending)(self.display) } > 0 {
            let mut event = Event([0; 192]);
            unsafe { (self.api.next_event)(self.display, &mut event) };
            let input = match event.int(0) {
                SELECTION_REQUEST => {
                    self.answer_selection(&event);
                    None
                }
                SELECTION_NOTIFY if event.ulong(56) != 0 => self.read_paste().map(Input::Paste),
                EXPOSE => {
                    if let Some(open) = self.open.as_mut() {
                        open.dirty = true;
                    }
                    None
                }
                _ => self.translate(&mut event),
            };
            let Some(input) = input else { continue };
            let Some(open) = self.open.as_mut() else { continue };
            let effects = open.popover.input(input, now);
            open.dirty = true;
            for request in tray.handle(&mut open.popover, effects, now) {
                match request {
                    Request::Close => self.close(),
                    Request::Quit => quit = true,
                    Request::Copy(text) => self.copy(text),
                }
            }
        }
        quit
    }

    pub fn refresh(&mut self, tray: &mut Tray, now: Instant) {
        if let Some(open) = self.open.as_mut() {
            let due = open.popover.needs_frame(now).is_some();
            open.popover.update(tray.snapshot(), now);
            open.dirty |= due;
        }
    }

    pub fn frame(&self, now: Instant) -> Option<Duration> {
        self.open.as_ref().and_then(|open| open.popover.needs_frame(now))
    }

    pub fn draw(&mut self, now: Instant) -> io::Result<()> {
        let scale = self.scale;
        let Some(open) = self.open.as_mut() else { return Ok(()) };
        if !open.dirty {
            return Ok(());
        }
        open.dirty = false;
        let size = ((WIDTH * scale).round() as i32, (HEIGHT * scale).round() as i32);
        let image = Image::new(size.0, size.1)?;
        let painter = image.painter();
        painter.scale(scale);
        open.popover.scene = build(&open.popover, &open.theme, &painter, now);
        painter.draw(&open.popover.scene);
        let cairo = cairo::api()?;
        Painter::new(cairo, open.cr).blit(&image);
        unsafe {
            (cairo.surface_flush)(open.surface);
            (self.api.flush)(self.display);
        }
        Ok(())
    }

    pub fn new_popover(tray: &Tray, devices: super::model::Devices, now: Instant) -> Popover {
        let reduce_motion = std::env::var_os("VESPER_REDUCE_MOTION").is_some();
        Popover::new(tray.snapshot(), devices, Platform::Linux, reduce_motion, now)
    }
}

impl Drop for X11 {
    fn drop(&mut self) {
        self.close();
        unsafe { (self.api.destroy_window)(self.display, self.owner) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_the_panel_near_the_pointer_inside_the_work_area() {
        let area = (0, 0, 1920, 1080);
        assert_eq!(place((960, 10), (340, 565), area), (790, 22));
        assert_eq!(place((1900, 1070), (340, 565), area), (1572, 493));
        assert_eq!(place((5, 1070), (340, 565), area), (8, 493));
        assert_eq!(place((960, 1075), (340, 565), (0, 0, 1920, 1040)), (790, 467));
    }

    #[test]
    fn reads_the_display_scale() {
        assert_eq!(dpi_scale("Xft.dpi:\t144\nXft.antialias:\t1", None), 1.5);
        assert_eq!(dpi_scale("Xft.dpi:\t144", Some("2".into())), 2.0);
        assert_eq!(dpi_scale("", None), 1.0);
    }

    #[test]
    fn maps_keys() {
        assert_eq!(key(0xff1b, 0, ""), Some(Input::Key(Key::Escape)));
        assert_eq!(key(0xff09, SHIFT_MASK, ""), Some(Input::Key(Key::BackTab)));
        assert_eq!(key(0x71, CONTROL_MASK, "\u{11}"), Some(Input::Key(Key::Quit)));
        assert_eq!(key(0x34, 0, "4"), Some(Input::Key(Key::Char('4'))));
        assert_eq!(key(0x61, CONTROL_MASK, "\u{1}"), None);
    }
}
