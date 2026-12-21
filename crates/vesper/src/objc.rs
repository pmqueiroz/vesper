use std::ffi::{CStr, c_char, c_void};

pub type Id = *mut c_void;
pub type Sel = *mut c_void;
pub type Class = *mut c_void;

const UTF8: usize = 4;

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Class;
    fn sel_registerName(name: *const c_char) -> Sel;
    pub fn objc_msgSend();
    fn objc_allocateClassPair(superclass: Class, name: *const c_char, extra: usize) -> Class;
    fn objc_registerClassPair(class: Class);
    fn class_addMethod(class: Class, sel: Sel, imp: *const c_void, types: *const c_char) -> bool;
    pub fn objc_autoreleasePoolPush() -> *mut c_void;
    pub fn objc_autoreleasePoolPop(pool: *mut c_void);
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

#[link(name = "Foundation", kind = "framework")]
unsafe extern "C" {
    pub static NSRunLoopCommonModes: Id;
}

pub fn class(name: &CStr) -> Class {
    unsafe { objc_getClass(name.as_ptr()) }
}

pub fn sel(name: &CStr) -> Sel {
    unsafe { sel_registerName(name.as_ptr()) }
}

macro_rules! msg {
    ($ret:ty; $obj:expr, $sel:expr $(, $arg:expr => $ty:ty)*) => {{
        let send: unsafe extern "C" fn($crate::objc::Id, $crate::objc::Sel $(, $ty)*) -> $ret =
            unsafe { std::mem::transmute($crate::objc::objc_msgSend as unsafe extern "C" fn()) };
        unsafe { send($obj, $crate::objc::sel($sel) $(, $arg)*) }
    }};
}

pub(crate) use msg;

pub fn ns_string(text: &str) -> Id {
    let alloc = msg!(Id; class(c"NSString"), c"alloc");
    let string = msg!(Id; alloc, c"initWithBytes:length:encoding:",
        text.as_ptr() => *const u8, text.len() => usize, UTF8 => usize);
    msg!(Id; string, c"autorelease")
}

pub fn subclass(name: &CStr, superclass: &CStr, methods: &[(&CStr, *const c_void, &CStr)]) -> Class {
    let existing = class(name);
    if !existing.is_null() {
        return existing;
    }
    let created = unsafe { objc_allocateClassPair(class(superclass), name.as_ptr(), 0) };
    for (selector, imp, types) in methods {
        unsafe { class_addMethod(created, sel(selector), *imp, types.as_ptr()) };
    }
    unsafe { objc_registerClassPair(created) };
    created
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct NsRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct NsPoint {
    pub x: f64,
    pub y: f64,
}

#[cfg(target_arch = "x86_64")]
#[link(name = "objc")]
unsafe extern "C" {
    fn objc_msgSend_stret();
}

#[cfg(target_arch = "x86_64")]
pub fn rect(object: Id, selector: &CStr) -> NsRect {
    let send: unsafe extern "C" fn(*mut NsRect, Id, Sel) =
        unsafe { std::mem::transmute(objc_msgSend_stret as unsafe extern "C" fn()) };
    let mut out = NsRect::default();
    unsafe { send(&mut out, object, sel(selector)) };
    out
}

#[cfg(not(target_arch = "x86_64"))]
pub fn rect(object: Id, selector: &CStr) -> NsRect {
    msg!(NsRect; object, selector)
}

pub fn string_of(object: Id) -> String {
    if object.is_null() {
        return String::new();
    }
    let bytes = msg!(*const std::ffi::c_char; object, c"UTF8String");
    if bytes.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(bytes) }.to_string_lossy().into_owned()
}
