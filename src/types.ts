export type Z407Command =
  | { type: "bass_up" }
  | { type: "bass_down" }
  | { type: "volume_up" }
  | { type: "volume_down" }
  | { type: "play_pause" }
  | { type: "next_track" }
  | { type: "previous_track" }
  | { type: "input_bluetooth" }
  | { type: "input_aux" }
  | { type: "input_usb" }
  | { type: "bluetooth_pairing" }
  | { type: "factory_reset" }
  | { type: "handshake_init" }
  | { type: "handshake_ack" }
  | { type: "raw"; payload: number[] };

export type ConnectionState =
  | { state: "disconnected" }
  | { state: "scanning" }
  | { state: "connecting" }
  | { state: "subscribing" }
  | { state: "handshaking_step1" }
  | { state: "handshaking_step2" }
  | { state: "ready" }
  | { state: "error"; detail: string };

export interface BleDeviceInfo {
  id: string;
  name: string;
  rssi: number | null;
  is_z407: boolean;
}

export interface StatusSnapshot {
  state: ConnectionState;
  connected_device: BleDeviceInfo | null;
  last_device: BleDeviceInfo | null;
  active_mode: string;
  last_input: string | null;
  auto_release: boolean;
  auto_release_secs: number;
  slot_released: boolean;
}

export interface DiagnosticFrame {
  timestamp_ms: number;
  direction: "tx" | "rx" | "system";
  hex: string;
  description: string;
}

export type DialMode = "volume" | "bass";
export type AudioInput = "bluetooth" | "aux" | "usb";
