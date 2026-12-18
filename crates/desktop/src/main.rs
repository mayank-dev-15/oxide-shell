#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod startmenu;
#[cfg(windows)]
mod taskbar;
#[cfg(windows)]
mod ui;

fn main() {
    #[cfg(windows)]
    {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if args.iter().any(|a| a == "--register-shell") {
            register_shell(true);
            return;
        }
        if args.iter().any(|a| a == "--unregister-shell") {
            register_shell(false);
            return;
        }
        desktop::run();
    }
    #[cfg(not(windows))]
    {
        eprintln!("oxide-shell is a Windows application");
        std::process::exit(1);
    }
}

/// Point the Winlogon `Shell` value at this executable, or restore explorer.
#[cfg(windows)]
fn register_shell(register: bool) {
    use shellcore::wide::wide;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

    let target = if register {
        std::env::current_exe()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "oxide-shell.exe".to_string())
    } else {
        "explorer.exe".to_string()
    };

    let subkey = wide("Software\\Microsoft\\Windows NT\\CurrentVersion\\Winlogon");
    let value = wide("Shell");
    let data = wide(&target);

    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        let rc = RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_SET_VALUE, &mut hkey);
        if rc != 0 {
            let msg = format!("Cannot open the Winlogon registry key (error {}).", rc);
            MessageBoxW(
                std::ptr::null_mut(),
                wide(&msg).as_ptr(),
                wide("Oxide Shell").as_ptr(),
                MB_OK | MB_ICONERROR,
            );
            return;
        }
        let bytes = std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2);
        let rc = RegSetValueExW(hkey, value.as_ptr(), 0, REG_SZ, bytes.as_ptr(), bytes.len() as u32);
        RegCloseKey(hkey);
        if rc != 0 {
            let msg = format!("Cannot write the Shell value (error {}).", rc);
            MessageBoxW(
                std::ptr::null_mut(),
                wide(&msg).as_ptr(),
                wide("Oxide Shell").as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}
