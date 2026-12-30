use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use btleplug::api::{Central, Characteristic, Manager as _, Peripheral as _, ScanFilter, WriteType};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures::StreamExt;
use tokio::sync::{mpsc, Mutex};
use tokio::time::{sleep, timeout};
use z407_core::{
    ConnectionState, DiagnosticFrame, HandshakeAction, HandshakeMachine, Z407Response,
    COMMAND_CHAR_UUID, RESPONSE_CHAR_UUID, SERVICE_UUID,
};

use super::{display_name, matches_z407, now_ms, BleDeviceInfo, Z407Controller};

const LOGI_MFG_ID: u16 = 0x01DA;

struct ActiveConnection {
    peripheral: Peripheral,
    cmd_char: Characteristic,
}

pub struct DesktopBleBackend {
    adapter: Mutex<Option<Adapter>>,
    discovered: Mutex<HashMap<String, Peripheral>>,
    active: Arc<Mutex<Option<ActiveConnection>>>,
    conn_gen: Arc<AtomicU64>,
    /// Serializes writes without holding `active` lock across slow I/O.
    write_gate: Mutex<()>,
}

impl DesktopBleBackend {
    pub fn new() -> Self {
        Self {
            adapter: Mutex::new(None),
            discovered: Mutex::new(HashMap::new()),
            active: Arc::new(Mutex::new(None)),
            conn_gen: Arc::new(AtomicU64::new(0)),
            write_gate: Mutex::new(()),
        }
    }

    pub async fn request_permissions(&self) -> Result<bool, String> {
        Ok(true)
    }

    pub async fn is_connected(&self) -> bool {
        let guard = self.active.lock().await;
        guard.is_some()
    }

    async fn ensure_adapter(&self) -> Result<Adapter, String> {
        let mut guard = self.adapter.lock().await;
        if let Some(a) = guard.clone() {
            return Ok(a);
        }
        let manager = Manager::new()
            .await
            .map_err(|e| format!("failed to initialize BLE manager: {e}"))?;
        let adapters = manager
            .adapters()
            .await
            .map_err(|e| format!("failed to list BLE adapters: {e}"))?;
        let adapter = adapters
            .into_iter()
            .next()
            .ok_or_else(|| "no Bluetooth adapter found".to_string())?;
        *guard = Some(adapter.clone());
        Ok(adapter)
    }

    pub async fn scan(&self) -> Result<Vec<BleDeviceInfo>, String> {
        let adapter = self.ensure_adapter().await?;
        let _ = adapter.start_scan(ScanFilter::default()).await;
        sleep(Duration::from_secs(5)).await;
        let _ = adapter.stop_scan().await;

        let peripherals = adapter
            .peripherals()
            .await
            .map_err(|e| format!("failed to enumerate BLE peripherals: {e}"))?;

        let mut list = Vec::new();
        let mut cache = HashMap::new();

        for p in peripherals {
            let props = match p.properties().await {
                Ok(Some(props)) => props,
                _ => continue,
            };
            let has_service = props.services.contains(&SERVICE_UUID);
            let has_mfg = props.manufacturer_data.contains_key(&LOGI_MFG_ID);
            let is_z407 = matches_z407(props.local_name.as_deref(), has_service, has_mfg);
            if !is_z407 {
                continue;
            }
            let id = p.id().to_string();
            let info = BleDeviceInfo {
                id: id.clone(),
                name: display_name(props.local_name.as_deref(), true),
                rssi: props.rssi,
                is_z407: true,
            };
            cache.insert(id, p);
            list.push(info);
        }

        // Sort strongest signal first.
        list.sort_by(|a, b| b.rssi.unwrap_or(i16::MIN).cmp(&a.rssi.unwrap_or(i16::MIN)));

        let mut disc = self.discovered.lock().await;
        *disc = cache;
        Ok(list)
    }

    pub async fn connect(
        &self,
        device_id: &str,
        controller: Z407Controller,
    ) -> Result<BleDeviceInfo, String> {
        self.disconnect().await;

        let peripheral = {
            let disc = self.discovered.lock().await;
            disc.get(device_id).cloned()
        }
        .ok_or_else(|| "selected device not found in scan cache; scan again".to_string())?;

        let props = peripheral.properties().await.ok().flatten();
        let info = BleDeviceInfo {
            id: device_id.to_string(),
            name: display_name(props.as_ref().and_then(|p| p.local_name.as_deref()), true),
            rssi: props.as_ref().and_then(|p| p.rssi),
            is_z407: true,
        };

        controller.set_state(ConnectionState::Connecting, Some(info.clone())).await;

        timeout(Duration::from_secs(10), peripheral.connect())
            .await
            .map_err(|_| "BLE connection timed out after 10s".to_string())?
            .map_err(|e| format!("BLE connect failed: {e}"))?;

        timeout(Duration::from_secs(10), peripheral.discover_services())
            .await
            .map_err(|_| "GATT service discovery timed out".to_string())?
            .map_err(|e| format!("GATT service discovery failed: {e}"))?;

        let chars = peripheral.characteristics();
        let cmd_char = chars
            .iter()
            .find(|c| c.uuid == COMMAND_CHAR_UUID)
            .cloned()
            .ok_or_else(|| "Z407 command characteristic not found".to_string())?;
        let resp_char = chars
            .iter()
            .find(|c| c.uuid == RESPONSE_CHAR_UUID)
            .cloned()
            .ok_or_else(|| "Z407 response characteristic not found".to_string())?;

        controller
            .set_state(ConnectionState::Subscribing, Some(info.clone()))
            .await;

        timeout(Duration::from_secs(8), peripheral.subscribe(&resp_char))
            .await
            .map_err(|_| "CCCD notification subscribe timed out".to_string())?
            .map_err(|e| format!("CCCD subscribe failed: {e}"))?;

        let mut notif_stream = peripheral
            .notifications()
            .await
            .map_err(|e| format!("failed to open notification stream: {e}"))?;

        let my_gen = self.conn_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let conn_gen = self.conn_gen.clone();
        let active_ref = self.active.clone();

        let (hs_tx, mut hs_rx) = mpsc::unbounded_channel::<Vec<u8>>();
        let ctrl_for_rx = controller.clone();
        tokio::spawn(async move {
            while let Some(item) = notif_stream.next().await {
                if item.uuid == RESPONSE_CHAR_UUID {
                    ctrl_for_rx.record_rx(&item.value).await;
                    let _ = hs_tx.send(item.value);
                }
            }
            if conn_gen.load(Ordering::SeqCst) == my_gen {
                let was_active = {
                    let mut guard = active_ref.lock().await;
                    guard.take().is_some()
                };
                if was_active {
                    ctrl_for_rx.on_unexpected_disconnect().await;
                }
            }
        });

        sleep(Duration::from_millis(180)).await;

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
                peripheral.write(&cmd_char, &bytes, WriteType::WithResponse),
            )
            .await
            .map_err(|_| "handshake step 1 write timed out".to_string())?
            .map_err(|e| format!("handshake step 1 write failed: {e}"))?;
        }

        let deadline = tokio::time::Instant::now() + Duration::from_secs(6);
        loop {
            if sm.state().is_ready() {
                break;
            }
            let now = tokio::time::Instant::now();
            if now >= deadline {
                let _ = peripheral.disconnect().await;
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
                                peripheral.write(&cmd_char, &out, WriteType::WithResponse),
                            )
                            .await
                            .map_err(|_| "handshake step 2 write timed out".to_string())?
                            .map_err(|e| format!("handshake step 2 write failed: {e}"))?;
                        }
                        HandshakeAction::Ready => break,
                        HandshakeAction::Fail(reason) => {
                            let _ = peripheral.disconnect().await;
                            return Err(reason);
                        }
                        HandshakeAction::None => {}
                    }
                }
                Ok(None) => {
                    let _ = peripheral.disconnect().await;
                    return Err("notification stream closed during handshake".to_string());
                }
                Err(_) => {
                    let _ = peripheral.disconnect().await;
                    return Err(format!("handshake timed out in state {:?}", sm.state()));
                }
            }
        }

        let mut active = self.active.lock().await;
        *active = Some(ActiveConnection {
            peripheral,
            cmd_char,
        });
        Ok(info)
    }

    pub async fn disconnect(&self) {
        self.conn_gen.fetch_add(1, Ordering::SeqCst);
        let conn = {
            let mut active = self.active.lock().await;
            active.take()
        };
        if let Some(c) = conn {
            let _ = timeout(Duration::from_secs(3), c.peripheral.disconnect()).await;
        }
    }

    pub async fn write(&self, bytes: &[u8]) -> Result<(), String> {
        let _gate = self.write_gate.lock().await;
        let (peripheral, cmd_char) = {
            let guard = self.active.lock().await;
            let conn = guard
                .as_ref()
                .ok_or_else(|| "not connected to a Z407 speaker".to_string())?;
            (conn.peripheral.clone(), conn.cmd_char.clone())
        };

        timeout(
            Duration::from_secs(3),
            peripheral.write(&cmd_char, bytes, WriteType::WithResponse),
        )
        .await
        .map_err(|_| "BLE write timed out after 3s".to_string())?
        .map_err(|e| format!("BLE write failed: {e}"))
    }
}
