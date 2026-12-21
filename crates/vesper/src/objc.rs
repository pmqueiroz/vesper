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
