mod ble;
#[cfg(not(target_os = "android"))]
mod desktop_extras;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();

    #[cfg(target_os = "android")]
    let builder = builder.plugin(tauri_plugin_blec::init());

    #[cfg(not(target_os = "android"))]
    let builder = builder.plugin(tauri_plugin_global_shortcut::Builder::new().build());

    builder
        .setup(|app| {
            ble::setup_controller(app.handle());

            #[cfg(not(target_os = "android"))]
            {
                if let Err(err) = desktop_extras::setup_tray(app.handle()) {
                    eprintln!("Warning: failed to initialize system tray: {err}");
                }
                desktop_extras::setup_shortcuts(app.handle());
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ble::scan_devices,
            ble::connect_device,
            ble::auto_connect,
            ble::disconnect_device,
            ble::send_command,
            ble::send_raw_hex,
            ble::get_status,
            ble::get_diagnostic_log,
            ble::clear_diagnostic_log,
            ble::request_ble_permissions,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Logi Z407 Control");
}
