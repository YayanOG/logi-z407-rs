use std::env;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use btleplug::api::{
    Central, CharPropFlags, Characteristic, Manager as _, Peripheral as _, ScanFilter, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures::StreamExt;
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout};
use z407_core::{
    format_hex, parse_hex, HandshakeAction, HandshakeMachine, Z407Command, Z407Response,
    COMMAND_CHAR_UUID, RESPONSE_CHAR_UUID, SERVICE_UUID,
};

fn ts_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn is_z407_candidate(name: Option<&str>, services: &[uuid::Uuid]) -> bool {
    if services.contains(&SERVICE_UUID) {
        return true;
    }
    if let Some(n) = name {
        let lower = n.to_ascii_lowercase();
        return lower.contains("z407") || lower.contains("logi");
    }
    false
}

async fn get_adapter() -> Result<Adapter, String> {
    let manager = Manager::new()
        .await
        .map_err(|e| format!("failed to initialize BLE manager: {e}"))?;
    let adapters = manager
        .adapters()
        .await
        .map_err(|e| format!("failed to list BLE adapters: {e}"))?;
    adapters
        .into_iter()
        .next()
        .ok_or_else(|| "no Bluetooth adapter found".to_string())
}

async fn scan_for_z407(adapter: &Adapter, duration: Duration, list_all: bool) -> Result<Option<Peripheral>, String> {
    let _ = adapter.start_scan(ScanFilter::default()).await;
    sleep(duration).await;
    let _ = adapter.stop_scan().await;

    let peripherals = adapter
        .peripherals()
        .await
        .map_err(|e| format!("failed to list peripherals: {e}"))?;

    let mut found: Option<Peripheral> = None;
    for p in peripherals {
        let props = match p.properties().await {
            Ok(Some(props)) => props,
            _ => continue,
        };
        let matches = is_z407_candidate(props.local_name.as_deref(), &props.services);
        if list_all || matches {
            let tag = if matches { "[MATCH]" } else { "[OTHER]" };
            let mfg: Vec<String> = props
                .manufacturer_data
                .iter()
                .map(|(k, v)| format!("0x{k:04X}:[{}]", format_hex(v)))
                .collect();
            let sdata: Vec<String> = props
                .service_data
                .iter()
                .map(|(k, v)| format!("{k}:[{}]", format_hex(v)))
                .collect();
            println!(
                "{tag} name={:?} rssi={:?} services={:?} mfg={:?} sdata={:?}",
                props.local_name, props.rssi, props.services, mfg, sdata
            );
        }
        if matches && found.is_none() {
            found = Some(p);
        }
    }

    Ok(found)
}

fn choose_write_type(ch: &Characteristic) -> WriteType {
    if ch.properties.contains(CharPropFlags::WRITE_WITHOUT_RESPONSE)
        && !ch.properties.contains(CharPropFlags::WRITE)
    {
        WriteType::WithoutResponse
    } else {
        WriteType::WithResponse
    }
}

async fn connect_and_handshake(
    peripheral: &Peripheral,
) -> Result<(Characteristic, WriteType, mpsc::UnboundedReceiver<Vec<u8>>), String> {
    println!("[{}] Connecting to Z407 peripheral...", ts_ms());
    timeout(Duration::from_secs(12), peripheral.connect())
        .await
        .map_err(|_| "connect timed out after 12s".to_string())?
        .map_err(|e| format!("connect failed: {e}"))?;

    println!("[{}] Discovering GATT services...", ts_ms());
    timeout(Duration::from_secs(10), peripheral.discover_services())
        .await
        .map_err(|_| "discover_services timed out after 10s".to_string())?
        .map_err(|e| format!("discover_services failed: {e}"))?;

    let chars = peripheral.characteristics();
    for c in &chars {
        if c.service_uuid == SERVICE_UUID
            || c.uuid == COMMAND_CHAR_UUID
            || c.uuid == RESPONSE_CHAR_UUID
        {
            println!(
                "  GATT svc={} char={} props={:?}",
                c.service_uuid, c.uuid, c.properties
            );
        }
    }

    let cmd_char = chars
        .iter()
        .find(|c| c.uuid == COMMAND_CHAR_UUID)
        .cloned()
        .ok_or_else(|| "COMMAND_CHAR_UUID not found".to_string())?;
    let resp_char = chars
        .iter()
        .find(|c| c.uuid == RESPONSE_CHAR_UUID)
        .cloned()
        .ok_or_else(|| "RESPONSE_CHAR_UUID not found".to_string())?;

    let write_type = choose_write_type(&cmd_char);
    println!(
        "[{}] Selected write_type={:?} (cmd props={:?})",
        ts_ms(),
        write_type,
        cmd_char.properties
    );

    println!("[{}] Subscribing to RESPONSE_CHAR_UUID (CCCD)...", ts_ms());
    timeout(Duration::from_secs(8), peripheral.subscribe(&resp_char))
        .await
        .map_err(|_| "subscribe timed out after 8s".to_string())?
        .map_err(|e| format!("subscribe failed: {e}"))?;

    let mut notif_stream = peripheral
        .notifications()
        .await
        .map_err(|e| format!("failed to open notification stream: {e}"))?;

    let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
    tokio::spawn(async move {
        while let Some(item) = notif_stream.next().await {
            if item.uuid == RESPONSE_CHAR_UUID {
                let _ = tx.send(item.value);
            }
        }
    });

    // Small settle delay for Windows GATT CCCD stability
    sleep(Duration::from_millis(200)).await;

    let mut sm = HandshakeMachine::new();
    if let HandshakeAction::Send(cmd) = sm.on_subscribed() {
        let bytes = cmd.encode();
        println!("[{}] TX {} ({})", ts_ms(), format_hex(&bytes), cmd.description());
        peripheral
            .write(&cmd_char, &bytes, write_type)
            .await
            .map_err(|e| format!("write handshake step 1 failed: {e}"))?;
    }

    let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
    loop {
        if sm.state().is_ready() {
            println!("[{}] Handshake READY!", ts_ms());
            break;
        }
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return Err(format!("handshake timed out in state {:?}", sm.state()));
        }
        match timeout(deadline - now, rx.recv()).await {
            Ok(Some(bytes)) => {
                let resp = Z407Response::decode(&bytes);
                println!("[{}] RX {} ({})", ts_ms(), format_hex(&bytes), resp.description());
                match sm.on_response(&resp) {
                    HandshakeAction::Send(cmd) => {
                        let out = cmd.encode();
                        println!("[{}] TX {} ({})", ts_ms(), format_hex(&out), cmd.description());
                        peripheral
                            .write(&cmd_char, &out, write_type)
                            .await
                            .map_err(|e| format!("write handshake step 2 failed: {e}"))?;
                    }
                    HandshakeAction::Ready => {
                        println!("[{}] Handshake READY!", ts_ms());
                        break;
                    }
                    HandshakeAction::Fail(reason) => return Err(reason),
                    HandshakeAction::None => {}
                }
            }
            Ok(None) => return Err("notification stream closed during handshake".to_string()),
            Err(_) => return Err(format!("handshake timed out in state {:?}", sm.state())),
        }
    }

    Ok((cmd_char, write_type, rx))
}

async fn send_and_listen(
    peripheral: &Peripheral,
    cmd_char: &Characteristic,
    write_type: WriteType,
    rx: &mut mpsc::UnboundedReceiver<Vec<u8>>,
    cmd: Z407Command,
    wait_ms: u64,
) -> Result<(), String> {
    let bytes = cmd.encode();
    println!("[{}] TX {} ({})", ts_ms(), format_hex(&bytes), cmd.description());
    timeout(Duration::from_secs(5), peripheral.write(cmd_char, &bytes, write_type))
        .await
        .map_err(|_| "write timed out".to_string())?
        .map_err(|e| format!("write failed: {e}"))?;

    let deadline = tokio::time::Instant::now() + Duration::from_millis(wait_ms);
    loop {
        let now = tokio::time::Instant::now();
        if now >= deadline {
            break;
        }
        match timeout(deadline - now, rx.recv()).await {
            Ok(Some(data)) => {
                let resp = Z407Response::decode(&data);
                println!("[{}] RX {} ({})", ts_ms(), format_hex(&data), resp.description());
            }
            Ok(None) => break,
            Err(_) => break,
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mode = args.first().map(String::as_str).unwrap_or("test");

    let adapter = match get_adapter().await {
        Ok(a) => a,
        Err(e) => {
            eprintln!("ERROR: {e}");
            std::process::exit(1);
        }
    };

    let list_all = mode == "scan";
    println!("[{}] Scanning BLE advertisements (6s)...", ts_ms());
    let peripheral = match scan_for_z407(&adapter, Duration::from_secs(6), list_all).await {
        Ok(Some(p)) => p,
        Ok(None) => {
            eprintln!("RESULT: No Z407 (0xFDC2) peripheral found during scan.");
            std::process::exit(2);
        }
        Err(e) => {
            eprintln!("ERROR: {e}");
            std::process::exit(1);
        }
    };

    if mode == "scan" {
        return;
    }

    let (cmd_char, write_type, mut rx) = match connect_and_handshake(&peripheral).await {
        Ok(v) => v,
        Err(e) => {
            eprintln!("ERROR: {e}");
            let _ = peripheral.disconnect().await;
            std::process::exit(1);
        }
    };

    let res = match mode {
        "test" => {
            // Drain any trailing handshake notice (e.g., 0xD40003)
            let _ = send_and_listen(&peripheral, &cmd_char, write_type, &mut rx, Z407Command::VolumeUp, 1200).await;
            send_and_listen(&peripheral, &cmd_char, write_type, &mut rx, Z407Command::VolumeDown, 1200).await
        }
        "pair" => {
            let _ = send_and_listen(&peripheral, &cmd_char, write_type, &mut rx, Z407Command::InputBluetooth, 1200).await;
            send_and_listen(&peripheral, &cmd_char, write_type, &mut rx, Z407Command::BluetoothPairing, 3000).await
        }
        "factory-reset" => {
            send_and_listen(&peripheral, &cmd_char, write_type, &mut rx, Z407Command::FactoryReset, 3500).await
        }
        "send" => {
            let Some(hex_arg) = args.get(1) else {
                eprintln!("Usage: z407-probe send <HEX>");
                let _ = peripheral.disconnect().await;
                std::process::exit(1);
            };
            match parse_hex(hex_arg) {
                Ok(bytes) => {
                    send_and_listen(&peripheral, &cmd_char, write_type, &mut rx, Z407Command::Raw(bytes), 2000).await
                }
                Err(e) => Err(e.to_string()),
            }
        }
        other => Err(format!("unknown mode '{other}'. Use: scan | test | pair | factory-reset | send <HEX>")),
    };

    let _ = peripheral.disconnect().await;
    if let Err(e) = res {
        eprintln!("ERROR: {e}");
        std::process::exit(1);
    }
    println!("[{}] Disconnected cleanly.", ts_ms());
}
