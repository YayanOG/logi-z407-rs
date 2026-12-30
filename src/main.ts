import "./styles.css";
import { api } from "./api";
import { DiagnosticConsole } from "./components/console";
import { TactileDial } from "./components/dial";
import { icons } from "./icons";
import type {
  AudioInput,
  BleDeviceInfo,
  ConnectionState,
  StatusSnapshot,
  Z407Command,
} from "./types";

type ThemeMode = "dot" | "pro";
const THEME_STORAGE_KEY = "z407.theme";
const AUTO_RELEASE_STORAGE_KEY = "z407.autoRelease";

function loadTheme(): ThemeMode {
  try {
    const saved = window.localStorage.getItem(THEME_STORAGE_KEY);
    if (saved === "nothing") {
      saveTheme("dot");
      return "dot";
    }
    if (saved === "logitech") {
      saveTheme("pro");
      return "pro";
    }
    return saved === "pro" ? "pro" : "dot";
  } catch {
    return "dot";
  }
}

function saveTheme(theme: ThemeMode): void {
  try {
    window.localStorage.setItem(THEME_STORAGE_KEY, theme);
  } catch {
    // Ignore restricted storage
  }
}

function loadAutoReleasePref(): boolean | null {
  try {
    const raw = window.localStorage.getItem(AUTO_RELEASE_STORAGE_KEY);
    if (raw === null) return null;
    return raw === "true";
  } catch {
    return null;
  }
}

function saveAutoReleasePref(enabled: boolean): void {
  try {
    window.localStorage.setItem(AUTO_RELEASE_STORAGE_KEY, String(enabled));
  } catch {
    // Ignore restricted storage
  }
}

let currentTheme: ThemeMode = loadTheme();
document.documentElement.dataset.theme = currentTheme;

const root = document.querySelector<HTMLDivElement>("#app")!;

// Dedicated slim top toast lane (never covers playback or input controls)
let toastTimer: number | undefined;
const toastLane = document.createElement("div");
toastLane.className = "toast-lane";

const toast = document.createElement("div");
toast.className = "toast";
toast.setAttribute("role", "status");
toast.setAttribute("aria-live", "polite");
toastLane.append(toast);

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

// Connection & status tracking
let latestConnState: ConnectionState = { state: "disconnected" };
let slotReleased = false;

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
statusPill.setAttribute("aria-label", "Connect or release speaker slot");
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
settingsBtn.append(icons.settings(19));

headerActions.append(statusPill, themeToggleBtn, settingsBtn);
header.append(wordmark, headerActions);

// Theme sync helpers (header toggle + drawer segmented control)
const themeDotBtn = document.createElement("button");
const themeProBtn = document.createElement("button");

function applyTheme(theme: ThemeMode): void {
  currentTheme = theme;
  document.documentElement.dataset.theme = theme;
  saveTheme(theme);

  themeToggleBtn.textContent = theme === "dot" ? "DOT" : "PRO";
  themeToggleBtn.title =
    theme === "dot"
      ? "Switch to Graphite Pro theme"
      : "Switch to Dot Matrix theme";

  const isDot = theme === "dot";
  themeDotBtn.classList.toggle("active", isDot);
  themeDotBtn.setAttribute("aria-pressed", String(isDot));
  themeProBtn.classList.toggle("active", !isDot);
  themeProBtn.setAttribute("aria-pressed", String(!isDot));
}

themeToggleBtn.addEventListener("click", () => {
  applyTheme(currentTheme === "dot" ? "pro" : "dot");
});

statusPill.addEventListener("click", async () => {
  if (latestConnState.state === "ready") {
    try {
      const snap = await api.releaseSlotNow();
      applyStatusSnapshot(snap);
      showToast("Slot released");
    } catch (err) {
      showToast(String(err));
    }
    return;
  }
  if (
    latestConnState.state === "disconnected" ||
    latestConnState.state === "error"
  ) {
    try {
      const snap = await api.autoConnect();
      applyStatusSnapshot(snap);
      deviceList.replaceChildren();
      showToast("Connected");
    } catch (err) {
      showToast(String(err));
    }
  }
});

// Row 3: Honest Tactile Rotary Dial
const dial = new TactileDial({
  onStep: (mode, dir) => {
    const cmd: Z407Command =
      mode === "volume"
        ? { type: dir === "up" ? "volume_up" : "volume_down" }
        : { type: dir === "up" ? "bass_up" : "bass_down" };
    void runCommand(cmd);
  },
  onModeChange: () => {},
});

// Row 4: Icon-first Playback Controls
const transportRow = document.createElement("section");
transportRow.className = "transport-row";
transportRow.setAttribute("aria-label", "Playback controls");

const prevBtn = document.createElement("button");
prevBtn.type = "button";
prevBtn.className = "transport-btn";
prevBtn.setAttribute("aria-label", "Previous track");
prevBtn.append(icons.prev(21));
prevBtn.addEventListener("click", () =>
  void runCommand({ type: "previous_track" })
);

const playPauseBtn = document.createElement("button");
playPauseBtn.type = "button";
playPauseBtn.className = "transport-btn transport-primary";
playPauseBtn.setAttribute("aria-label", "Play or pause");
playPauseBtn.append(icons.playPause(24));
playPauseBtn.addEventListener("click", () =>
  void runCommand({ type: "play_pause" })
);

const nextBtn = document.createElement("button");
nextBtn.type = "button";
nextBtn.className = "transport-btn";
nextBtn.setAttribute("aria-label", "Next track");
nextBtn.append(icons.next(21));
nextBtn.addEventListener("click", () => void runCommand({ type: "next_track" }));

transportRow.append(prevBtn, playPauseBtn, nextBtn);

// Row 5: Audio Input Switcher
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
  {
    key: "bluetooth",
    label: "BT",
    cmdType: "input_bluetooth",
    icon: () => icons.bluetooth(15),
  },
  {
    key: "aux",
    label: "AUX",
    cmdType: "input_aux",
    icon: () => icons.aux(15),
  },
  {
    key: "usb",
    label: "USB",
    cmdType: "input_usb",
    icon: () => icons.usb(15),
  },
];

for (const spec of inputSpecs) {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "input-btn";
  b.setAttribute("aria-pressed", "false");
  b.setAttribute(
    "aria-label",
    spec.key === "bluetooth" ? "Bluetooth input" : `${spec.label} input`
  );
  const span = document.createElement("span");
  span.textContent = spec.label;
  b.append(spec.icon(), span);
  b.addEventListener("click", async () => {
    await runCommand(
      { type: spec.cmdType },
      `Input: ${spec.key === "bluetooth" ? "Bluetooth" : spec.label}`
    );
    setActiveInput(spec.key);
  });
  inputBtns.set(spec.key, b);
  inputSwitcher.append(b);
}

// ==========================================================================
// Settings Drawer (Native <dialog>, no role="dialog" / aria-modal)
// ==========================================================================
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
drawerTitle.textContent = "Settings";

const closeDrawerBtn = document.createElement("button");
closeDrawerBtn.type = "button";
closeDrawerBtn.className = "icon-btn";
closeDrawerBtn.setAttribute("aria-label", "Close settings");
closeDrawerBtn.autofocus = true;
closeDrawerBtn.append(icons.close(18));

drawerHeader.append(drawerTitle, closeDrawerBtn);

// 1. Appearance
const themeSection = document.createElement("section");
themeSection.className = "drawer-section";
const themeLabel = document.createElement("h3");
themeLabel.className = "drawer-label";
themeLabel.textContent = "Appearance";
const themeSeg = document.createElement("div");
themeSeg.className = "drawer-segmented";

themeDotBtn.type = "button";
themeDotBtn.className = "drawer-seg-btn";
themeDotBtn.textContent = "Dot Matrix";
themeDotBtn.addEventListener("click", () => applyTheme("dot"));

themeProBtn.type = "button";
themeProBtn.className = "drawer-seg-btn";
themeProBtn.textContent = "Graphite Pro";
themeProBtn.addEventListener("click", () => applyTheme("pro"));

themeSeg.append(themeDotBtn, themeProBtn);
themeSection.append(themeLabel, themeSeg);

// 2. Multi-Device Handoff
const handoffSection = document.createElement("section");
handoffSection.className = "drawer-section";
const handoffLabel = document.createElement("h3");
handoffLabel.className = "drawer-label";
handoffLabel.textContent = "Multi-Device Handoff";

const switchRow = document.createElement("label");
switchRow.className = "switch-row";

const switchCopy = document.createElement("div");
switchCopy.className = "switch-copy";
const switchTitle = document.createElement("span");
switchTitle.className = "switch-title";
switchTitle.textContent = "Auto-Release Multi-Device";
const switchSubtitle = document.createElement("span");
switchSubtitle.className = "switch-subtitle";
switchSubtitle.textContent =
  "Releases BLE slot after 6s idle or when backgrounded";
switchCopy.append(switchTitle, switchSubtitle);

const autoReleaseInput = document.createElement("input");
autoReleaseInput.type = "checkbox";
autoReleaseInput.className = "switch-input";
autoReleaseInput.setAttribute("role", "switch");
autoReleaseInput.checked = loadAutoReleasePref() ?? true;

const switchTrack = document.createElement("span");
switchTrack.className = "switch-track";
switchTrack.setAttribute("aria-hidden", "true");

switchRow.append(switchCopy, autoReleaseInput, switchTrack);

const releaseSlotBtn = document.createElement("button");
releaseSlotBtn.type = "button";
releaseSlotBtn.className = "btn";
releaseSlotBtn.textContent = "Release Slot Now";
releaseSlotBtn.disabled = true;

autoReleaseInput.addEventListener("change", async () => {
  const enabled = autoReleaseInput.checked;
  saveAutoReleasePref(enabled);
  try {
    const snap = await api.setAutoRelease(enabled);
    applyStatusSnapshot(snap);
    showToast(enabled ? "Auto-Release ON" : "Auto-Release OFF");
  } catch (err) {
    autoReleaseInput.checked = !enabled;
    saveAutoReleasePref(!enabled);
    showToast(String(err));
  }
});

releaseSlotBtn.addEventListener("click", async () => {
  try {
    const snap = await api.releaseSlotNow();
    applyStatusSnapshot(snap);
    showToast("Slot released");
  } catch (err) {
    showToast(String(err));
  }
});

handoffSection.append(handoffLabel, switchRow, releaseSlotBtn);

// 3. Speaker & Pairing
const connSection = document.createElement("section");
connSection.className = "drawer-section";
const connLabel = document.createElement("h3");
connLabel.className = "drawer-label";
connLabel.textContent = "Speaker & Pairing";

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

connActions.append(autoBtn, scanBtn);

const deviceList = document.createElement("div");
deviceList.className = "device-list";

const pairBtn = document.createElement("button");
pairBtn.type = "button";
pairBtn.className = "btn";
pairBtn.textContent = "Bluetooth Pairing (0x8200)";
pairBtn.addEventListener("click", () =>
  void runCommand(
    { type: "bluetooth_pairing" },
    "Speaker entered Bluetooth Pairing Mode"
  )
);

connSection.append(connLabel, connActions, deviceList, pairBtn);

// 4. Collapsed Advanced & Diagnostics accordion (native <details>, closed by default)
const advancedDetails = document.createElement("details");
advancedDetails.className = "advanced-accordion";

const advancedSummary = document.createElement("summary");
advancedSummary.className = "advanced-summary";
advancedSummary.textContent = "Advanced & Diagnostics";

const advancedBody = document.createElement("div");
advancedBody.className = "advanced-body";

const resetBtn = document.createElement("button");
resetBtn.type = "button";
resetBtn.className = "btn btn-danger";
resetBtn.textContent = "Factory Reset (0x8300)";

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

advancedBody.append(resetBtn, consolePanel.element);
advancedDetails.append(advancedSummary, advancedBody);

// Footer
const drawerFooter = document.createElement("footer");
drawerFooter.className = "drawer-footer";

const drawerFooterMeta = document.createElement("div");
drawerFooterMeta.className = "drawer-footer-meta";
drawerFooterMeta.textContent = "Z407 Remote v1.3.0 • MIT License • YayanOG";

const drawerFooterLegal = document.createElement("div");
drawerFooterLegal.className = "drawer-footer-legal";
drawerFooterLegal.textContent =
  "Independent open-source remote for Z407 speakers. Not affiliated with or endorsed by any hardware or OS brand.";

drawerFooter.append(drawerFooterMeta, drawerFooterLegal);

drawerSheet.append(
  drawerHeader,
  themeSection,
  handoffSection,
  connSection,
  advancedDetails,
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

// Safe outside pointerdown + pointerup light-dismiss
function bindDialogLightDismiss(
  dialog: HTMLDialogElement,
  isOutside: (target: EventTarget | null) => boolean
): void {
  let pressedOutside = false;
  dialog.addEventListener("pointerdown", (e) => {
    pressedOutside = isOutside(e.target);
  });
  dialog.addEventListener("pointerup", (e) => {
    if (pressedOutside && isOutside(e.target)) {
      dialog.close();
    }
    pressedOutside = false;
  });
}

bindDialogLightDismiss(
  settingsDrawer,
  (target) => target === settingsDrawer || (target instanceof Node && !drawerSheet.contains(target))
);

// Native <dialog> Confirmation Modal for Factory Reset (0x8300)
const resetDialog = document.createElement("dialog");
resetDialog.className = "reset-dialog";
resetDialog.setAttribute("aria-labelledby", "reset-dialog-title");

const dlgTitle = document.createElement("h3");
dlgTitle.id = "reset-dialog-title";
dlgTitle.textContent = "Confirm Factory Reset";
const dlgBody = document.createElement("p");
dlgBody.textContent =
  "This sends 0x8300 to the Z407 speaker, erasing all stored Bluetooth pairings and restoring default audio levels.";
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

bindDialogLightDismiss(resetDialog, (target) => target === resetDialog);
resetBtn.addEventListener("click", () => resetDialog.showModal());

// Connection & Status rendering
function renderState(s: ConnectionState): void {
  latestConnState = s;
  statusPill.classList.remove("is-ready", "is-busy", "is-error", "is-standby");
  releaseSlotBtn.disabled = s.state !== "ready";

  switch (s.state) {
    case "disconnected":
      if (slotReleased) {
        statusLabel.textContent = "Standby";
        statusPill.classList.add("is-standby");
      } else {
        statusLabel.textContent = "Offline";
      }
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
      slotReleased = false;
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

function applyStatusSnapshot(status: StatusSnapshot): void {
  slotReleased = status.slot_released;
  autoReleaseInput.checked = status.auto_release;
  const secs = status.auto_release_secs > 0 ? status.auto_release_secs : 6;
  switchSubtitle.textContent = `Releases BLE slot after ${secs}s idle or when backgrounded`;

  renderState(status.state);

  if (
    status.last_input === "bluetooth" ||
    status.last_input === "aux" ||
    status.last_input === "usb"
  ) {
    setActiveInput(status.last_input);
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
        const snap = await api.connectDevice(dev.id);
        applyStatusSnapshot(snap);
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
    const snap = await api.autoConnect();
    applyStatusSnapshot(snap);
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

// Background auto-release hooks (Android / WebView / Desktop)
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "hidden") {
    void api.notifyBackground();
  }
});
window.addEventListener("pagehide", () => {
  void api.notifyBackground();
});
window.addEventListener("z407-native-pause", () => {
  void api.notifyBackground();
});

// Assemble single-screen zero-scroll shell
const shell = document.createElement("main");
shell.className = "app-shell";
shell.append(header, toastLane, dial.element, transportRow, inputSwitcher);

root.append(shell, settingsDrawer, resetDialog);
applyTheme(currentTheme);

async function bootstrap(): Promise<void> {
  await api.onState(renderState);
  await api.onStatus(applyStatusSnapshot);
  await api.onFrame((frame) => consolePanel.pushFrame(frame));
  await api.onDevices(renderDevices);

  const [status, logs] = await Promise.all([
    api.getStatus(),
    api.getDiagnosticLog(),
  ]);

  const savedAutoRelease = loadAutoReleasePref();
  if (savedAutoRelease !== null && savedAutoRelease !== status.auto_release) {
    try {
      const updated = await api.setAutoRelease(savedAutoRelease);
      applyStatusSnapshot(updated);
    } catch {
      applyStatusSnapshot(status);
    }
  } else {
    applyStatusSnapshot(status);
  }

  consolePanel.setFrames(logs);
}

void bootstrap();
