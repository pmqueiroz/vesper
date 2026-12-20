use std::io;
use std::path::PathBuf;

pub const LABEL: &str = "dev.vesper";

fn launcher() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let tray = exe.with_file_name(format!("vesper-tray{}", std::env::consts::EXE_SUFFIX));
    Ok(if tray.exists() { tray } else { exe })
}

fn mode(headless: bool) -> &'static str {
    if headless { "run" } else { "tray" }
}

pub fn set(enable: bool, headless: bool) -> io::Result<()> {
    if enable {
        let exe = launcher()?;
        platform::enable(&exe, mode(headless))?;
        println!("vesper starts at login: {} {}", exe.display(), mode(headless));
    } else {
        platform::disable()?;
        println!("vesper no longer starts at login");
    }
    Ok(())
}

pub fn is_enabled() -> bool {
    platform::is_enabled()
}

#[cfg(windows)]
mod platform {
    use std::io;
    use std::path::Path;

    const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
    const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const VALUE: &str = "Vesper";
    const REG_SZ: u32 = 1;
    const RRF_RT_REG_SZ: u32 = 2;
    const ERROR_FILE_NOT_FOUND: i32 = 2;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegSetKeyValueW(key: isize, sub: *const u16, name: *const u16, kind: u32, data: *const u8, len: u32) -> i32;
        fn RegDeleteKeyValueW(key: isize, sub: *const u16, name: *const u16) -> i32;
        fn RegGetValueW(
            key: isize,
            sub: *const u16,
            name: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut u8,
            len: *mut u32,
        ) -> i32;
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    fn check(status: i32) -> io::Result<()> {
        if status == 0 {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(status))
        }
    }

    pub fn enable(exe: &Path, mode: &str) -> io::Result<()> {
        let command = wide(&format!("\"{}\" {mode}", exe.display()));
        check(unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                wide(RUN_KEY).as_ptr(),
                wide(VALUE).as_ptr(),
                REG_SZ,
                command.as_ptr().cast(),
                (command.len() * 2) as u32,
            )
        })
    }

    pub fn disable() -> io::Result<()> {
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(VALUE).as_ptr()) } {
            0 | ERROR_FILE_NOT_FOUND => Ok(()),
            status => check(status),
        }
    }

    pub fn is_enabled() -> bool {
        let mut len = 0u32;
        unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                wide(RUN_KEY).as_ptr(),
                wide(VALUE).as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut len,
            ) == 0
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::LABEL;
    use std::io;
    use std::path::{Path, PathBuf};

    fn agent() -> io::Result<PathBuf> {
        let home = std::env::var_os("HOME").ok_or_else(|| io::Error::other("HOME is not set"))?;
        Ok(PathBuf::from(home).join(format!("Library/LaunchAgents/{LABEL}.plist")))
    }

    fn escape(text: &str) -> String {
        text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
    }

    pub fn enable(exe: &Path, mode: &str) -> io::Result<()> {
        let path = agent()?;
        std::fs::create_dir_all(path.parent().unwrap())?;
        let keep_alive = if mode == "run" {
            "<key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>"
        } else {
            ""
        };
        std::fs::write(
            path,
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                 <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
                 <plist version=\"1.0\"><dict>\
                 <key>Label</key><string>{LABEL}</string>\
                 <key>ProgramArguments</key><array><string>{}</string><string>{mode}</string></array>\
                 <key>RunAtLoad</key><true/>{keep_alive}\
                 <key>ProcessType</key><string>Interactive</string>\
                 </dict></plist>\n",
                escape(&exe.display().to_string())
            ),
        )
    }

    pub fn disable() -> io::Result<()> {
        match std::fs::remove_file(agent()?) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        }
    }

    pub fn is_enabled() -> bool {
        agent().is_ok_and(|path| path.exists())
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    use std::io;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    const UNIT: &str = "vesper.service";

    fn config_home() -> io::Result<PathBuf> {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
            .ok_or_else(|| io::Error::other("HOME is not set"))
    }

    fn desktop_entry() -> io::Result<PathBuf> {
        Ok(config_home()?.join("autostart/vesper.desktop"))
    }

    fn unit() -> io::Result<PathBuf> {
        Ok(config_home()?.join("systemd/user").join(UNIT))
    }

    fn quote(path: &Path) -> String {
        format!(
            "\"{}\"",
            path.display().to_string().replace('\\', "\\\\").replace('"', "\\\"")
        )
    }

    fn write(path: &Path, text: String) -> io::Result<()> {
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, text)
    }

    fn systemctl(args: &[&str]) -> io::Result<()> {
        let status = Command::new("systemctl").arg("--user").args(args).status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!("systemctl --user {} failed", args.join(" "))))
        }
    }

    fn remove(path: io::Result<PathBuf>) -> io::Result<bool> {
        match std::fs::remove_file(path?) {
            Ok(()) => Ok(true),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(err) => Err(err),
        }
    }

    pub fn enable(exe: &Path, mode: &str) -> io::Result<()> {
        disable()?;
        if mode == "tray" {
            return write(
                &desktop_entry()?,
                format!(
                    "[Desktop Entry]\nType=Application\nName=Vesper\nComment=LAN audio bridge\nExec={} tray\nX-GNOME-Autostart-enabled=true\n",
                    quote(exe)
                ),
            );
        }
        write(
            &unit()?,
            format!(
                "[Unit]\nDescription=Vesper LAN audio bridge\nAfter=pipewire-pulse.service pulseaudio.service\n\n\
                 [Service]\nExecStart={} run\nRestart=on-failure\nRestartSec=3\n\n\
                 [Install]\nWantedBy=default.target\n",
                quote(exe)
            ),
        )?;
        systemctl(&["daemon-reload"])?;
        systemctl(&["enable", "--now", UNIT])
    }

    pub fn disable() -> io::Result<()> {
        remove(desktop_entry())?;
        if unit()?.exists() {
            let _ = systemctl(&["disable", "--now", UNIT]);
            remove(unit())?;
            let _ = systemctl(&["daemon-reload"]);
        }
        Ok(())
    }

    pub fn is_enabled() -> bool {
        desktop_entry().is_ok_and(|path| path.exists()) || unit().is_ok_and(|path| path.exists())
    }
}
