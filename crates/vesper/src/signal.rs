use std::sync::atomic::{AtomicBool, Ordering};

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

pub fn interrupted() -> bool {
    INTERRUPTED.load(Ordering::Relaxed)
}

#[cfg(unix)]
pub fn install() {
    use std::ffi::c_int;
    const SIGINT: c_int = 2;
    const SIGTERM: c_int = 15;
    unsafe extern "C" {
        fn signal(signum: c_int, handler: extern "C" fn(c_int)) -> usize;
        fn _exit(status: c_int) -> !;
    }
    extern "C" fn on_signal(_: c_int) {
        if INTERRUPTED.swap(true, Ordering::Relaxed) {
            unsafe { _exit(130) };
        }
    }
    unsafe {
        signal(SIGINT, on_signal);
        signal(SIGTERM, on_signal);
    }
}

#[cfg(windows)]
pub fn install() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetConsoleCtrlHandler(handler: Option<unsafe extern "system" fn(u32) -> i32>, add: i32) -> i32;
        fn ExitProcess(code: u32) -> !;
    }
    unsafe extern "system" fn on_control(_: u32) -> i32 {
        if INTERRUPTED.swap(true, Ordering::Relaxed) {
            unsafe { ExitProcess(130) };
        }
        1
    }
    unsafe { SetConsoleCtrlHandler(Some(on_control), 1) };
}
