use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{broadcast, Mutex, Notify};
use tokio::time::{timeout, Instant};
use z407_core::{
    parse_hex, AutoReleaseTracker, CommandQueue, ConnectionState, DiagnosticFrame, DiagnosticLog,
    Z407Command, Z407Response,
};

#[cfg(target_os = "android")]
mod android;
#[cfg(not(target_os = "android"))]
mod desktop;

pub const EVENT_STATE: &str = "z407://state";
pub const EVENT_STATUS: &str = "z407://status";
pub const EVENT_FRAME: &str = "z407://frame";
pub const EVENT_DEVICES: &str = "z407://devices";

const ACK_WAIT_TIMEOUT: Duration = Duration::from_millis(150);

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
    pub last_device: Option<BleDeviceInfo>,
    pub active_mode: String,
    pub last_input: Option<String>,
    pub auto_release: bool,
    pub auto_release_secs: u64,
    pub slot_released: bool,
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
    last_device: Option<BleDeviceInfo>,
    active_mode: String,
    last_input: Option<String>,
    slot_released: bool,
    log: DiagnosticLog,
}

impl Default for SharedState {
    fn default() -> Self {
        Self {
            connection: ConnectionState::Disconnected,
            connected_device: None,
            last_device: None,
            active_mode: "volume".to_string(),
            last_input: None,
            slot_released: false,
            log: DiagnosticLog::default(),
        }
    }
}

#[derive(Clone)]
pub struct Z407Controller {
    app: AppHandle,
    shared: Arc<Mutex<SharedState>>,
    ack_tx: broadcast::Sender<Z407Response>,
    queue: Arc<Mutex<CommandQueue>>,
    queue_notify: Arc<Notify>,
    connect_lock: Arc<Mutex<()>>,
    auto_release: Arc<Mutex<AutoReleaseTracker>>,
    #[cfg(not(target_os = "android"))]
    backend: Arc<desktop::DesktopBleBackend>,
    #[cfg(target_os = "android")]
    backend: Arc<android::AndroidBleBackend>,
}

impl Z407Controller {
    pub fn new(app: AppHandle) -> Self {
        let shared = Arc::new(Mutex::new(SharedState::default()));
        let (ack_tx, _) = broadcast::channel(64);
        let queue = Arc::new(Mutex::new(CommandQueue::new()));
        let queue_notify = Arc::new(Notify::new());
        let connect_lock = Arc::new(Mutex::new(()));
        let auto_release = Arc::new(Mutex::new(AutoReleaseTracker::new()));
        #[cfg(not(target_os = "android"))]
        let backend = Arc::new(desktop::DesktopBleBackend::new());
        #[cfg(target_os = "android")]
        let backend = Arc::new(android::AndroidBleBackend::new());

        Self {
            app,
            shared,
            ack_tx,
            queue,
            queue_notify,
            connect_lock,
            auto_release,
            backend,
        }
    }

    fn spawn_command_worker(&self) {
        let ctrl = self.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                let maybe_cmd = {
                    let mut q = ctrl.queue.lock().await;
                    q.pop_next()
                };

                let Some(cmd) = maybe_cmd else {
                    ctrl.queue_notify.notified().await;
                    continue;
                };

                if !ctrl.backend.is_connected().await {
                    if let Err(_err) = ctrl.connect_on_demand().await {
                        ctrl.queue.lock().await.clear();
                        continue;
                    }
                }

                let mut ack_rx = ctrl.ack_tx.subscribe();
                let bytes = cmd.encode();
                let desc = cmd.description().to_string();
                ctrl.record_frame(DiagnosticFrame::tx(now_ms(), &bytes, desc))
                    .await;

                if let Err(err) = ctrl.backend.write(&bytes).await {
                    ctrl.record_frame(DiagnosticFrame::system(
                        now_ms(),
                        format!("Write failed: {err}"),
                    ))
                    .await;
                    ctrl.auto_release.lock().await.clear_activity();
                    ctrl.backend.disconnect().await;
                    ctrl.queue.lock().await.clear();
                    ctrl.set_state(ConnectionState::Error(err), None).await;
                    continue;
                }

                let input_label = match cmd {
                    Z407Command::InputBluetooth => Some("bluetooth"),
                    Z407Command::InputAux => Some("aux"),
                    Z407Command::InputUsb => Some("usb"),
                    _ => None,
                };
                if let Some(label) = input_label {
                    ctrl.update_last_input(label).await;
                }

                let deadline = Instant::now() + ACK_WAIT_TIMEOUT;
                loop {
                    let now = Instant::now();
                    if now >= deadline {
                        ctrl.record_frame(DiagnosticFrame::system(
                            now_ms(),
                            "ACK timeout (150ms)",
                        ))
                        .await;
                        break;
                    }
                    match timeout(deadline - now, ack_rx.recv()).await {
                        Ok(Ok(resp)) => {
                            if CommandQueue::should_ack_match(&cmd, &resp) {
                                break;
                            }
                        }
                        Ok(Err(broadcast::error::RecvError::Lagged(_))) => continue,
                        Ok(Err(broadcast::error::RecvError::Closed)) => break,
                        Err(_) => {
                            ctrl.record_frame(DiagnosticFrame::system(
                                now_ms(),
                                "ACK timeout (150ms)",
                            ))
                            .await;
                            break;
                        }
                    }
                }

                ctrl.schedule_idle_release().await;
            }
        });
    }

    async fn build_snapshot(&self) -> StatusSnapshot {
        let (auto_release, auto_release_secs) = {
            let tracker = self.auto_release.lock().await;
            (tracker.is_enabled(), tracker.timeout_secs())
        };
        let guard = self.shared.lock().await;
        StatusSnapshot {
            state: guard.connection.clone(),
            connected_device: guard.connected_device.clone(),
            last_device: guard.last_device.clone(),
            active_mode: guard.active_mode.clone(),
            last_input: guard.last_input.clone(),
            auto_release,
            auto_release_secs,
            slot_released: guard.slot_released,
        }
    }

    async fn emit_status(&self) -> StatusSnapshot {
        let snapshot = self.build_snapshot().await;
        let _ = self.app.emit(EVENT_STATUS, &snapshot);
        snapshot
    }

    async fn update_last_input(&self, label: &str) {
        {
            let mut guard = self.shared.lock().await;
            guard.last_input = Some(label.to_string());
        }
        let _ = self.emit_status().await;
    }

    pub async fn set_state(&self, state: ConnectionState, device: Option<BleDeviceInfo>) {
        let (emit_state, sys_msg) = {
            let mut guard = self.shared.lock().await;
            guard.connection = state.clone();
            if let Some(d) = device {
                guard.connected_device = Some(d.clone());
                guard.last_device = Some(d);
                if matches!(state, ConnectionState::Ready) {
                    guard.slot_released = false;
                }
            } else if matches!(state, ConnectionState::Disconnected | ConnectionState::Error(_)) {
                guard.connected_device = None;
            }
            if matches!(state, ConnectionState::Ready) {
                guard.slot_released = false;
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
        let _ = self.emit_status().await;
        self.record_frame(DiagnosticFrame::system(now_ms(), sys_msg))
            .await;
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
        let _ = self.ack_tx.send(resp);
    }

    pub async fn status(&self) -> StatusSnapshot {
        self.build_snapshot().await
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

    async fn schedule_idle_release(&self) {
        let (enabled, generation, timeout_ms) = {
            let mut tracker = self.auto_release.lock().await;
            let gen = tracker.record_activity(now_ms());
            (tracker.is_enabled(), gen, tracker.timeout_ms())
        };
        if !enabled {
            return;
        }
        let ctrl = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(timeout_ms)).await;
            ctrl.try_auto_release(generation).await;
        });
    }

    async fn try_auto_release(&self, expected_gen: u64) {
        let queue_empty = self.queue.lock().await.is_empty();
        let is_connected = self.backend.is_connected().await;
        let (should_release, secs) = {
            let tracker = self.auto_release.lock().await;
            (
                tracker.should_release(now_ms(), expected_gen, queue_empty, is_connected),
                tracker.timeout_secs(),
            )
        };
        if should_release {
            let _ = self
                .release_slot(&format!("Released BLE slot (idle {secs}s)"))
                .await;
        }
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
                self.set_state(ConnectionState::Error(err.clone()), None)
                    .await;
                Err(err)
            }
        }
    }

    async fn connect_device_inner(&self, device_id: &str) -> Result<BleDeviceInfo, String> {
        let controller = self.clone();
        let res = self.backend.connect(device_id, controller).await;
        match res {
            Ok(info) => {
                self.set_state(ConnectionState::Ready, Some(info.clone()))
                    .await;
                self.schedule_idle_release().await;
                Ok(info)
            }
            Err(err) => {
                self.set_state(ConnectionState::Error(err.clone()), None)
                    .await;
                Err(err)
            }
        }
    }

    async fn auto_connect_inner(&self) -> Result<BleDeviceInfo, String> {
        let _ = self.request_permissions().await;
        let devices = self.scan().await?;
        let target = devices.into_iter().find(|d| d.is_z407).ok_or_else(|| {
            "No Logitech Z407 (0xFDC2) found nearby. Check that it is powered on.".to_string()
        })?;
        self.connect_device_inner(&target.id).await
    }

    async fn connect_on_demand(&self) -> Result<(), String> {
        let _guard = self.connect_lock.lock().await;
        if self.backend.is_connected().await {
            return Ok(());
        }

        let last_device = {
            let guard = self.shared.lock().await;
            guard.last_device.clone()
        };

        if let Some(dev) = last_device {
            match self.backend.connect(&dev.id, self.clone()).await {
                Ok(info) => {
                    self.set_state(ConnectionState::Ready, Some(info)).await;
                    return Ok(());
                }
                Err(err) => {
                    self.record_frame(DiagnosticFrame::system(
                        now_ms(),
                        format!("Direct reconnect failed ({err}); falling back to scan"),
                    ))
                    .await;
                }
            }
        }

        self.auto_connect_inner().await.map(|_| ())
    }

    pub async fn connect_device(&self, device_id: String) -> Result<StatusSnapshot, String> {
        let _guard = self.connect_lock.lock().await;
        let _ = self.connect_device_inner(&device_id).await?;
        Ok(self.build_snapshot().await)
    }

    pub async fn auto_connect(&self) -> Result<StatusSnapshot, String> {
        let _guard = self.connect_lock.lock().await;
        let _ = self.auto_connect_inner().await?;
        Ok(self.build_snapshot().await)
    }

    pub async fn disconnect(&self) -> Result<(), String> {
        self.queue.lock().await.clear();
        self.auto_release.lock().await.clear_activity();
        self.backend.disconnect().await;
        {
            let mut guard = self.shared.lock().await;
            guard.slot_released = false;
        }
        self.set_state(ConnectionState::Disconnected, None).await;
        Ok(())
    }

    pub async fn release_slot(&self, reason: &str) -> StatusSnapshot {
        self.queue.lock().await.clear();
        self.auto_release.lock().await.clear_activity();
        self.backend.disconnect().await;
        {
            let mut guard = self.shared.lock().await;
            guard.connection = ConnectionState::Disconnected;
            guard.connected_device = None;
            guard.slot_released = true;
        }
        let _ = self.app.emit(EVENT_STATE, ConnectionState::Disconnected);
        let snapshot = self.emit_status().await;
        self.record_frame(DiagnosticFrame::system(now_ms(), reason.to_string()))
            .await;
        snapshot
    }

    pub async fn release_if_auto_enabled(&self, reason: &str) {
        let enabled = self.auto_release.lock().await.is_enabled();
        if !enabled {
            return;
        }
        let is_connected = self.backend.is_connected().await;
        let has_pending = !self.queue.lock().await.is_empty();
        if is_connected || has_pending {
            let _ = self.release_slot(reason).await;
        }
    }

    pub async fn set_auto_release(&self, enabled: bool) -> StatusSnapshot {
        {
            let mut tracker = self.auto_release.lock().await;
            tracker.set_enabled(enabled);
        }
        if enabled {
            let is_connected = self.backend.is_connected().await;
            let queue_empty = self.queue.lock().await.is_empty();
            if is_connected && queue_empty {
                self.schedule_idle_release().await;
            }
        }
        let msg = if enabled {
            "Auto-release enabled (6s idle)"
        } else {
            "Auto-release disabled (keep connected)"
        };
        self.record_frame(DiagnosticFrame::system(now_ms(), msg))
            .await;
        self.emit_status().await
    }

    pub async fn on_unexpected_disconnect(&self) {
        let should_transition = {
            let guard = self.shared.lock().await;
            !matches!(guard.connection, ConnectionState::Disconnected) && !guard.slot_released
        };
        if !should_transition {
            return;
        }
        self.queue.lock().await.clear();
        self.auto_release.lock().await.clear_activity();
        {
            let mut guard = self.shared.lock().await;
            guard.connection = ConnectionState::Disconnected;
            guard.connected_device = None;
            guard.slot_released = false;
        }
        let _ = self.app.emit(EVENT_STATE, ConnectionState::Disconnected);
        let _ = self.emit_status().await;
        self.record_frame(DiagnosticFrame::system(
            now_ms(),
            "BLE link dropped unexpectedly",
        ))
        .await;
    }

    pub async fn send_command(&self, cmd: Z407Command) -> Result<(), String> {
        let outcome = {
            let mut q = self.queue.lock().await;
            q.enqueue(cmd)
        };
        if outcome.dropped_opposite > 0 {
            self.record_frame(DiagnosticFrame::system(
                now_ms(),
                format!(
                    "Dropped {} stale opposite-direction step(s) on reversal",
                    outcome.dropped_opposite
                ),
            ))
            .await;
        }
        self.queue_notify.notify_one();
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

#[tauri::command]
pub async fn set_auto_release(
    enabled: bool,
    state: State<'_, Z407Controller>,
) -> Result<StatusSnapshot, String> {
    Ok(state.set_auto_release(enabled).await)
}

#[tauri::command]
pub async fn release_slot_now(state: State<'_, Z407Controller>) -> Result<StatusSnapshot, String> {
    Ok(state.release_slot("Released BLE slot manually").await)
}

#[tauri::command]
pub async fn notify_background(state: State<'_, Z407Controller>) -> Result<(), String> {
    state
        .release_if_auto_enabled("Released BLE slot (app backgrounded)")
        .await;
    Ok(())
}

pub fn setup_controller(app: &AppHandle) {
    let controller = Z407Controller::new(app.clone());
    controller.spawn_command_worker();
    app.manage(controller);
}
