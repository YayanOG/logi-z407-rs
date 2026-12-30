use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use z407_core::Z407Command;

use crate::ble::Z407Controller;

fn spawn_command(app: &AppHandle, cmd: Z407Command) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let ctrl = handle.state::<Z407Controller>();
        let _ = ctrl.send_command(cmd).await;
    });
}

fn toggle_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                let ctrl = handle.state::<Z407Controller>();
                ctrl.release_if_auto_enabled("Released BLE slot (minimized to tray)")
                    .await;
            });
        } else {
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let toggle = MenuItem::with_id(app, "toggle", "Show / Hide Window", true, None::<&str>)?;
    let release_slot = MenuItem::with_id(app, "release_slot", "Release BLE Slot", true, None::<&str>)?;
    let vol_up = MenuItem::with_id(app, "vol_up", "Volume +", true, None::<&str>)?;
    let vol_down = MenuItem::with_id(app, "vol_down", "Volume -", true, None::<&str>)?;
    let bass_up = MenuItem::with_id(app, "bass_up", "Bass +", true, None::<&str>)?;
    let bass_down = MenuItem::with_id(app, "bass_down", "Bass -", true, None::<&str>)?;
    let in_bt = MenuItem::with_id(app, "in_bt", "Input: Bluetooth", true, None::<&str>)?;
    let in_aux = MenuItem::with_id(app, "in_aux", "Input: AUX", true, None::<&str>)?;
    let in_usb = MenuItem::with_id(app, "in_usb", "Input: USB", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;

    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let sep3 = PredefinedMenuItem::separator(app)?;

    let menu = Menu::with_items(
        app,
        &[
            &toggle,
            &release_slot,
            &sep1,
            &vol_up,
            &vol_down,
            &bass_up,
            &bass_down,
            &sep2,
            &in_bt,
            &in_aux,
            &in_usb,
            &sep3,
            &quit,
        ],
    )?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("Logi Z407 Control")
        .on_menu_event(|app, event| match event.id().as_ref() {
            "toggle" => toggle_main_window(app),
            "release_slot" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let ctrl = handle.state::<Z407Controller>();
                    let _ = ctrl.release_slot("Released BLE slot (tray menu)").await;
                });
            }
            "vol_up" => spawn_command(app, Z407Command::VolumeUp),
            "vol_down" => spawn_command(app, Z407Command::VolumeDown),
            "bass_up" => spawn_command(app, Z407Command::BassUp),
            "bass_down" => spawn_command(app, Z407Command::BassDown),
            "in_bt" => spawn_command(app, Z407Command::InputBluetooth),
            "in_aux" => spawn_command(app, Z407Command::InputAux),
            "in_usb" => spawn_command(app, Z407Command::InputUsb),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    let _ = builder.build(app)?;
    Ok(())
}

pub fn setup_shortcuts(app: &AppHandle) {
    let bindings = [
        ("Ctrl+Alt+Up", Z407Command::VolumeUp),
        ("Ctrl+Alt+Down", Z407Command::VolumeDown),
        ("Ctrl+Alt+Right", Z407Command::BassUp),
        ("Ctrl+Alt+Left", Z407Command::BassDown),
    ];

    for (accel, cmd) in bindings {
        let cmd_clone = cmd.clone();
        let res = app
            .global_shortcut()
            .on_shortcut(accel, move |app_handle, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    spawn_command(app_handle, cmd_clone.clone());
                }
            });
        if let Err(err) = res {
            eprintln!("Warning: could not register global shortcut {accel}: {err}");
        }
    }
}
