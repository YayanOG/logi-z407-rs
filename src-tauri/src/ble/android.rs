use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tauri_plugin_blec::models::{BleDevice, WriteType};
use tauri_plugin_blec::OnDisconnectHandler;
use tokio::sync::{mpsc, Mutex};
use tokio::time::{sleep, timeout};
use z407_core::{
    ConnectionState, DiagnosticFrame, HandshakeAction, HandshakeMachine, Z407Response,
    COMMAND_CHAR_UUID, RESPONSE_CHAR_UUID, SERVICE_UUID,
};

use super::{display_name, matches_z407, now_ms, BleDeviceInfo, Z407Controller};

const MAX_CONNECT_ATTEMPTS: usize = 4;
const RETRY_BACKOFF_MS: [u64; 3] = [400, 800, 1500];

pub struct AndroidBleBackend {
    connected_info: Arc<Mutex<Option<BleDeviceInfo>>>,
    conn_gen: Arc<AtomicU64>,
    write_gate: Mutex<()>,
}

impl AndroidBleBackend {
    pub fn new() -> Self {
        Self {
            connected_info: Arc::new(Mutex::new(None)),
            conn_gen: Arc::new(AtomicU64::new(0)),
            write_gate: Mutex::new(()),
        }
    }

    pub async fn request_permissions(&self) -> Result<bool, String> {
        tauri_plugin_blec::check_permissions(true)
            .await
            .map_err(|e| format!("BLE permission request failed: {e}"))
    }

    pub async fn is_connected(&self) -> bool {
        let guard = self.connected_info.lock().await;
        guard.is_some()
    }

    pub async fn scan(&self) -> Result<Vec<BleDeviceInfo>, String> {
        let _ = self.request_permissions().await;
        let handler =
            tauri_plugin_blec::get_handler().map_err(|e| format!("BLE handler unavailable: {e}"))?;

        let (tx, mut rx) = mpsc::channel::<Vec<BleDevice>>(4);
        handler
            .discover(Some(tx), 5000, tauri_plugin_blec::models::ScanFilter::None, false)
            .await
            .map_err(|e| format!("Android BLE scan failed: {e}"))?;

        let mut last_devices = Vec::new();
        while let Ok(Some(batch)) = timeout(Duration::from_secs(6), rx.recv()).await {
            last_devices = batch;
        }
        let _ = handler.stop_scan().await;

        let mut results = Vec::new();
        for dev in last_devices {
            let has_service = dev.services.contains(&SERVICE_UUID);
            let has_mfg = dev.manufacturer_data.contains_key(&0x01DA);
            let is_z407 = matches_z407(Some(dev.name.as_str()), has_service, has_mfg);
            if !is_z407 {
                continue;
            }
            results.push(BleDeviceInfo {
                id: dev.address,
                name: display_name(Some(dev.name.as_str()), true),
                rssi: dev.rssi,
                is_z407: true,
            });
        }
        results.sort_by(|a, b| b.rssi.unwrap_or(i16::MIN).cmp(&a.rssi.unwrap_or(i16::MIN)));
        Ok(results)
    }

    pub async fn connect(
        &self,
        device_id: &str,
        controller: Z407Controller,
    ) -> Result<BleDeviceInfo, String> {
        let _ = self.request_permissions().await;
        let handler =
            tauri_plugin_blec::get_handler().map_err(|e| format!("BLE handler unavailable: {e}"))?;

        // Stop any active scan and let the Android BLE stack settle to avoid GATT 133.
        let _ = handler.stop_scan().await;
        sleep(Duration::from_millis(300)).await;

        let info = BleDeviceInfo {
            id: device_id.to_string(),
            name: "Logi Z407".to_string(),
            rssi: None,
            is_z407: true,
        };

        let mut connected = false;
        let mut last_err = String::new();
        for attempt in 1..=MAX_CONNECT_ATTEMPTS {
            let my_gen = self.conn_gen.fetch_add(1, Ordering::SeqCst) + 1;
            controller
                .set_state(ConnectionState::Connecting, Some(info.clone()))
                .await;
            controller
                .record_frame(DiagnosticFrame::system(
                    now_ms(),
                    format!("Android connect attempt {attempt}/{MAX_CONNECT_ATTEMPTS}"),
                ))
                .await;

            let gen_ref = self.conn_gen.clone();
            let info_ref = self.connected_info.clone();
            let ctrl_ref = controller.clone();
            let on_disconnect = OnDisconnectHandler::from_sync(move || {
                if gen_ref.load(Ordering::SeqCst) != my_gen {
                    return;
                }
                let info_ref = info_ref.clone();
                let ctrl_ref = ctrl_ref.clone();
                let gen_ref = gen_ref.clone();
                tauri::async_runtime::spawn(async move {
                    if gen_ref.load(Ordering::SeqCst) != my_gen {
                        return;
                    }
                    let was_connected = {
                        let mut guard = info_ref.lock().await;
                        guard.take().is_some()
                    };
                    if was_connected {
                        ctrl_ref.on_unexpected_disconnect().await;
                    }
                });
            });

            match timeout(
                Duration::from_secs(10),
                handler.connect(device_id, on_disconnect, true),
            )
            .await
            {
                Ok(Ok(_conn)) => {
                    connected = true;
                    break;
                }
                Ok(Err(e)) => {
                    last_err = e.to_string();
                }
                Err(_) => {
                    last_err = "connect timed out after 10s".to_string();
                }
            }

            controller
                .record_frame(DiagnosticFrame::system(
                    now_ms(),
                    format!("Connect attempt {attempt} failed ({last_err}); resetting GATT"),
                ))
                .await;
            let _ = handler.disconnect().await;
            if attempt < MAX_CONNECT_ATTEMPTS {
                let wait = RETRY_BACKOFF_MS[(attempt - 1).min(RETRY_BACKOFF_MS.len() - 1)];
                sleep(Duration::from_millis(wait)).await;
            }
        }

        if !connected {
            return Err(format!("failed after {MAX_CONNECT_ATTEMPTS} attempts: {last_err}"));
        }

        controller
            .set_state(ConnectionState::Subscribing, Some(info.clone()))
            .await;

        let (hs_tx, mut hs_rx) = mpsc::unbounded_channel::<Vec<u8>>();
        let ctrl_for_rx = controller.clone();
        timeout(
            Duration::from_secs(8),
            handler.subscribe(RESPONSE_CHAR_UUID, Some(SERVICE_UUID), move |data: Vec<u8>| {
                let ctrl = ctrl_for_rx.clone();
                let tx = hs_tx.clone();
                tokio::spawn(async move {
                    ctrl.record_rx(&data).await;
                    let _ = tx.send(data);
                });
            }),
        )
        .await
        .map_err(|_| "Android CCCD subscribe timed out".to_string())?
        .map_err(|e| format!("Android CCCD subscribe failed: {e}"))?;

        sleep(Duration::from_millis(200)).await;

        let mut sm = HandshakeMachine::new();
        if let HandshakeAction::Send(cmd) = sm.on_subscribed() {
            let bytes = cmd.encode();
            controller
                .set_state(ConnectionState::HandshakingStep1, Some(info.clone()))
                .await;
            controller
                .record_frame(DiagnosticFrame::tx(now_ms(), &bytes, cmd.description()))
                .await;
            timeout(
                Duration::from_secs(4),
                handler.send_data(
                    COMMAND_CHAR_UUID,
                    Some(SERVICE_UUID),
                    &bytes,
                    WriteType::WithResponse,
                ),
            )
            .await
            .map_err(|_| "handshake step 1 timed out".to_string())?
            .map_err(|e| format!("handshake step 1 failed: {e}"))?;
        }

        let deadline = tokio::time::Instant::now() + Duration::from_secs(6);
        loop {
            if sm.state().is_ready() {
                break;
            }
            let now = tokio::time::Instant::now();
            if now >= deadline {
                let _ = handler.disconnect().await;
                return Err(format!("handshake timed out in state {:?}", sm.state()));
            }
            match timeout(deadline - now, hs_rx.recv()).await {
                Ok(Some(bytes)) => {
                    let resp = Z407Response::decode(&bytes);
                    match sm.on_response(&resp) {
                        HandshakeAction::Send(cmd) => {
                            let out = cmd.encode();
                            controller
                                .set_state(ConnectionState::HandshakingStep2, Some(info.clone()))
                                .await;
                            controller
                                .record_frame(DiagnosticFrame::tx(
                                    now_ms(),
                                    &out,
                                    cmd.description(),
                                ))
                                .await;
                            timeout(
                                Duration::from_secs(4),
                                handler.send_data(
                                    COMMAND_CHAR_UUID,
                                    Some(SERVICE_UUID),
                                    &out,
                                    WriteType::WithResponse,
                                ),
                            )
                            .await
                            .map_err(|_| "handshake step 2 timed out".to_string())?
                            .map_err(|e| format!("handshake step 2 failed: {e}"))?;
                        }
                        HandshakeAction::Ready => break,
                        HandshakeAction::Fail(reason) => {
                            let _ = handler.disconnect().await;
                            return Err(reason);
                        }
                        HandshakeAction::None => {}
                    }
                }
                Ok(None) => {
                    let _ = handler.disconnect().await;
                    return Err("notification stream closed during handshake".to_string());
                }
                Err(_) => {
                    let _ = handler.disconnect().await;
                    return Err(format!("handshake timed out in state {:?}", sm.state()));
                }
            }
        }

        let mut guard = self.connected_info.lock().await;
        *guard = Some(info.clone());
        Ok(info)
    }

    pub async fn disconnect(&self) {
        self.conn_gen.fetch_add(1, Ordering::SeqCst);
        if let Ok(handler) = tauri_plugin_blec::get_handler() {
            let _ = timeout(Duration::from_secs(3), handler.disconnect()).await;
        }
        let mut guard = self.connected_info.lock().await;
        *guard = None;
    }

    pub async fn write(&self, bytes: &[u8]) -> Result<(), String> {
        let _gate = self.write_gate.lock().await;
        let handler =
            tauri_plugin_blec::get_handler().map_err(|e| format!("BLE handler unavailable: {e}"))?;
        timeout(
            Duration::from_secs(3),
            handler.send_data(
                COMMAND_CHAR_UUID,
                Some(SERVICE_UUID),
                bytes,
                WriteType::WithResponse,
            ),
        )
        .await
        .map_err(|_| "BLE write timed out after 3s".to_string())?
        .map_err(|e| format!("BLE write failed: {e}"))
    }
}
