mod ble;
#[cfg(not(target_os = "android"))]
mod desktop_extras;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();

    #[cfg(target_os = "android")]
    let builder = builder.plugin(tauri_plugin_blec::init());

    #[cfg(not(target_os = "android"))]
    let builder = builder
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .on_window_event(|window, event| {
            use tauri::{Manager, WindowEvent};
            let should_release = match event {
                WindowEvent::Resized(_) => window.is_minimized().unwrap_or(false),
                WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => true,
                _ => false,
            };
            if should_release {
                let handle = window.app_handle().clone();
                tauri::async_runtime::spawn(async move {
                    let ctrl = handle.state::<ble::Z407Controller>();
                    ctrl.release_if_auto_enabled("Released BLE slot (window minimized)")
                        .await;
                });
            }
        });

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
            ble::set_auto_release,
            ble::release_slot_now,
            ble::notify_background,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Logi Z407 Control");
}
