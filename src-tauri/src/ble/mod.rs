use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex;
use z407_core::{
    parse_hex, ConnectionState, DiagnosticFrame, DiagnosticLog, Z407Command, Z407Response,
};

#[cfg(target_os = "android")]
mod android;
#[cfg(not(target_os = "android"))]
mod desktop;

pub const EVENT_STATE: &str = "z407://state";
pub const EVENT_FRAME: &str = "z407://frame";
pub const EVENT_DEVICES: &str = "z407://devices";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BleDeviceInfo {
    pub id: String,
    pub name: String,
    pub rssi: Option<i16>,
    pub is_z407: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusSnapshot {
    pub state: ConnectionState,
    pub connected_device: Option<BleDeviceInfo>,
    pub active_mode: String,
    pub last_input: Option<String>,
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub(crate) fn matches_z407(name: Option<&str>, has_service: bool, has_mfg_01da: bool) -> bool {
    if has_service || has_mfg_01da {
        return true;
    }
    if let Some(n) = name {
        let lower = n.to_ascii_lowercase();
        return lower.contains("z407") || lower.contains("logi");
    }
    false
}

pub(crate) fn display_name(name: Option<&str>, is_z407: bool) -> String {
    if let Some(n) = name.filter(|s| !s.trim().is_empty()) {
        return n.trim().to_string();
    }
    if is_z407 {
        "Logi Z407".to_string()
    } else {
        "Unknown BLE Device".to_string()
    }
}

struct SharedState {
    connection: ConnectionState,
    connected_device: Option<BleDeviceInfo>,
    active_mode: String,
    last_input: Option<String>,
    log: DiagnosticLog,
}

impl Default for SharedState {
    fn default() -> Self {
        Self {
            connection: ConnectionState::Disconnected,
            connected_device: None,
            active_mode: "volume".to_string(),
            last_input: None,
            log: DiagnosticLog::default(),
        }
    }
}

#[derive(Clone)]
pub struct Z407Controller {
    app: AppHandle,
    shared: Arc<Mutex<SharedState>>,
    #[cfg(not(target_os = "android"))]
    backend: Arc<desktop::DesktopBleBackend>,
    #[cfg(target_os = "android")]
    backend: Arc<android::AndroidBleBackend>,
}

impl Z407Controller {
    pub fn new(app: AppHandle) -> Self {
        let shared = Arc::new(Mutex::new(SharedState::default()));
        #[cfg(not(target_os = "android"))]
        let backend = Arc::new(desktop::DesktopBleBackend::new());
        #[cfg(target_os = "android")]
        let backend = Arc::new(android::AndroidBleBackend::new());

        Self {
            app,
            shared,
            backend,
        }
    }

    pub async fn set_state(&self, state: ConnectionState, device: Option<BleDeviceInfo>) {
        let (emit_state, sys_msg) = {
            let mut guard = self.shared.lock().await;
            guard.connection = state.clone();
            if let Some(d) = device {
                guard.connected_device = Some(d);
            } else if matches!(state, ConnectionState::Disconnected | ConnectionState::Error(_)) {
                guard.connected_device = None;
            }
            let msg = match &state {
                ConnectionState::Disconnected => "Disconnected".to_string(),
                ConnectionState::Scanning => "Scanning for Z407 (0xFDC2)...".to_string(),
                ConnectionState::Connecting => "Connecting GATT...".to_string(),
                ConnectionState::Subscribing => "Subscribing to notifications (CCCD)...".to_string(),
                ConnectionState::HandshakingStep1 => "Handshake step 1 (0x8405)".to_string(),
                ConnectionState::HandshakingStep2 => "Handshake step 2 (0x8400)".to_string(),
                ConnectionState::Ready => "Connected & ready".to_string(),
                ConnectionState::Error(e) => format!("Error: {e}"),
            };
            (state, msg)
        };

        let _ = self.app.emit(EVENT_STATE, emit_state);
        self.record_frame(DiagnosticFrame::system(now_ms(), sys_msg)).await;
    }

    pub async fn record_frame(&self, frame: DiagnosticFrame) {
        {
            let mut guard = self.shared.lock().await;
            guard.log.push(frame.clone());
        }
        let _ = self.app.emit(EVENT_FRAME, frame);
    }

    pub async fn record_rx(&self, bytes: &[u8]) {
        let resp = Z407Response::decode(bytes);
        self.record_frame(DiagnosticFrame::rx(now_ms(), bytes, resp.description()))
            .await;
    }

    pub async fn status(&self) -> StatusSnapshot {
        let guard = self.shared.lock().await;
        StatusSnapshot {
            state: guard.connection.clone(),
            connected_device: guard.connected_device.clone(),
            active_mode: guard.active_mode.clone(),
            last_input: guard.last_input.clone(),
        }
    }

    pub async fn diagnostic_log(&self) -> Vec<DiagnosticFrame> {
        let guard = self.shared.lock().await;
        guard.log.entries()
    }

    pub async fn clear_diagnostic_log(&self) {
        let mut guard = self.shared.lock().await;
        guard.log.clear();
    }

    pub async fn request_permissions(&self) -> Result<bool, String> {
        self.backend.request_permissions().await
    }

    pub async fn scan(&self) -> Result<Vec<BleDeviceInfo>, String> {
        self.set_state(ConnectionState::Scanning, None).await;
        let result = self.backend.scan().await;
        match result {
            Ok(devices) => {
                let _ = self.app.emit(EVENT_DEVICES, &devices);
                let is_connected = self.backend.is_connected().await;
                if !is_connected {
                    self.set_state(ConnectionState::Disconnected, None).await;
                } else {
                    self.set_state(ConnectionState::Ready, None).await;
                }
                Ok(devices)
            }
            Err(err) => {
                self.set_state(ConnectionState::Error(err.clone()), None).await;
                Err(err)
            }
        }
    }

    pub async fn connect_device(&self, device_id: String) -> Result<StatusSnapshot, String> {
        let controller = self.clone();
        let res = self.backend.connect(&device_id, controller).await;
        match res {
            Ok(info) => {
                self.set_state(ConnectionState::Ready, Some(info)).await;
                Ok(self.status().await)
            }
            Err(err) => {
                self.set_state(ConnectionState::Error(err.clone()), None).await;
                Err(err)
            }
        }
    }

    pub async fn auto_connect(&self) -> Result<StatusSnapshot, String> {
        let _ = self.request_permissions().await;
        let devices = self.scan().await?;
        let target = devices
            .into_iter()
            .find(|d| d.is_z407)
            .ok_or_else(|| "No Logitech Z407 (0xFDC2) found nearby. Check that it is powered on.".to_string())?;
        self.connect_device(target.id).await
    }

    pub async fn disconnect(&self) -> Result<(), String> {
        self.backend.disconnect().await;
        self.set_state(ConnectionState::Disconnected, None).await;
        Ok(())
    }

    pub async fn send_command(&self, cmd: Z407Command) -> Result<(), String> {
        let bytes = cmd.encode();
        let desc = cmd.description().to_string();
        self.record_frame(DiagnosticFrame::tx(now_ms(), &bytes, desc))
            .await;

        let res = self.backend.write(&bytes).await;
        if let Err(err) = &res {
            self.record_frame(DiagnosticFrame::system(
                now_ms(),
                format!("Write failed: {err}"),
            ))
            .await;
            return res;
        }

        let input_label = match cmd {
            Z407Command::InputBluetooth => Some("bluetooth"),
            Z407Command::InputAux => Some("aux"),
            Z407Command::InputUsb => Some("usb"),
            _ => None,
        };
        if let Some(label) = input_label {
            let mut guard = self.shared.lock().await;
            guard.last_input = Some(label.to_string());
        }

        Ok(())
    }

    pub async fn send_raw_hex(&self, hex: String) -> Result<(), String> {
        let bytes = parse_hex(&hex).map_err(|e| e.to_string())?;
        let cmd = Z407Command::from_bytes(&bytes).unwrap_or(Z407Command::Raw(bytes));
        self.send_command(cmd).await
    }
}

#[tauri::command]
pub async fn scan_devices(state: State<'_, Z407Controller>) -> Result<Vec<BleDeviceInfo>, String> {
    state.scan().await
}

#[tauri::command]
pub async fn connect_device(
    device_id: String,
    state: State<'_, Z407Controller>,
) -> Result<StatusSnapshot, String> {
    state.connect_device(device_id).await
}

#[tauri::command]
pub async fn auto_connect(state: State<'_, Z407Controller>) -> Result<StatusSnapshot, String> {
    state.auto_connect().await
}

#[tauri::command]
pub async fn disconnect_device(state: State<'_, Z407Controller>) -> Result<(), String> {
    state.disconnect().await
}

#[tauri::command]
pub async fn send_command(
    command: Z407Command,
    state: State<'_, Z407Controller>,
) -> Result<(), String> {
    state.send_command(command).await
}

#[tauri::command]
pub async fn send_raw_hex(hex: String, state: State<'_, Z407Controller>) -> Result<(), String> {
    state.send_raw_hex(hex).await
}

#[tauri::command]
pub async fn get_status(state: State<'_, Z407Controller>) -> Result<StatusSnapshot, String> {
    Ok(state.status().await)
}

#[tauri::command]
pub async fn get_diagnostic_log(
    state: State<'_, Z407Controller>,
) -> Result<Vec<DiagnosticFrame>, String> {
    Ok(state.diagnostic_log().await)
}

#[tauri::command]
pub async fn clear_diagnostic_log(state: State<'_, Z407Controller>) -> Result<(), String> {
    state.clear_diagnostic_log().await;
    Ok(())
}

#[tauri::command]
pub async fn request_ble_permissions(state: State<'_, Z407Controller>) -> Result<bool, String> {
    state.request_permissions().await
}

pub fn setup_controller(app: &AppHandle) {
    let controller = Z407Controller::new(app.clone());
    app.manage(controller);
}
