import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  BleDeviceInfo,
  ConnectionState,
  DiagnosticFrame,
  StatusSnapshot,
  Z407Command,
} from "./types";

export const EVENT_STATE = "z407://state";
export const EVENT_STATUS = "z407://status";
export const EVENT_FRAME = "z407://frame";
export const EVENT_DEVICES = "z407://devices";

export const api = {
  scanDevices: () => invoke<BleDeviceInfo[]>("scan_devices"),
  connectDevice: (deviceId: string) =>
    invoke<StatusSnapshot>("connect_device", { deviceId }),
  autoConnect: () => invoke<StatusSnapshot>("auto_connect"),
  disconnectDevice: () => invoke<void>("disconnect_device"),
  setAutoRelease: (enabled: boolean) =>
    invoke<StatusSnapshot>("set_auto_release", { enabled }),
  releaseSlotNow: () => invoke<StatusSnapshot>("release_slot_now"),
  notifyBackground: () => invoke<void>("notify_background"),
  sendCommand: (command: Z407Command) =>
    invoke<void>("send_command", { command }),
  sendRawHex: (hex: string) => invoke<void>("send_raw_hex", { hex }),
  getStatus: () => invoke<StatusSnapshot>("get_status"),
  getDiagnosticLog: () => invoke<DiagnosticFrame[]>("get_diagnostic_log"),
  clearDiagnosticLog: () => invoke<void>("clear_diagnostic_log"),
  requestBlePermissions: () => invoke<boolean>("request_ble_permissions"),

  onState: (cb: (state: ConnectionState) => void): Promise<UnlistenFn> =>
    listen<ConnectionState>(EVENT_STATE, (event) => cb(event.payload)),
  onStatus: (cb: (status: StatusSnapshot) => void): Promise<UnlistenFn> =>
    listen<StatusSnapshot>(EVENT_STATUS, (event) => cb(event.payload)),
  onFrame: (cb: (frame: DiagnosticFrame) => void): Promise<UnlistenFn> =>
    listen<DiagnosticFrame>(EVENT_FRAME, (event) => cb(event.payload)),
  onDevices: (cb: (devices: BleDeviceInfo[]) => void): Promise<UnlistenFn> =>
    listen<BleDeviceInfo[]>(EVENT_DEVICES, (event) => cb(event.payload)),
};
