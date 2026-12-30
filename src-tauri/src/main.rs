#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
mod webview2_check {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;
    use std::process::Command;
    use std::ptr;

    type Hkey = *mut core::ffi::c_void;
    type Hwnd = *mut core::ffi::c_void;
    type Hresult = i32;
    type Lstatus = i32;

    const HKEY_CURRENT_USER: Hkey = -2_147_483_647i32 as isize as Hkey;
    const HKEY_LOCAL_MACHINE: Hkey = -2_147_483_646i32 as isize as Hkey;
    const KEY_READ: u32 = 0x0002_0019;
    const ERROR_SUCCESS: Lstatus = 0;
    const REG_SZ: u32 = 1;
    const REG_EXPAND_SZ: u32 = 2;

    const MB_YESNO: u32 = 0x0000_0004;
    const MB_OK: u32 = 0x0000_0000;
    const MB_ICONINFORMATION: u32 = 0x0000_0040;
    const MB_ICONERROR: u32 = 0x0000_0010;
    const IDYES: i32 = 6;
    const S_OK: Hresult = 0;

    const WEBVIEW2_BOOTSTRAPPER_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            hkey: Hkey,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut Hkey,
        ) -> Lstatus;

        fn RegQueryValueExW(
            hkey: Hkey,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> Lstatus;

        fn RegCloseKey(hkey: Hkey) -> Lstatus;
    }

    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(
            hwnd: Hwnd,
            lp_text: *const u16,
            lp_caption: *const u16,
            u_type: u32,
        ) -> i32;
    }

    #[link(name = "urlmon")]
    extern "system" {
        fn URLDownloadToFileW(
            p_caller: *mut core::ffi::c_void,
            sz_url: *const u16,
            sz_file_name: *const u16,
            dw_reserved: u32,
            lpfn_cb: *mut core::ffi::c_void,
        ) -> Hresult;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn read_registry_pv(root: Hkey, subkey: &str) -> Option<String> {
        let subkey_w = to_wide(subkey);
        let value_w = to_wide("pv");
        let mut hkey: Hkey = ptr::null_mut();

        let status = unsafe { RegOpenKeyExW(root, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) };
        if status != ERROR_SUCCESS || hkey.is_null() {
            return None;
        }

        let mut value_type: u32 = 0;
        let mut byte_len: u32 = 0;
        let size_status = unsafe {
            RegQueryValueExW(
                hkey,
                value_w.as_ptr(),
                ptr::null_mut(),
                &mut value_type,
                ptr::null_mut(),
                &mut byte_len,
            )
        };

        if size_status != ERROR_SUCCESS
            || byte_len == 0
            || (value_type != REG_SZ && value_type != REG_EXPAND_SZ)
        {
            unsafe { RegCloseKey(hkey) };
            return None;
        }

        let mut buf = vec![0u8; byte_len as usize];
        let read_status = unsafe {
            RegQueryValueExW(
                hkey,
                value_w.as_ptr(),
                ptr::null_mut(),
                &mut value_type,
                buf.as_mut_ptr(),
                &mut byte_len,
            )
        };
        unsafe { RegCloseKey(hkey) };

        if read_status != ERROR_SUCCESS || byte_len == 0 {
            return None;
        }

        let wide: Vec<u16> = buf[..byte_len as usize]
            .chunks_exact(2)
            .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
            .take_while(|&c| c != 0)
            .collect();

        let pv = String::from_utf16_lossy(&wide).trim().to_string();
        if pv.is_empty() || pv == "0.0.0.0" {
            None
        } else {
            Some(pv)
        }
    }

    fn is_webview2_installed() -> bool {
        const REGISTRY_LOCATIONS: &[(Hkey, &str)] = &[
            (
                HKEY_LOCAL_MACHINE,
                r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
            ),
            (
                HKEY_CURRENT_USER,
                r"Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
            ),
            (
                HKEY_LOCAL_MACHINE,
                r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
            ),
        ];

        REGISTRY_LOCATIONS
            .iter()
            .any(|(root, subkey)| read_registry_pv(*root, subkey).is_some())
    }

    fn show_message(title: &str, body: &str, flags: u32) -> i32 {
        let title_w = to_wide(title);
        let body_w = to_wide(body);
        unsafe { MessageBoxW(ptr::null_mut(), body_w.as_ptr(), title_w.as_ptr(), flags) }
    }

    fn download_bootstrapper(dest: &PathBuf) -> Result<(), String> {
        let url_w = to_wide(WEBVIEW2_BOOTSTRAPPER_URL);
        let dest_str = dest.to_string_lossy();
        let dest_w = to_wide(&dest_str);

        let hr = unsafe {
            URLDownloadToFileW(
                ptr::null_mut(),
                url_w.as_ptr(),
                dest_w.as_ptr(),
                0,
                ptr::null_mut(),
            )
        };

        if hr != S_OK {
            return Err(format!("URLDownloadToFileW failed with HRESULT 0x{hr:08X}"));
        }

        let meta = std::fs::metadata(dest)
            .map_err(|e| format!("Downloaded bootstrapper missing: {e}"))?;
        if meta.len() == 0 {
            return Err("Downloaded bootstrapper is empty".to_string());
        }

        Ok(())
    }

    pub fn ensure_webview2_runtime() {
        if is_webview2_installed() {
            return;
        }

        let answer = show_message(
            "Z407 Remote - WebView2 Runtime Required",
            "Microsoft Edge WebView2 Runtime is required to run Z407 Remote, but it was not found on this PC.\n\nWould you like to download and install the official Microsoft Edge WebView2 Runtime now?",
            MB_YESNO | MB_ICONINFORMATION,
        );

        if answer != IDYES {
            std::process::exit(0);
        }

        let installer_path = std::env::temp_dir().join("MicrosoftEdgeWebview2Setup.exe");
        let _ = std::fs::remove_file(&installer_path);

        if let Err(err) = download_bootstrapper(&installer_path) {
            show_message(
                "Z407 Remote - Download Failed",
                &format!(
                    "Could not download the Microsoft Edge WebView2 Runtime installer.\n\nDetails: {err}\n\nPlease install WebView2 manually from:\nhttps://developer.microsoft.com/microsoft-edge/webview2/"
                ),
                MB_OK | MB_ICONERROR,
            );
            std::process::exit(1);
        }

        let status = Command::new(&installer_path).status();
        let _ = std::fs::remove_file(&installer_path);

        match status {
            Ok(exit_status) if exit_status.success() && is_webview2_installed() => {}
            Ok(_) if is_webview2_installed() => {}
            Ok(exit_status) => {
                show_message(
                    "Z407 Remote - Installation Incomplete",
                    &format!(
                        "Microsoft Edge WebView2 Runtime installation did not complete (exit code: {:?}).\n\nPlease install WebView2 manually from:\nhttps://developer.microsoft.com/microsoft-edge/webview2/",
                        exit_status.code()
                    ),
                    MB_OK | MB_ICONERROR,
                );
                std::process::exit(1);
            }
            Err(err) => {
                show_message(
                    "Z407 Remote - Launch Installer Failed",
                    &format!(
                        "Failed to run the Microsoft Edge WebView2 Runtime installer.\n\nDetails: {err}\n\nPlease install WebView2 manually from:\nhttps://developer.microsoft.com/microsoft-edge/webview2/"
                    ),
                    MB_OK | MB_ICONERROR,
                );
                std::process::exit(1);
            }
        }
    }
}

fn main() {
    #[cfg(target_os = "windows")]
    webview2_check::ensure_webview2_runtime();

    logi_z407_lib::run()
}
