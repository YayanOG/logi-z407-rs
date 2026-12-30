use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::{uuid, Uuid};

/// Primary custom GATT Service UUID advertised by the Logitech Z407 subwoofer.
pub const SERVICE_UUID: Uuid = uuid!("0000fdc2-0000-1000-8000-00805f9b34fb");

/// GATT Characteristic UUID for writing commands to the Z407.
pub const COMMAND_CHAR_UUID: Uuid = uuid!("c2e758b9-0e78-41e0-b0cb-98a593193fc5");

/// GATT Characteristic UUID for receiving notifications from the Z407.
pub const RESPONSE_CHAR_UUID: Uuid = uuid!("b84ac9c6-29c5-46d4-bba1-9d534784330f");

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    #[error("hex payload cannot be empty")]
    EmptyHex,
    #[error("hex payload has odd number of nibbles: {0}")]
    OddHexLength(usize),
    #[error("invalid hex character in payload: {0}")]
    InvalidHex(String),
}

/// Commands sent from a controller to the Logitech Z407 over `COMMAND_CHAR_UUID`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "snake_case")]
pub enum Z407Command {
    BassUp,
    BassDown,
    VolumeUp,
    VolumeDown,
    PlayPause,
    NextTrack,
    PreviousTrack,
    InputBluetooth,
    InputAux,
    InputUsb,
    BluetoothPairing,
    FactoryReset,
    HandshakeInit,
    HandshakeAck,
    Raw(Vec<u8>),
}

impl Z407Command {
    /// Encode this command into its wire-format byte sequence.
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::BassUp => vec![0x80, 0x00],
            Self::BassDown => vec![0x80, 0x01],
            Self::VolumeUp => vec![0x80, 0x02],
            Self::VolumeDown => vec![0x80, 0x03],
            Self::PlayPause => vec![0x80, 0x04],
            Self::NextTrack => vec![0x80, 0x05],
            Self::PreviousTrack => vec![0x80, 0x06],
            Self::InputBluetooth => vec![0x81, 0x01],
            Self::InputAux => vec![0x81, 0x02],
            Self::InputUsb => vec![0x81, 0x03],
            Self::BluetoothPairing => vec![0x82, 0x00],
            Self::FactoryReset => vec![0x83, 0x00],
            Self::HandshakeInit => vec![0x84, 0x05],
            Self::HandshakeAck => vec![0x84, 0x00],
            Self::Raw(bytes) => bytes.clone(),
        }
    }

    /// Human-readable English description of this command.
    pub fn description(&self) -> &'static str {
        match self {
            Self::BassUp => "Bass Up",
            Self::BassDown => "Bass Down",
            Self::VolumeUp => "Volume Up",
            Self::VolumeDown => "Volume Down",
            Self::PlayPause => "Play / Pause",
            Self::NextTrack => "Next Track",
            Self::PreviousTrack => "Previous Track",
            Self::InputBluetooth => "Input: Bluetooth",
            Self::InputAux => "Input: AUX",
            Self::InputUsb => "Input: USB",
            Self::BluetoothPairing => "Enter Bluetooth Pairing Mode",
            Self::FactoryReset => "Factory Reset",
            Self::HandshakeInit => "Handshake Init",
            Self::HandshakeAck => "Handshake Ack",
            Self::Raw(_) => "Raw Command",
        }
    }

    /// Decode a wire-format command byte slice into a known `Z407Command` when possible.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        match bytes {
            [0x80, 0x00] => Some(Self::BassUp),
            [0x80, 0x01] => Some(Self::BassDown),
            [0x80, 0x02] => Some(Self::VolumeUp),
            [0x80, 0x03] => Some(Self::VolumeDown),
            [0x80, 0x04] => Some(Self::PlayPause),
            [0x80, 0x05] => Some(Self::NextTrack),
            [0x80, 0x06] => Some(Self::PreviousTrack),
            [0x81, 0x01] => Some(Self::InputBluetooth),
            [0x81, 0x02] => Some(Self::InputAux),
            [0x81, 0x03] => Some(Self::InputUsb),
            [0x82, 0x00] => Some(Self::BluetoothPairing),
            [0x83, 0x00] => Some(Self::FactoryReset),
            [0x84, 0x05] => Some(Self::HandshakeInit),
            [0x84, 0x00] => Some(Self::HandshakeAck),
            _ => None,
        }
    }
}

/// Notifications received from the Logitech Z407 over `RESPONSE_CHAR_UUID`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "snake_case")]
pub enum Z407Response {
    HandshakeInitAck,
    HandshakeComplete,
    ConnectedNotice,
    /// Alternate handshake completion/status notice emitted depending on active input/state (e.g., `0xD40002`).
    HandshakeStatus(u8),
    /// Status/input event emitted by hardware (observed live: `0xCF0B` on connect, `0xCF04` on BT switch).
    StatusEvent(u8),
    CommandAck(Z407Command),
    Unknown(Vec<u8>),
}

impl Z407Response {
    /// Decode a raw BLE notification payload into a structured `Z407Response`.
    pub fn decode(bytes: &[u8]) -> Self {
        match bytes {
            [0xD4, 0x05, _] => Self::HandshakeInitAck,
            [0xD4, 0x00, 0x01] => Self::HandshakeComplete,
            [0xD4, 0x00, 0x03] => Self::ConnectedNotice,
            [0xD4, 0x00, code] => Self::HandshakeStatus(*code),
            [0xCF, code] => Self::StatusEvent(*code),
            [0xC0, 0x00] => Self::CommandAck(Z407Command::BassUp),
            [0xC0, 0x01] => Self::CommandAck(Z407Command::BassDown),
            [0xC0, 0x02] => Self::CommandAck(Z407Command::VolumeUp),
            [0xC0, 0x03] => Self::CommandAck(Z407Command::VolumeDown),
            [0xC0, 0x04] => Self::CommandAck(Z407Command::PlayPause),
            [0xC0, 0x05] => Self::CommandAck(Z407Command::NextTrack),
            [0xC0, 0x06] => Self::CommandAck(Z407Command::PreviousTrack),
            [0xC1, 0x01] => Self::CommandAck(Z407Command::InputBluetooth),
            [0xC1, 0x02] => Self::CommandAck(Z407Command::InputAux),
            [0xC1, 0x03] => Self::CommandAck(Z407Command::InputUsb),
            [0xC2, 0x00] => Self::CommandAck(Z407Command::BluetoothPairing),
            [0xC3, 0x00] => Self::CommandAck(Z407Command::FactoryReset),
            _ => Self::Unknown(bytes.to_vec()),
        }
    }

    /// Human-readable English description of this response frame.
    pub fn description(&self) -> String {
        match self {
            Self::HandshakeInitAck => "Handshake Init ACK".to_string(),
            Self::HandshakeComplete => "Handshake Complete (Ready)".to_string(),
            Self::ConnectedNotice => "Connected Notice (0xD40003)".to_string(),
            Self::HandshakeStatus(code) => format!("Handshake Complete (0xD400{code:02X})"),
            Self::StatusEvent(0x0B) => "Device Status Notice (0xCF0B)".to_string(),
            Self::StatusEvent(0x04) => "Input/Pairing State Notice (0xCF04)".to_string(),
            Self::StatusEvent(code) => format!("Status Event (0xCF{code:02X})"),
            Self::CommandAck(cmd) => format!("ACK: {}", cmd.description()),
            Self::Unknown(bytes) => format!("Unknown ({})", format_hex(bytes)),
        }
    }
}

/// Format bytes as uppercase space-separated hex (e.g., `"84 05"`).
pub fn format_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Parse a hex string such as `"0x8405"`, `"84 05"`, or `"84:05"` into raw bytes.
pub fn parse_hex(input: &str) -> Result<Vec<u8>, ProtocolError> {
    let cleaned: String = input
        .trim()
        .trim_start_matches("0x")
        .trim_start_matches("0X")
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ':' && *c != '-' && *c != '_')
        .collect();

    if cleaned.is_empty() {
        return Err(ProtocolError::EmptyHex);
    }
    if !cleaned.len().is_multiple_of(2) {
        return Err(ProtocolError::OddHexLength(cleaned.len()));
    }

    let mut out = Vec::with_capacity(cleaned.len() / 2);
    for i in (0..cleaned.len()).step_by(2) {
        let pair = &cleaned[i..i + 2];
        let byte =
            u8::from_str_radix(pair, 16).map_err(|_| ProtocolError::InvalidHex(pair.to_string()))?;
        out.push(byte);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_all_known_commands() {
        assert_eq!(Z407Command::BassUp.encode(), vec![0x80, 0x00]);
        assert_eq!(Z407Command::BassDown.encode(), vec![0x80, 0x01]);
        assert_eq!(Z407Command::VolumeUp.encode(), vec![0x80, 0x02]);
        assert_eq!(Z407Command::VolumeDown.encode(), vec![0x80, 0x03]);
        assert_eq!(Z407Command::PlayPause.encode(), vec![0x80, 0x04]);
        assert_eq!(Z407Command::NextTrack.encode(), vec![0x80, 0x05]);
        assert_eq!(Z407Command::PreviousTrack.encode(), vec![0x80, 0x06]);
        assert_eq!(Z407Command::InputBluetooth.encode(), vec![0x81, 0x01]);
        assert_eq!(Z407Command::InputAux.encode(), vec![0x81, 0x02]);
        assert_eq!(Z407Command::InputUsb.encode(), vec![0x81, 0x03]);
        assert_eq!(Z407Command::BluetoothPairing.encode(), vec![0x82, 0x00]);
        assert_eq!(Z407Command::FactoryReset.encode(), vec![0x83, 0x00]);
        assert_eq!(Z407Command::HandshakeInit.encode(), vec![0x84, 0x05]);
        assert_eq!(Z407Command::HandshakeAck.encode(), vec![0x84, 0x00]);
    }

    #[test]
    fn decodes_handshake_and_command_acks() {
        assert_eq!(
            Z407Response::decode(&[0xD4, 0x05, 0x01]),
            Z407Response::HandshakeInitAck
        );
        assert_eq!(
            Z407Response::decode(&[0xD4, 0x00, 0x01]),
            Z407Response::HandshakeComplete
        );
        assert_eq!(
            Z407Response::decode(&[0xD4, 0x00, 0x03]),
            Z407Response::ConnectedNotice
        );
        assert_eq!(
            Z407Response::decode(&[0xD4, 0x00, 0x02]),
            Z407Response::HandshakeStatus(0x02)
        );
        assert_eq!(
            Z407Response::decode(&[0xC0, 0x02]),
            Z407Response::CommandAck(Z407Command::VolumeUp)
        );
        assert_eq!(
            Z407Response::decode(&[0xC0, 0x03]),
            Z407Response::CommandAck(Z407Command::VolumeDown)
        );
        assert_eq!(
            Z407Response::decode(&[0xC1, 0x01]),
            Z407Response::CommandAck(Z407Command::InputBluetooth)
        );
        assert_eq!(
            Z407Response::decode(&[0xDE, 0xAD]),
            Z407Response::Unknown(vec![0xDE, 0xAD])
        );
    }

    #[test]
    fn parses_and_formats_hex() {
        assert_eq!(parse_hex("0x8405").unwrap(), vec![0x84, 0x05]);
        assert_eq!(parse_hex("84 00").unwrap(), vec![0x84, 0x00]);
        assert_eq!(parse_hex("d4:05:01").unwrap(), vec![0xD4, 0x05, 0x01]);
        assert_eq!(format_hex(&[0xD4, 0x05, 0x01]), "D4 05 01");
        assert!(matches!(parse_hex("   "), Err(ProtocolError::EmptyHex)));
        assert!(matches!(parse_hex("840"), Err(ProtocolError::OddHexLength(3))));
        assert!(matches!(parse_hex("ZZ"), Err(ProtocolError::InvalidHex(_))));
    }
}
