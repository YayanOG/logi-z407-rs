import "./styles.css";
import { api } from "./api";
import { DiagnosticConsole } from "./components/console";
import { RotaryDial } from "./components/dial";
import type {
  AudioInput,
  BleDeviceInfo,
  ConnectionState,
  Z407Command,
} from "./types";

const root = document.querySelector<HTMLDivElement>("#app")!;

let toastTimer: number | undefined;
const toast = document.createElement("div");
toast.className = "toast";
toast.setAttribute("role", "status");

function showToast(msg: string): void {
  toast.textContent = msg;
  toast.classList.add("visible");
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => toast.classList.remove("visible"), 2600);
}

async function runCommand(cmd: Z407Command, okLabel?: string): Promise<void> {
  try {
    await api.sendCommand(cmd);
    if (okLabel) showToast(okLabel);
  } catch (err) {
    showToast(String(err));
  }
}

// Header & Connection Panel
const header = document.createElement("header");
header.className = "panel header-panel";

const brandRow = document.createElement("div");
brandRow.className = "brand-row";

const brandText = document.createElement("div");
const title = document.createElement("h1");
title.className = "brand-title";
title.textContent = "Logi Z407 Control";
const sub = document.createElement("p");
sub.className = "brand-sub";
sub.textContent = "BLE Service 0xFDC2 • Direct Hardware Remote";
brandText.append(title, sub);

const statusPill = document.createElement("div");
statusPill.className = "status-pill";
const statusDot = document.createElement("span");
statusDot.className = "status-dot";
const statusLabel = document.createElement("span");
statusLabel.textContent = "Disconnected";
statusPill.append(statusDot, statusLabel);
brandRow.append(brandText, statusPill);

const connActions = document.createElement("div");
connActions.className = "conn-actions";

const autoBtn = document.createElement("button");
autoBtn.type = "button";
autoBtn.className = "btn btn-primary";
autoBtn.textContent = "Auto-Connect";

const scanBtn = document.createElement("button");
scanBtn.type = "button";
scanBtn.className = "btn";
scanBtn.textContent = "Scan";

const disconnectBtn = document.createElement("button");
disconnectBtn.type = "button";
disconnectBtn.className = "btn btn-disconnect";
disconnectBtn.textContent = "Disconnect";

connActions.append(autoBtn, scanBtn, disconnectBtn);

const deviceList = document.createElement("div");
deviceList.className = "device-list";
header.append(brandRow, connActions, deviceList);

function renderState(s: ConnectionState): void {
  statusPill.classList.remove("is-ready", "is-busy", "is-error");
  switch (s.state) {
    case "disconnected":
      statusLabel.textContent = "Disconnected";
      break;
    case "scanning":
      statusLabel.textContent = "Scanning";
      statusPill.classList.add("is-busy");
      break;
    case "connecting":
      statusLabel.textContent = "Connecting";
      statusPill.classList.add("is-busy");
      break;
    case "subscribing":
      statusLabel.textContent = "Subscribing";
      statusPill.classList.add("is-busy");
      break;
    case "handshaking_step1":
    case "handshaking_step2":
      statusLabel.textContent = "Handshaking";
      statusPill.classList.add("is-busy");
      break;
    case "ready":
      statusLabel.textContent = "Connected";
      statusPill.classList.add("is-ready");
      break;
    case "error":
      statusLabel.textContent = "Error";
      statusPill.classList.add("is-error");
      showToast(s.detail);
      break;
  }
}

function renderDevices(devices: BleDeviceInfo[]): void {
  deviceList.replaceChildren();
  for (const dev of devices) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "device-item";

    const name = document.createElement("span");
    name.textContent = dev.name;

    const meta = document.createElement("span");
    meta.className = "device-meta";
    meta.textContent = dev.rssi !== null ? `${dev.rssi} dBm` : "Connect";

    btn.append(name, meta);
    btn.addEventListener("click", async () => {
      try {
        await api.connectDevice(dev.id);
        deviceList.replaceChildren();
      } catch (err) {
        showToast(String(err));
      }
    });
    deviceList.append(btn);
  }
}

autoBtn.addEventListener("click", async () => {
  try {
    await api.autoConnect();
    deviceList.replaceChildren();
    showToast("Connected to Logi Z407");
  } catch (err) {
    showToast(String(err));
  }
});

scanBtn.addEventListener("click", async () => {
  try {
    const found = await api.scanDevices();
    renderDevices(found);
    if (found.length === 0) {
      showToast("No Z407 (0xFDC2) found nearby");
    }
  } catch (err) {
    showToast(String(err));
  }
});

disconnectBtn.addEventListener("click", async () => {
  await api.disconnectDevice();
  showToast("Disconnected");
});

// Rotary Dial
const dial = new RotaryDial({
  onStep: (mode, dir) => {
    const cmd: Z407Command =
      mode === "volume"
        ? { type: dir === "up" ? "volume_up" : "volume_down" }
        : { type: dir === "up" ? "bass_up" : "bass_down" };
    void runCommand(cmd);
  },
  onModeChange: () => {},
});

// Media Controls
const mediaPanel = document.createElement("section");
mediaPanel.className = "panel";
const mediaTitle = document.createElement("h2");
mediaTitle.className = "section-title";
mediaTitle.textContent = "Playback";
const mediaRow = document.createElement("div");
mediaRow.className = "media-row";

for (const [label, type] of [
  ["Prev", "previous_track"],
  ["Play / Pause", "play_pause"],
  ["Next", "next_track"],
] as const) {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "btn";
  b.textContent = label;
  b.addEventListener("click", () => void runCommand({ type }));
  mediaRow.append(b);
}
mediaPanel.append(mediaTitle, mediaRow);

// Input Switcher
const inputPanel = document.createElement("section");
inputPanel.className = "panel";
const inputTitle = document.createElement("h2");
inputTitle.className = "section-title";
inputTitle.textContent = "Audio Input";
const inputSeg = document.createElement("div");
inputSeg.className = "segmented-control";

const inputBtns = new Map<AudioInput, HTMLButtonElement>();
function setActiveInput(input: AudioInput | null): void {
  for (const [key, btn] of inputBtns.entries()) {
    btn.classList.toggle("active", key === input);
  }
}

for (const [key, label, cmdType] of [
  ["bluetooth", "Bluetooth", "input_bluetooth"],
  ["aux", "AUX", "input_aux"],
  ["usb", "USB", "input_usb"],
] as const) {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "seg-btn";
  b.textContent = label;
  b.addEventListener("click", async () => {
    await runCommand({ type: cmdType }, `Switched to ${label}`);
    setActiveInput(key);
  });
  inputBtns.set(key, b);
  inputSeg.append(b);
}
inputPanel.append(inputTitle, inputSeg);

// Pairing & Maintenance
const maintPanel = document.createElement("section");
maintPanel.className = "panel";
const maintTitle = document.createElement("h2");
maintTitle.className = "section-title";
maintTitle.textContent = "Pairing & Maintenance";
const maintRow = document.createElement("div");
maintRow.className = "maint-row";

const pairBtn = document.createElement("button");
pairBtn.type = "button";
pairBtn.className = "btn";
pairBtn.textContent = "BT Pairing (0x8200)";
pairBtn.addEventListener("click", () =>
  void runCommand(
    { type: "bluetooth_pairing" },
    "Speaker entered Bluetooth Pairing Mode"
  )
);

const resetBtn = document.createElement("button");
resetBtn.type = "button";
resetBtn.className = "btn btn-danger";
resetBtn.textContent = "Factory Reset";

maintRow.append(pairBtn, resetBtn);
maintPanel.append(maintTitle, maintRow);

// Native <dialog> Confirmation Modal for Factory Reset (0x8300)
const resetDialog = document.createElement("dialog");
resetDialog.className = "reset-dialog";
resetDialog.setAttribute("aria-labelledby", "reset-dialog-title");

const dlgTitle = document.createElement("h3");
dlgTitle.id = "reset-dialog-title";
dlgTitle.textContent = "Confirm Factory Reset";
const dlgBody = document.createElement("p");
dlgBody.textContent =
  "This sends 0x8300 to the Logitech Z407, erasing all stored Bluetooth pairings and restoring default audio levels. You will need to re-pair your devices afterward.";
const dlgActions = document.createElement("div");
dlgActions.className = "dialog-actions";

const cancelBtn = document.createElement("button");
cancelBtn.type = "button";
cancelBtn.className = "btn";
cancelBtn.textContent = "Cancel";
cancelBtn.addEventListener("click", () => resetDialog.close());

const confirmResetBtn = document.createElement("button");
confirmResetBtn.type = "button";
confirmResetBtn.className = "btn btn-danger";
confirmResetBtn.textContent = "Reset Speaker";
confirmResetBtn.addEventListener("click", async () => {
  resetDialog.close();
  await runCommand({ type: "factory_reset" }, "Factory reset sent (0x8300)");
});

dlgActions.append(cancelBtn, confirmResetBtn);
resetDialog.append(dlgTitle, dlgBody, dlgActions);

// Light dismiss when clicking backdrop
resetDialog.addEventListener("click", (e) => {
  if (e.target === resetDialog) {
    resetDialog.close();
  }
});

resetBtn.addEventListener("click", () => resetDialog.showModal());

// Diagnostic Console
const consolePanel = new DiagnosticConsole({
  onSendRaw: async (hex) => {
    try {
      await api.sendRawHex(hex);
    } catch (err) {
      showToast(String(err));
    }
  },
  onClear: () => {
    void api.clearDiagnosticLog();
  },
});

const shell = document.createElement("main");
shell.className = "app-shell";
shell.append(header, dial.element, mediaPanel, inputPanel, maintPanel, consolePanel.element);
root.append(shell, resetDialog, toast);

async function bootstrap(): Promise<void> {
  await api.onState(renderState);
  await api.onFrame((frame) => consolePanel.pushFrame(frame));
  await api.onDevices(renderDevices);

  const [status, logs] = await Promise.all([
    api.getStatus(),
    api.getDiagnosticLog(),
  ]);
  renderState(status.state);
  if (status.last_input === "bluetooth" || status.last_input === "aux" || status.last_input === "usb") {
    setActiveInput(status.last_input);
  }
  consolePanel.setFrames(logs);
}

void bootstrap();
