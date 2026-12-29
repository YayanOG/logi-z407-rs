import "./styles.css";
import { api } from "./api";
import { DiagnosticConsole } from "./components/console";
import { BoundedDial } from "./components/dial";
import { icons } from "./icons";
import type {
  AudioInput,
  BleDeviceInfo,
  ConnectionState,
  Z407Command,
} from "./types";

type ThemeMode = "logitech" | "nothing";
const THEME_STORAGE_KEY = "z407.theme";

function loadTheme(): ThemeMode {
  try {
    const saved = window.localStorage.getItem(THEME_STORAGE_KEY);
    return saved === "nothing" ? "nothing" : "logitech";
  } catch {
    return "logitech";
  }
}

function saveTheme(theme: ThemeMode): void {
  try {
    window.localStorage.setItem(THEME_STORAGE_KEY, theme);
  } catch {
    // Ignore restricted storage
  }
}

let currentTheme: ThemeMode = loadTheme();
document.documentElement.dataset.theme = currentTheme;

const root = document.querySelector<HTMLDivElement>("#app")!;

// Toast notification
let toastTimer: number | undefined;
const toast = document.createElement("div");
toast.className = "toast";
toast.setAttribute("role", "status");
toast.setAttribute("aria-live", "polite");

function showToast(msg: string): void {
  toast.textContent = msg;
  toast.classList.add("visible");
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => toast.classList.remove("visible"), 2400);
}

async function runCommand(cmd: Z407Command, okLabel?: string): Promise<void> {
  try {
    await api.sendCommand(cmd);
    if (okLabel) showToast(okLabel);
  } catch (err) {
    showToast(String(err));
  }
}

// Connection state tracking
let latestConnState: ConnectionState = { state: "disconnected" };

// Row 1: Minimal Clean Header
const header = document.createElement("header");
header.className = "app-header";

const wordmark = document.createElement("h1");
wordmark.className = "wordmark";
wordmark.textContent = "Z407";

const headerActions = document.createElement("div");
headerActions.className = "header-actions";

const statusPill = document.createElement("button");
statusPill.type = "button";
statusPill.className = "status-pill";
statusPill.setAttribute("aria-label", "Connect or disconnect speaker");
const statusDot = document.createElement("span");
statusDot.className = "status-dot";
const statusLabel = document.createElement("span");
statusLabel.textContent = "Offline";
statusPill.append(statusDot, statusLabel);

const themeToggleBtn = document.createElement("button");
themeToggleBtn.type = "button";
themeToggleBtn.className = "theme-toggle";
themeToggleBtn.setAttribute("aria-label", "Switch theme");

const settingsBtn = document.createElement("button");
settingsBtn.type = "button";
settingsBtn.className = "icon-btn";
settingsBtn.setAttribute("aria-label", "Settings and diagnostics");
settingsBtn.setAttribute("aria-expanded", "false");
settingsBtn.setAttribute("aria-controls", "settings-drawer");
settingsBtn.append(icons.settings(20));

headerActions.append(statusPill, themeToggleBtn, settingsBtn);
header.append(wordmark, headerActions);

// Theme sync helpers (header toggle + drawer segmented control)
const themeLogiBtn = document.createElement("button");
const themeNothingBtn = document.createElement("button");

function applyTheme(theme: ThemeMode): void {
  currentTheme = theme;
  document.documentElement.dataset.theme = theme;
  saveTheme(theme);

  themeToggleBtn.textContent = theme === "nothing" ? "NTHG" : "LOGI";
  themeToggleBtn.title =
    theme === "nothing" ? "Switch to Logitech theme" : "Switch to Nothing theme";

  const isNothing = theme === "nothing";
  themeLogiBtn.classList.toggle("active", !isNothing);
  themeLogiBtn.setAttribute("aria-pressed", String(!isNothing));
  themeNothingBtn.classList.toggle("active", isNothing);
  themeNothingBtn.setAttribute("aria-pressed", String(isNothing));
}

themeToggleBtn.addEventListener("click", () => {
  applyTheme(currentTheme === "logitech" ? "nothing" : "logitech");
});

statusPill.addEventListener("click", async () => {
  if (latestConnState.state === "ready") {
    await api.disconnectDevice();
    showToast("Disconnected");
    return;
  }
  if (
    latestConnState.state === "disconnected" ||
    latestConnState.state === "error"
  ) {
    try {
      await api.autoConnect();
      deviceList.replaceChildren();
      showToast("Connected");
    } catch (err) {
      showToast(String(err));
    }
  }
});

// Row 2: Bounded 0-100 Dial
const dial = new BoundedDial({
  onStep: (mode, dir) => {
    const cmd: Z407Command =
      mode === "volume"
        ? { type: dir === "up" ? "volume_up" : "volume_down" }
        : { type: dir === "up" ? "bass_up" : "bass_down" };
    void runCommand(cmd);
  },
  onModeChange: () => {},
});

// Row 3: Icon-first Playback Controls
const transportRow = document.createElement("section");
transportRow.className = "transport-row";
transportRow.setAttribute("aria-label", "Playback controls");

const prevBtn = document.createElement("button");
prevBtn.type = "button";
prevBtn.className = "transport-btn";
prevBtn.setAttribute("aria-label", "Previous track");
prevBtn.append(icons.prev(22));
prevBtn.addEventListener("click", () => void runCommand({ type: "previous_track" }));

const playPauseBtn = document.createElement("button");
playPauseBtn.type = "button";
playPauseBtn.className = "transport-btn transport-primary";
playPauseBtn.setAttribute("aria-label", "Play or pause");
playPauseBtn.append(icons.playPause(24));
playPauseBtn.addEventListener("click", () => void runCommand({ type: "play_pause" }));

const nextBtn = document.createElement("button");
nextBtn.type = "button";
nextBtn.className = "transport-btn";
nextBtn.setAttribute("aria-label", "Next track");
nextBtn.append(icons.next(22));
nextBtn.addEventListener("click", () => void runCommand({ type: "next_track" }));

transportRow.append(prevBtn, playPauseBtn, nextBtn);

// Row 4: Audio Input Switcher
const inputSwitcher = document.createElement("section");
inputSwitcher.className = "input-switcher";
inputSwitcher.setAttribute("aria-label", "Audio input");

const inputBtns = new Map<AudioInput, HTMLButtonElement>();
function setActiveInput(input: AudioInput | null): void {
  for (const [key, btn] of inputBtns.entries()) {
    const active = key === input;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-pressed", String(active));
  }
}

const inputSpecs: {
  key: AudioInput;
  label: string;
  cmdType: "input_bluetooth" | "input_aux" | "input_usb";
  icon: () => SVGSVGElement;
}[] = [
  { key: "bluetooth", label: "BT", cmdType: "input_bluetooth", icon: () => icons.bluetooth(15) },
  { key: "aux", label: "AUX", cmdType: "input_aux", icon: () => icons.aux(15) },
  { key: "usb", label: "USB", cmdType: "input_usb", icon: () => icons.usb(15) },
];

for (const spec of inputSpecs) {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "input-btn";
  b.setAttribute("aria-pressed", "false");
  b.setAttribute("aria-label", spec.key === "bluetooth" ? "Bluetooth input" : `${spec.label} input`);
  const span = document.createElement("span");
  span.textContent = spec.label;
  b.append(spec.icon(), span);
  b.addEventListener("click", async () => {
    await runCommand({ type: spec.cmdType }, `Input: ${spec.key === "bluetooth" ? "Bluetooth" : spec.label}`);
    setActiveInput(spec.key);
  });
  inputBtns.set(spec.key, b);
  inputSwitcher.append(b);
}

// Settings & Diagnostics Slide-Over Drawer (native <dialog>)
const settingsDrawer = document.createElement("dialog");
settingsDrawer.id = "settings-drawer";
settingsDrawer.className = "settings-drawer";
settingsDrawer.setAttribute("aria-labelledby", "settings-title");

const drawerSheet = document.createElement("div");
drawerSheet.className = "drawer-sheet";

const drawerHeader = document.createElement("div");
drawerHeader.className = "drawer-header";

const drawerTitle = document.createElement("h2");
drawerTitle.id = "settings-title";
drawerTitle.className = "drawer-title";
drawerTitle.textContent = "Settings & Diagnostics";

const closeDrawerBtn = document.createElement("button");
closeDrawerBtn.type = "button";
closeDrawerBtn.className = "icon-btn";
closeDrawerBtn.setAttribute("aria-label", "Close settings");
closeDrawerBtn.autofocus = true;
closeDrawerBtn.append(icons.close(20));

drawerHeader.append(drawerTitle, closeDrawerBtn);

// Drawer Section 1: Theme
const themeSection = document.createElement("section");
themeSection.className = "drawer-section";
const themeLabel = document.createElement("h3");
themeLabel.className = "drawer-label";
themeLabel.textContent = "Appearance";
const themeSeg = document.createElement("div");
themeSeg.className = "drawer-segmented";

themeLogiBtn.type = "button";
themeLogiBtn.className = "drawer-seg-btn";
themeLogiBtn.textContent = "Logitech";
themeLogiBtn.addEventListener("click", () => applyTheme("logitech"));

themeNothingBtn.type = "button";
themeNothingBtn.className = "drawer-seg-btn";
themeNothingBtn.textContent = "Nothing";
themeNothingBtn.addEventListener("click", () => applyTheme("nothing"));

themeSeg.append(themeLogiBtn, themeNothingBtn);
themeSection.append(themeLabel, themeSeg);

// Drawer Section 2: Connection & Scanner
const connSection = document.createElement("section");
connSection.className = "drawer-section";
const connLabel = document.createElement("h3");
connLabel.className = "drawer-label";
connLabel.textContent = "Connection & Scanner";

const connActions = document.createElement("div");
connActions.className = "conn-actions";

const autoBtn = document.createElement("button");
autoBtn.type = "button";
autoBtn.className = "btn btn-accent";
autoBtn.textContent = "Auto-Connect";

const scanBtn = document.createElement("button");
scanBtn.type = "button";
scanBtn.className = "btn";
scanBtn.textContent = "Scan";

const disconnectBtn = document.createElement("button");
disconnectBtn.type = "button";
disconnectBtn.className = "btn";
disconnectBtn.textContent = "Disconnect";

connActions.append(autoBtn, scanBtn, disconnectBtn);

const deviceList = document.createElement("div");
deviceList.className = "device-list";

connSection.append(connLabel, connActions, deviceList);

// Drawer Section 3: Maintenance
const maintSection = document.createElement("section");
maintSection.className = "drawer-section";
const maintLabel = document.createElement("h3");
maintLabel.className = "drawer-label";
maintLabel.textContent = "Speaker Maintenance";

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
maintSection.append(maintLabel, maintRow);

// Drawer Section 4: Diagnostic Console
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

// Drawer Footer
const drawerFooter = document.createElement("footer");
drawerFooter.className = "drawer-footer";
drawerFooter.textContent = "Logi Z407 Control v1.1.0 • MIT License • YayanOG";

drawerSheet.append(
  drawerHeader,
  themeSection,
  connSection,
  maintSection,
  consolePanel.element,
  drawerFooter
);
settingsDrawer.append(drawerSheet);

function openSettingsDrawer(): void {
  settingsDrawer.showModal();
  settingsBtn.setAttribute("aria-expanded", "true");
}

function closeSettingsDrawer(): void {
  settingsDrawer.close();
}

settingsBtn.addEventListener("click", openSettingsDrawer);
closeDrawerBtn.addEventListener("click", closeSettingsDrawer);
settingsDrawer.addEventListener("close", () => {
  settingsBtn.setAttribute("aria-expanded", "false");
});
settingsDrawer.addEventListener("click", (e) => {
  if (!drawerSheet.contains(e.target as Node)) {
    closeSettingsDrawer();
  }
});

// Native <dialog> Confirmation Modal for Factory Reset (0x8300)
const resetDialog = document.createElement("dialog");
resetDialog.className = "reset-dialog";
resetDialog.setAttribute("aria-labelledby", "reset-dialog-title");

const dlgTitle = document.createElement("h3");
dlgTitle.id = "reset-dialog-title";
dlgTitle.textContent = "Confirm Factory Reset";
const dlgBody = document.createElement("p");
dlgBody.textContent =
  "This sends 0x8300 to the Logitech Z407, erasing all stored Bluetooth pairings and restoring default audio levels.";
const dlgActions = document.createElement("div");
dlgActions.className = "dialog-actions";

const cancelBtn = document.createElement("button");
cancelBtn.type = "button";
cancelBtn.className = "btn";
cancelBtn.textContent = "Cancel";
cancelBtn.autofocus = true;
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

resetDialog.addEventListener("click", (e) => {
  if (e.target === resetDialog) {
    resetDialog.close();
  }
});

resetBtn.addEventListener("click", () => resetDialog.showModal());

// Connection rendering
function renderState(s: ConnectionState): void {
  latestConnState = s;
  statusPill.classList.remove("is-ready", "is-busy", "is-error");
  switch (s.state) {
    case "disconnected":
      statusLabel.textContent = "Offline";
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
    case "handshaking_step1":
    case "handshaking_step2":
      statusLabel.textContent = "Syncing";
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
        showToast("Connected");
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
    showToast("Connected to Z407");
  } catch (err) {
    showToast(String(err));
  }
});

scanBtn.addEventListener("click", async () => {
  try {
    const found = await api.scanDevices();
    renderDevices(found);
    if (found.length === 0) {
      showToast("No Z407 (0xFDC2) found");
    }
  } catch (err) {
    showToast(String(err));
  }
});

disconnectBtn.addEventListener("click", async () => {
  await api.disconnectDevice();
  showToast("Disconnected");
});

// Assemble single-screen zero-scroll shell
const shell = document.createElement("main");
shell.className = "app-shell";
shell.append(header, dial.element, transportRow, inputSwitcher);

root.append(shell, settingsDrawer, resetDialog, toast);
applyTheme(currentTheme);

async function bootstrap(): Promise<void> {
  await api.onState(renderState);
  await api.onFrame((frame) => consolePanel.pushFrame(frame));
  await api.onDevices(renderDevices);

  const [status, logs] = await Promise.all([
    api.getStatus(),
    api.getDiagnosticLog(),
  ]);
  renderState(status.state);
  if (
    status.last_input === "bluetooth" ||
    status.last_input === "aux" ||
    status.last_input === "usb"
  ) {
    setActiveInput(status.last_input);
  }
  consolePanel.setFrames(logs);
}

void bootstrap();
