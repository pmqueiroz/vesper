use super::icon::{self, Ink};
use super::{Action, Item, with};
use crate::popover::theme::Appearance;
use crate::popover::x11::X11;
use audio::linux::dl::Library;
use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::io;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const ITEM_PATH: &CStr = c"/StatusNotifierItem";
const MENU_PATH: &CStr = c"/MenuBar";
const ITEM_IFACE: &str = "org.kde.StatusNotifierItem";
const MENU_IFACE: &str = "com.canonical.dbusmenu";
const PROPS_IFACE: &str = "org.freedesktop.DBus.Properties";
const WATCHER: &CStr = c"org.kde.StatusNotifierWatcher";
const WATCHER_MATCH: &CStr =
    c"type='signal',interface='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.kde.StatusNotifierWatcher'";
const PORTAL: &CStr = c"org.freedesktop.portal.Desktop";
const PORTAL_PATH: &CStr = c"/org/freedesktop/portal/desktop";
const SETTINGS_IFACE: &CStr = c"org.freedesktop.portal.Settings";
const APPEARANCE: &str = "org.freedesktop.appearance";
const COLOR_SCHEME: &str = "color-scheme";
const PREFER_LIGHT: u32 = 2;
const COLOR_SCHEME_MATCH: &CStr = c"type='signal',interface='org.freedesktop.portal.Settings',member='SettingChanged',arg0='org.freedesktop.appearance',arg1='color-scheme'";
const PORTAL_TIMEOUT_MS: c_int = 500;
const MENU_REFRESH: Duration = Duration::from_secs(2);
const ICON_SIZES: [usize; 3] = [22, 24, 48];

const TYPE_ARRAY: c_int = b'a' as c_int;
const TYPE_BOOLEAN: c_int = b'b' as c_int;
const TYPE_BYTE: c_int = b'y' as c_int;
const TYPE_DICT_ENTRY: c_int = b'e' as c_int;
const TYPE_INT32: c_int = b'i' as c_int;
const TYPE_OBJECT_PATH: c_int = b'o' as c_int;
const TYPE_STRING: c_int = b's' as c_int;
const TYPE_STRUCT: c_int = b'r' as c_int;
const TYPE_UINT32: c_int = b'u' as c_int;
const TYPE_VARIANT: c_int = b'v' as c_int;
const MESSAGE_METHOD_CALL: c_int = 1;
const MESSAGE_SIGNAL: c_int = 4;
const HANDLED: c_int = 0;
const NOT_YET_HANDLED: c_int = 1;

#[repr(C, align(8))]
struct Iter([u8; 128]);

impl Iter {
    fn new() -> Self {
        Self([0; 128])
    }
}

#[repr(C, align(8))]
struct Error([u8; 64]);

type Conn = *mut c_void;
type Msg = *mut c_void;
type Filter = unsafe extern "C" fn(Conn, Msg, *mut c_void) -> c_int;

struct Api {
    _lib: Library,
    error_init: unsafe extern "C" fn(*mut Error),
    error_is_set: unsafe extern "C" fn(*const Error) -> u32,
    error_free: unsafe extern "C" fn(*mut Error),
    bus_get: unsafe extern "C" fn(c_int, *mut Error) -> Conn,
    bus_request_name: unsafe extern "C" fn(Conn, *const c_char, u32, *mut Error) -> c_int,
    bus_add_match: unsafe extern "C" fn(Conn, *const c_char, *mut Error),
    bus_name_has_owner: unsafe extern "C" fn(Conn, *const c_char, *mut Error) -> u32,
    add_filter: unsafe extern "C" fn(Conn, Filter, *mut c_void, *mut c_void) -> u32,
    read_write_dispatch: unsafe extern "C" fn(Conn, c_int) -> u32,
    send: unsafe extern "C" fn(Conn, Msg, *mut u32) -> u32,
    send_with_reply_and_block: unsafe extern "C" fn(Conn, Msg, c_int, *mut Error) -> Msg,
    flush: unsafe extern "C" fn(Conn),
    new_method_call: unsafe extern "C" fn(*const c_char, *const c_char, *const c_char, *const c_char) -> Msg,
    new_method_return: unsafe extern "C" fn(Msg) -> Msg,
    new_signal: unsafe extern "C" fn(*const c_char, *const c_char, *const c_char) -> Msg,
    new_error: unsafe extern "C" fn(Msg, *const c_char, *const c_char) -> Msg,
    message_unref: unsafe extern "C" fn(Msg),
    get_type: unsafe extern "C" fn(Msg) -> c_int,
    get_path: unsafe extern "C" fn(Msg) -> *const c_char,
    get_interface: unsafe extern "C" fn(Msg) -> *const c_char,
    get_member: unsafe extern "C" fn(Msg) -> *const c_char,
    iter_init: unsafe extern "C" fn(Msg, *mut Iter) -> u32,
    iter_init_append: unsafe extern "C" fn(Msg, *mut Iter),
    iter_get_arg_type: unsafe extern "C" fn(*mut Iter) -> c_int,
    iter_get_basic: unsafe extern "C" fn(*mut Iter, *mut c_void),
    iter_next: unsafe extern "C" fn(*mut Iter) -> u32,
    iter_recurse: unsafe extern "C" fn(*mut Iter, *mut Iter),
    append_basic: unsafe extern "C" fn(*mut Iter, c_int, *const c_void) -> u32,
    open_container: unsafe extern "C" fn(*mut Iter, c_int, *const c_char, *mut Iter) -> u32,
    close_container: unsafe extern "C" fn(*mut Iter, *mut Iter) -> u32,
    append_fixed_array: unsafe extern "C" fn(*mut Iter, c_int, *const c_void, c_int) -> u32,
}

static API: OnceLock<Api> = OnceLock::new();

fn api() -> &'static Api {
    API.get().expect("dbus api loaded")
}

fn load() -> io::Result<&'static Api> {
    if let Some(api) = API.get() {
        return Ok(api);
    }
    let lib = Library::open(c"libdbus-1.so.3")?;
    let api = unsafe {
        Api {
            error_init: lib.get(c"dbus_error_init")?,
            error_is_set: lib.get(c"dbus_error_is_set")?,
            error_free: lib.get(c"dbus_error_free")?,
            bus_get: lib.get(c"dbus_bus_get")?,
            bus_request_name: lib.get(c"dbus_bus_request_name")?,
            bus_add_match: lib.get(c"dbus_bus_add_match")?,
            bus_name_has_owner: lib.get(c"dbus_bus_name_has_owner")?,
            add_filter: lib.get(c"dbus_connection_add_filter")?,
            read_write_dispatch: lib.get(c"dbus_connection_read_write_dispatch")?,
            send: lib.get(c"dbus_connection_send")?,
            send_with_reply_and_block: lib.get(c"dbus_connection_send_with_reply_and_block")?,
            flush: lib.get(c"dbus_connection_flush")?,
            new_method_call: lib.get(c"dbus_message_new_method_call")?,
            new_method_return: lib.get(c"dbus_message_new_method_return")?,
            new_signal: lib.get(c"dbus_message_new_signal")?,
            new_error: lib.get(c"dbus_message_new_error")?,
            message_unref: lib.get(c"dbus_message_unref")?,
            get_type: lib.get(c"dbus_message_get_type")?,
            get_path: lib.get(c"dbus_message_get_path")?,
            get_interface: lib.get(c"dbus_message_get_interface")?,
            get_member: lib.get(c"dbus_message_get_member")?,
            iter_init: lib.get(c"dbus_message_iter_init")?,
            iter_init_append: lib.get(c"dbus_message_iter_init_append")?,
            iter_get_arg_type: lib.get(c"dbus_message_iter_get_arg_type")?,
            iter_get_basic: lib.get(c"dbus_message_iter_get_basic")?,
            iter_next: lib.get(c"dbus_message_iter_next")?,
            iter_recurse: lib.get(c"dbus_message_iter_recurse")?,
            append_basic: lib.get(c"dbus_message_iter_append_basic")?,
            open_container: lib.get(c"dbus_message_iter_open_container")?,
            close_container: lib.get(c"dbus_message_iter_close_container")?,
            append_fixed_array: lib.get(c"dbus_message_iter_append_fixed_array")?,
            _lib: lib,
        }
    };
    Ok(API.get_or_init(|| api))
}

fn text(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned()
}

fn cstring(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap()
}

struct Writer(*mut Iter);

impl Writer {
    fn basic<T>(&self, kind: c_int, value: &T) {
        unsafe { (api().append_basic)(self.0, kind, (value as *const T).cast()) };
    }

    fn str(&self, value: &str) {
        let value = cstring(value);
        self.basic(TYPE_STRING, &value.as_ptr());
    }

    fn path(&self, value: &CStr) {
        self.basic(TYPE_OBJECT_PATH, &value.as_ptr());
    }

    fn i32(&self, value: i32) {
        self.basic(TYPE_INT32, &value);
    }

    fn u32(&self, value: u32) {
        self.basic(TYPE_UINT32, &value);
    }

    fn bool(&self, value: bool) {
        self.basic(TYPE_BOOLEAN, &(value as u32));
    }

    fn bytes(&self, value: &[u8]) {
        self.container(TYPE_ARRAY, Some(c"y"), |array| unsafe {
            let ptr = value.as_ptr();
            (api().append_fixed_array)(array.0, TYPE_BYTE, (&raw const ptr).cast(), value.len() as c_int);
        });
    }

    fn container(&self, kind: c_int, signature: Option<&CStr>, body: impl FnOnce(&Writer)) {
        let mut sub = Iter::new();
        let signature = signature.map_or(std::ptr::null(), CStr::as_ptr);
        unsafe { (api().open_container)(self.0, kind, signature, &mut sub) };
        body(&Writer(&mut sub));
        unsafe { (api().close_container)(self.0, &mut sub) };
    }

    fn value(&self, value: &Value) {
        let signature = value.signature();
        self.container(TYPE_VARIANT, Some(&signature), |inner| inner.raw(value));
    }

    fn raw(&self, value: &Value) {
        match value {
            Value::Str(text) => self.str(text),
            Value::Bool(flag) => self.bool(*flag),
            Value::I32(number) => self.i32(*number),
            Value::U32(number) => self.u32(*number),
            Value::Path(path) => self.path(path),
            Value::Strings(list) => self.container(TYPE_ARRAY, Some(c"s"), |array| {
                list.iter().for_each(|item| array.str(item))
            }),
            Value::Pixmaps(glyph) => self.pixmaps(*glyph),
            Value::ToolTip(title, glyph) => self.container(TYPE_STRUCT, None, |tip| {
                tip.str("");
                tip.pixmaps(*glyph);
                tip.str(title);
                tip.str("");
            }),
        }
    }

    fn pixmaps(&self, glyph: Glyph) {
        self.container(TYPE_ARRAY, Some(c"(iiay)"), |array| {
            for size in ICON_SIZES {
                let argb: Vec<u8> = icon::rgba(size, glyph.online, glyph.ink)
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|&[r, g, b, a]| [a, r, g, b])
                    .collect();
                array.container(TYPE_STRUCT, None, |pixmap| {
                    pixmap.i32(size as i32);
                    pixmap.i32(size as i32);
                    pixmap.bytes(&argb);
                });
            }
        });
    }

    fn props(&self, props: &[(&str, Value)]) {
        self.container(TYPE_ARRAY, Some(c"{sv}"), |dict| {
            for (name, value) in props {
                dict.container(TYPE_DICT_ENTRY, None, |entry| {
                    entry.str(name);
                    entry.value(value);
                });
            }
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Glyph {
    online: bool,
    ink: Ink,
}

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Str(String),
    Bool(bool),
    I32(i32),
    U32(u32),
    Path(&'static CStr),
    Strings(Vec<String>),
    Pixmaps(Glyph),
    ToolTip(String, Glyph),
}

impl Value {
    fn signature(&self) -> CString {
        let signature = match self {
            Value::Str(_) => "s",
            Value::Bool(_) => "b",
            Value::I32(_) => "i",
            Value::U32(_) => "u",
            Value::Path(_) => "o",
            Value::Strings(_) => "as",
            Value::Pixmaps(_) => "a(iiay)",
            Value::ToolTip(..) => "(sa(iiay)ss)",
        };
        cstring(signature)
    }
}

struct Reader(Iter);

impl Reader {
    fn new(message: Msg) -> Self {
        let mut iter = Iter::new();
        unsafe { (api().iter_init)(message, &mut iter) };
        Self(iter)
    }

    fn kind(&mut self) -> c_int {
        unsafe { (api().iter_get_arg_type)(&mut self.0) }
    }

    fn i32(&mut self) -> Option<i32> {
        (self.kind() == TYPE_INT32).then(|| {
            let mut value = 0i32;
            unsafe {
                (api().iter_get_basic)(&mut self.0, (&raw mut value).cast());
                (api().iter_next)(&mut self.0);
            }
            value
        })
    }

    fn str(&mut self) -> Option<String> {
        (self.kind() == TYPE_STRING).then(|| {
            let mut value: *const c_char = std::ptr::null();
            unsafe {
                (api().iter_get_basic)(&mut self.0, (&raw mut value).cast());
                (api().iter_next)(&mut self.0);
            }
            text(value)
        })
    }

    fn u32_in_variant(&mut self) -> Option<u32> {
        let mut inner = Reader(Iter::new());
        match self.kind() {
            TYPE_VARIANT => {
                unsafe { (api().iter_recurse)(&mut self.0, &mut inner.0) };
                inner.u32_in_variant()
            }
            TYPE_UINT32 => {
                let mut value = 0u32;
                unsafe { (api().iter_get_basic)(&mut self.0, (&raw mut value).cast()) };
                Some(value)
            }
            _ => None,
        }
    }

    fn i32_array(&mut self) -> Vec<i32> {
        if self.kind() != TYPE_ARRAY {
            return Vec::new();
        }
        let mut sub = Reader(Iter::new());
        unsafe { (api().iter_recurse)(&mut self.0, &mut sub.0) };
        let mut values = Vec::new();
        while let Some(value) = sub.i32() {
            values.push(value);
        }
        unsafe { (api().iter_next)(&mut self.0) };
        values
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Node {
    props: Vec<(&'static str, Value)>,
    action: Option<usize>,
    children: Vec<i32>,
}

fn mnemonic_safe(label: &str) -> String {
    label.replace('_', "__")
}

fn flatten(items: &[Item]) -> Vec<Node> {
    fn add(nodes: &mut Vec<Node>, items: &[Item]) -> Vec<i32> {
        let mut ids = Vec::new();
        for item in items {
            let index = nodes.len();
            nodes.push(Node {
                props: Vec::new(),
                action: None,
                children: Vec::new(),
            });
            ids.push(index as i32);
            let (props, action, children) = match item {
                Item::Separator => (vec![("type", Value::Str("separator".into()))], None, Vec::new()),
                Item::Label(label) => (
                    vec![
                        ("label", Value::Str(mnemonic_safe(label))),
                        ("enabled", Value::Bool(false)),
                    ],
                    None,
                    Vec::new(),
                ),
                Item::Action { label, checked, id } => {
                    let mut props = vec![("label", Value::Str(mnemonic_safe(label)))];
                    if let Some(checked) = checked {
                        props.push(("toggle-type", Value::Str("checkmark".into())));
                        props.push(("toggle-state", Value::I32(*checked as i32)));
                    }
                    (props, Some(*id), Vec::new())
                }
                Item::Submenu { label, items } => (
                    vec![
                        ("label", Value::Str(mnemonic_safe(label))),
                        ("children-display", Value::Str("submenu".into())),
                    ],
                    None,
                    add(nodes, items),
                ),
            };
            nodes[index] = Node {
                props,
                action,
                children,
            };
        }
        ids
    }
    let mut nodes = vec![Node {
        props: vec![("children-display", Value::Str("submenu".into()))],
        action: None,
        children: Vec::new(),
    }];
    nodes[0].children = add(&mut nodes, items);
    nodes
}

struct State {
    conn: Conn,
    service: CString,
    nodes: Vec<Node>,
    revision: u32,
    online: bool,
    ink: Ink,
    appearance: Appearance,
    tooltip: String,
    quit: bool,
    popover: Option<X11>,
}

impl State {
    fn glyph(&self) -> Glyph {
        Glyph {
            online: self.online,
            ink: self.ink,
        }
    }
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn state<R>(body: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|state| body(state.borrow_mut().as_mut().expect("tray state")))
}

fn send(conn: Conn, message: Msg) {
    unsafe {
        (api().send)(conn, message, std::ptr::null_mut());
        (api().message_unref)(message);
    }
}

fn signal(conn: Conn, path: &CStr, iface: &str, name: &str, body: impl FnOnce(&Writer)) {
    let (iface, name) = (cstring(iface), cstring(name));
    let message = unsafe { (api().new_signal)(path.as_ptr(), iface.as_ptr(), name.as_ptr()) };
    let mut iter = Iter::new();
    unsafe { (api().iter_init_append)(message, &mut iter) };
    body(&Writer(&mut iter));
    send(conn, message);
}

fn refresh_menu() -> bool {
    let custom = state(|state| state.popover.is_some());
    let Some(items) = with(|tray| if custom { tray.fallback_menu() } else { tray.menu() }) else {
        return false;
    };
    let nodes = flatten(&items);
    state(|state| {
        if state.nodes == nodes {
            return false;
        }
        state.nodes = nodes;
        state.revision += 1;
        let (conn, revision) = (state.conn, state.revision);
        signal(conn, MENU_PATH, MENU_IFACE, "LayoutUpdated", |args| {
            args.u32(revision);
            args.i32(0);
        });
        true
    })
}

fn item_props(state: &State) -> Vec<(&'static str, Value)> {
    vec![
        ("Category", Value::Str("Hardware".into())),
        ("Id", Value::Str("vesper".into())),
        ("Title", Value::Str("Vesper".into())),
        ("Status", Value::Str("Active".into())),
        ("IconName", Value::Str(String::new())),
        ("IconPixmap", Value::Pixmaps(state.glyph())),
        ("ToolTip", Value::ToolTip(state.tooltip.clone(), state.glyph())),
        ("ItemIsMenu", Value::Bool(state.popover.is_none())),
        ("Menu", Value::Path(MENU_PATH)),
        ("WindowId", Value::I32(0)),
    ]
}

fn menu_props() -> Vec<(&'static str, Value)> {
    vec![
        ("Version", Value::U32(3)),
        ("TextDirection", Value::Str("ltr".into())),
        ("Status", Value::Str("normal".into())),
        ("IconThemePath", Value::Strings(Vec::new())),
    ]
}

fn write_layout(out: &Writer, nodes: &[Node], id: i32, depth: i32) {
    let Some(node) = nodes.get(id as usize) else {
        return;
    };
    out.container(TYPE_STRUCT, None, |layout| {
        layout.i32(id);
        layout.props(&node.props);
        layout.container(TYPE_ARRAY, Some(c"v"), |children| {
            if depth == 0 {
                return;
            }
            for &child in &node.children {
                children.container(TYPE_VARIANT, Some(c"(ia{sv}av)"), |variant| {
                    write_layout(variant, nodes, child, depth - 1)
                });
            }
        });
    });
}

enum Reply {
    Empty,
    With(Box<dyn FnOnce(&Writer)>),
    Error(&'static str),
    Ignore,
}

fn handle(path: &str, iface: &str, member: &str, args: &mut Reader) -> Reply {
    match (path, iface, member) {
        (_, PROPS_IFACE, "Get") => {
            let (target, name) = (args.str().unwrap_or_default(), args.str().unwrap_or_default());
            let props = if target == ITEM_IFACE {
                state(|state| item_props(state))
            } else {
                menu_props()
            };
            match props.into_iter().find(|(prop, _)| *prop == name) {
                Some((_, value)) => Reply::With(Box::new(move |out| out.value(&value))),
                None => Reply::Error("org.freedesktop.DBus.Error.UnknownProperty"),
            }
        }
        (_, PROPS_IFACE, "GetAll") => {
            let props = if args.str().as_deref() == Some(ITEM_IFACE) {
                state(|state| item_props(state))
            } else {
                menu_props()
            };
            Reply::With(Box::new(move |out| out.props(&props)))
        }
        (_, ITEM_IFACE, "Activate") => {
            let (x, y) = (args.i32().unwrap_or(0), args.i32().unwrap_or(0));
            toggle_popover(Some((x, y)));
            Reply::Empty
        }
        (_, ITEM_IFACE, "SecondaryActivate" | "ContextMenu" | "Scroll") => Reply::Empty,
        (_, MENU_IFACE, "GetLayout") => {
            let (parent, depth) = (args.i32().unwrap_or(0), args.i32().unwrap_or(-1));
            refresh_menu();
            let (revision, nodes) = state(|state| (state.revision, state.nodes.clone()));
            Reply::With(Box::new(move |out| {
                out.u32(revision);
                write_layout(out, &nodes, parent, depth);
            }))
        }
        (_, MENU_IFACE, "GetGroupProperties") => {
            let ids = args.i32_array();
            let nodes = state(|state| state.nodes.clone());
            Reply::With(Box::new(move |out| {
                out.container(TYPE_ARRAY, Some(c"(ia{sv})"), |array| {
                    for (id, node) in nodes.iter().enumerate() {
                        if ids.is_empty() || ids.contains(&(id as i32)) {
                            array.container(TYPE_STRUCT, None, |entry| {
                                entry.i32(id as i32);
                                entry.props(&node.props);
                            });
                        }
                    }
                });
            }))
        }
        (_, MENU_IFACE, "GetProperty") => {
            let (id, name) = (args.i32().unwrap_or(-1), args.str().unwrap_or_default());
            let value = state(|state| {
                state
                    .nodes
                    .get(id as usize)
                    .and_then(|node| node.props.iter().find(|(prop, _)| *prop == name).cloned())
            });
            match value {
                Some((_, value)) => Reply::With(Box::new(move |out| out.value(&value))),
                None => Reply::Error("org.freedesktop.DBus.Error.InvalidArgs"),
            }
        }
        (_, MENU_IFACE, "Event") => {
            let (id, event) = (args.i32().unwrap_or(-1), args.str().unwrap_or_default());
            if event == "clicked" {
                activate(id);
            }
            Reply::Empty
        }
        (_, MENU_IFACE, "EventGroup") => Reply::With(Box::new(|out| {
            out.container(TYPE_ARRAY, Some(c"i"), |_| {});
        })),
        (_, MENU_IFACE, "AboutToShow") => {
            let changed = refresh_menu();
            Reply::With(Box::new(move |out| out.bool(changed)))
        }
        (_, MENU_IFACE, "AboutToShowGroup") => {
            let changed = refresh_menu();
            Reply::With(Box::new(move |out| {
                out.container(TYPE_ARRAY, Some(c"i"), |ids| {
                    if changed {
                        ids.i32(0);
                    }
                });
                out.container(TYPE_ARRAY, Some(c"i"), |_| {});
            }))
        }
        _ if path == ITEM_PATH.to_str().unwrap() || path == MENU_PATH.to_str().unwrap() => {
            Reply::Error("org.freedesktop.DBus.Error.UnknownMethod")
        }
        _ => Reply::Ignore,
    }
}

fn activate(id: i32) {
    let action = state(|state| state.nodes.get(id as usize).and_then(|node| node.action));
    if let Some(action) = action {
        if with(|tray| tray.chosen(action)).flatten() == Some(Action::Open) {
            toggle_popover(None);
        } else if with(|tray| tray.activate(action)) == Some(true) {
            state(|state| state.quit = true);
        }
    }
    refresh_menu();
}

fn toggle_popover(anchor: Option<(i32, i32)>) {
    state(|state| {
        let appearance = state.appearance;
        let Some(x11) = state.popover.as_mut() else { return };
        if x11.is_open() {
            x11.close();
            return;
        }
        let now = Instant::now();
        let popover = with(|tray| {
            let devices = tray.devices();
            X11::new_popover(tray, devices, now)
        });
        if let Some(popover) = popover {
            x11.open(anchor, appearance, popover);
        }
    });
}

fn appearance(color_scheme: Option<u32>) -> Appearance {
    if color_scheme == Some(PREFER_LIGHT) {
        Appearance::Light
    } else {
        Appearance::Dark
    }
}

fn pump_popover(now: Instant) {
    let quit = state(|state| {
        let Some(x11) = state.popover.as_mut() else {
            return false;
        };
        let quit = with(|tray| {
            let quit = x11.pump(tray, now);
            x11.refresh(tray, now);
            quit
        })
        .unwrap_or(false);
        if let Err(err) = x11.draw(now) {
            eprintln!("vesper: popover: {err}");
            x11.close();
        }
        quit
    });
    if quit {
        state(|state| state.quit = true);
    }
}

fn dispatch_timeout(now: Instant) -> Duration {
    state(|state| state.popover.as_ref().and_then(|x11| x11.frame(now)))
        .unwrap_or(super::TICK)
        .min(super::TICK)
}

unsafe extern "C" fn on_message(conn: Conn, message: Msg, _: *mut c_void) -> c_int {
    let api = api();
    let kind = unsafe { (api.get_type)(message) };
    let (iface, member) = unsafe { (text((api.get_interface)(message)), text((api.get_member)(message))) };
    if kind == MESSAGE_SIGNAL && member == "NameOwnerChanged" {
        register(conn);
        return NOT_YET_HANDLED;
    }
    if kind == MESSAGE_SIGNAL && member == "SettingChanged" {
        let mut args = Reader::new(message);
        let (namespace, key) = (args.str(), args.str());
        if namespace.as_deref() == Some(APPEARANCE) && key.as_deref() == Some(COLOR_SCHEME) {
            let scheme = args.u32_in_variant();
            state(|state| state.appearance = appearance(scheme));
            set_ink(conn, panel_ink(scheme));
        }
        return NOT_YET_HANDLED;
    }
    if kind != MESSAGE_METHOD_CALL {
        return NOT_YET_HANDLED;
    }
    let path = unsafe { text((api.get_path)(message)) };
    let mut args = Reader::new(message);
    let reply = match handle(&path, &iface, &member, &mut args) {
        Reply::Ignore => return NOT_YET_HANDLED,
        Reply::Error(name) => {
            let name = cstring(name);
            unsafe { (api.new_error)(message, name.as_ptr(), std::ptr::null()) }
        }
        Reply::Empty => unsafe { (api.new_method_return)(message) },
        Reply::With(body) => {
            let reply = unsafe { (api.new_method_return)(message) };
            let mut iter = Iter::new();
            unsafe { (api.iter_init_append)(reply, &mut iter) };
            body(&Writer(&mut iter));
            reply
        }
    };
    send(conn, reply);
    HANDLED
}

fn register(conn: Conn) {
    let service = state(|state| state.service.clone());
    let message = unsafe {
        (api().new_method_call)(
            WATCHER.as_ptr(),
            c"/StatusNotifierWatcher".as_ptr(),
            WATCHER.as_ptr(),
            c"RegisterStatusNotifierItem".as_ptr(),
        )
    };
    let mut iter = Iter::new();
    unsafe { (api().iter_init_append)(message, &mut iter) };
    Writer(&mut iter).str(service.to_str().unwrap());
    send(conn, message);
}

fn desktop_has_dark_panel() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP")
        .is_ok_and(|desktop| desktop.split(':').any(|name| name.eq_ignore_ascii_case("GNOME")))
}

fn panel_ink(color_scheme: Option<u32>) -> Ink {
    if color_scheme == Some(PREFER_LIGHT) && !desktop_has_dark_panel() {
        Ink::OnLight
    } else {
        Ink::OnDark
    }
}

fn read_color_scheme(conn: Conn) -> Option<u32> {
    ["ReadOne", "Read"].into_iter().find_map(|method| {
        let method = cstring(method);
        let call = unsafe {
            (api().new_method_call)(
                PORTAL.as_ptr(),
                PORTAL_PATH.as_ptr(),
                SETTINGS_IFACE.as_ptr(),
                method.as_ptr(),
            )
        };
        let mut iter = Iter::new();
        unsafe { (api().iter_init_append)(call, &mut iter) };
        let args = Writer(&mut iter);
        args.str(APPEARANCE);
        args.str(COLOR_SCHEME);
        let mut error = Error([0; 64]);
        unsafe { (api().error_init)(&mut error) };
        let reply = unsafe { (api().send_with_reply_and_block)(conn, call, PORTAL_TIMEOUT_MS, &mut error) };
        unsafe {
            (api().message_unref)(call);
            (api().error_free)(&mut error);
        }
        if reply.is_null() {
            return None;
        }
        let scheme = Reader::new(reply).u32_in_variant();
        unsafe { (api().message_unref)(reply) };
        scheme
    })
}

fn set_ink(conn: Conn, ink: Ink) {
    let changed = state(|state| std::mem::replace(&mut state.ink, ink) != ink);
    if changed {
        signal(conn, ITEM_PATH, ITEM_IFACE, "NewIcon", |_| {});
    }
}

fn has_watcher(conn: Conn) -> bool {
    let mut error = Error([0; 64]);
    unsafe {
        (api().error_init)(&mut error);
        let found = (api().bus_name_has_owner)(conn, WATCHER.as_ptr(), &mut error) != 0;
        (api().error_free)(&mut error);
        found
    }
}

fn update_status() {
    let Some((online, tooltip)) = with(|tray| (tray.online(), tray.tooltip())) else {
        return;
    };
    state(|state| {
        let conn = state.conn;
        if state.online != online {
            state.online = online;
            signal(conn, ITEM_PATH, ITEM_IFACE, "NewIcon", |_| {});
        }
        if state.tooltip != tooltip {
            state.tooltip = tooltip;
            signal(conn, ITEM_PATH, ITEM_IFACE, "NewToolTip", |_| {});
        }
    });
}

pub fn run() -> io::Result<()> {
    let api = load()?;
    let mut error = Error([0; 64]);
    unsafe { (api.error_init)(&mut error) };
    let conn = unsafe { (api.bus_get)(0, &mut error) };
    if unsafe { (api.error_is_set)(&error) } != 0 || conn.is_null() {
        unsafe { (api.error_free)(&mut error) };
        return Err(io::Error::other("cannot connect to the D-Bus session bus"));
    }
    let service = cstring(&format!("org.kde.StatusNotifierItem-{}-1", std::process::id()));
    unsafe {
        (api.bus_request_name)(conn, service.as_ptr(), 0, &mut error);
        (api.error_free)(&mut error);
        (api.error_init)(&mut error);
        (api.bus_add_match)(conn, WATCHER_MATCH.as_ptr(), &mut error);
        (api.error_free)(&mut error);
        (api.error_init)(&mut error);
        (api.bus_add_match)(conn, COLOR_SCHEME_MATCH.as_ptr(), &mut error);
        (api.error_free)(&mut error);
        (api.add_filter)(conn, on_message, std::ptr::null_mut(), std::ptr::null_mut());
    }
    let scheme = read_color_scheme(conn);
    let popover = match X11::connect() {
        Ok(x11) => Some(x11),
        Err(err) => {
            eprintln!("vesper: using the plain tray menu ({err})");
            None
        }
    };
    STATE.with(|cell| {
        *cell.borrow_mut() = Some(State {
            conn,
            service,
            nodes: Vec::new(),
            revision: 0,
            online: false,
            ink: panel_ink(scheme),
            appearance: appearance(scheme),
            tooltip: String::new(),
            quit: false,
            popover,
        })
    });
    update_status();
    refresh_menu();
    register(conn);
    if !has_watcher(conn) {
        eprintln!(
            "vesper: no system tray host found (on GNOME, install the AppIndicator extension); running without an icon"
        );
    }
    crate::signal::install();
    let mut last_refresh = Instant::now();
    let mut last_tick = Instant::now();
    while !state(|state| state.quit) && !crate::signal::interrupted() {
        let timeout = dispatch_timeout(Instant::now());
        unsafe {
            (api.read_write_dispatch)(conn, timeout.as_millis().max(1) as c_int);
            (api.flush)(conn);
        }
        pump_popover(Instant::now());
        if last_tick.elapsed() < super::TICK {
            continue;
        }
        last_tick = Instant::now();
        with(|tray| tray.tick());
        update_status();
        if last_refresh.elapsed() >= MENU_REFRESH {
            last_refresh = Instant::now();
            refresh_menu();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flattens_menu_into_numbered_nodes() {
        let items = vec![
            Item::Label("status_line".into()),
            Item::Submenu {
                label: "Peer".into(),
                items: vec![Item::Action {
                    label: "studio".into(),
                    checked: Some(true),
                    id: 1,
                }],
            },
            Item::Separator,
            Item::Action {
                label: "Quit".into(),
                checked: None,
                id: 2,
            },
        ];
        let nodes = flatten(&items);
        assert_eq!(nodes.len(), 6);
        assert_eq!(nodes[0].children, [1, 2, 4, 5]);
        assert_eq!(nodes[2].children, [3]);
        assert_eq!(nodes[3].action, Some(1));
        assert!(nodes[3].props.contains(&("toggle-state", Value::I32(1))));
        assert_eq!(nodes[5].action, Some(2));
        assert!(!nodes[5].props.iter().any(|(name, _)| *name == "toggle-type"));
        assert!(nodes[1].props.contains(&("label", Value::Str("status__line".into()))));
    }
}
