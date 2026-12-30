<div align="center">

<img src="assets/app-logo.png" alt="Z407 Remote Logo" width="136" />

# Z407 Remote

Open-source **Rust + Tauri v2** BLE remote controller for **Z407** Bluetooth speakers on **Windows Desktop (`.exe`)** and **Android (`.apk`)** — control volume, bass, playback, audio inputs, Bluetooth pairing mode, and factory reset over BLE **without the physical wireless dial**.

> *Independent open-source remote for Z407 speakers. Not affiliated with or endorsed by any hardware or OS brand.*

Licensed under the [MIT License](LICENSE) — Copyright © 2026 **YayanOG**.

</div>

## Download

Pre-built binaries for **Windows (x64)** and **Android (ARM64, signed APK)** along with `SHA256SUMS.txt` are available on the [Releases page](https://github.com/YayanOG/logi-z407-rs/releases/latest).

---

## Features

- **Cross-Platform Native Binaries**
  - **Windows Desktop:** Built with `btleplug` + `tokio`, includes **System Tray** quick actions and **global hotkeys** (`Ctrl+Alt+Up/Down` for Volume, `Ctrl+Alt+Right/Left` for Bass).
  - **Android (API 26+, tested on Android 15):** Built with `tauri-plugin-blec`, requests Android 12+ `BLUETOOTH_SCAN` (`neverForLocation`) and `BLUETOOTH_CONNECT` runtime permissions, stops active scanning before connect, and includes a **4-attempt GATT 133 retry loop** with exponential backoff.
- **Serialized ACK-Paced BLE Queue:** Sends one command at a time, awaits the speaker's hardware ACK (`0xC0..` / `0xC1..` with a 150 ms safety timeout), coalesces rapid input switches, and immediately drops stale opposite-direction queued steps on reversal (e.g., Up -> Down) to prevent GATT congestion and disconnects.
- **Multi-Device Auto-Release Handoff (Default ON):** Because the Z407 allows only 1 active BLE controller slot at a time, the app automatically releases the slot after **6 seconds of inactivity** and immediately when backgrounded or minimized (Android `onPause` / WebView `visibilitychange` / Windows minimize-to-tray). Tapping any control triggers **instant connect-on-demand** with direct reconnect to the last speaker (scan fallback). Includes an **Auto-Release Multi-Device** toggle and a manual **Release Slot Now** button.
- **Honest Tactile Rotary Dial:** Endless rotary pointer drag, flanking hold-to-step `−` / `+` buttons with Android haptic feedback (`VIBRATE`), directional CW/CCW arc pulses, and live burst step counters (`+1`, `-2`) — no fake 0–100 percentage drift that the Z407 hardware cannot report.
- **Dual Design Systems (Locally Bundled SIL OFL Fonts):** Persisted across restarts on Windows and Android with zero runtime CDN calls (`Doto`, `DM Sans`, `Inter`, and `Space Mono` bundled locally in `src/assets/fonts/`):
  - **Dot Matrix (`DOT`, default):** Pure OLED `#000000`, matte `#121214` / `#1A1A1C` surfaces, zero shadows/gradients/glow, `Doto` dot-matrix display typography, `Space Mono` labels, pill/circular geometry, dot-grid dial face with radial dot ticks, and Signal Red (`#D71921`) strictly reserved for genuine active states.
  - **Graphite Pro (`PRO`):** Dark matte hardware console in `#181A1B` / `#222426` / `#2A2D31` with subtle neutral structural borders (`#35393C`), `DM Sans` geometric typography, a sculpted multi-layer rotary puck dial, high-contrast white Play/Pause button, unified bottom input dock, green active status dot (`#00E676`), and surgical `#00B8FC` electric blue telemetry accents.
- **Zero-Scroll Native Layout & Clean Settings Drawer:** Single-screen vertical rhythm with Android safe-area insets and a slim non-blocking toast pill below the header (never covering playback or input controls). Top-level drawer holds **Appearance**, **Multi-Device Handoff**, **Speaker & Pairing** (`0x8200`); **Factory Reset (`0x8300`)** and the **Raw TX / RX BLE Console** are tucked inside a collapsed **Advanced & Diagnostics** accordion.
- **Smart Discovery:** Matches the Z407 by GATT Service UUID (`0xFDC2`), manufacturer ID (`0x01DA`), or advertised name — essential because Z407 hardware often advertises `name=None` over BLE.

---

## Z407 BLE Protocol Reference

| Role | UUID | Verified Properties |
| :--- | :--- | :--- |
| **Control Service** | `0000fdc2-0000-1000-8000-00805f9b34fb` | Advertised alongside `0xFFC0`, mfg `0x01DA` |
| **Command (Write)** | `c2e758b9-0e78-41e0-b0cb-98a593193fc5` | `WRITE`, `WRITE_WITHOUT_RESPONSE` (`WithResponse` verified on Windows & Android) |
| **Response (Notify)** | `b84ac9c6-29c5-46d4-bba1-9d534784330f` | `READ`, `NOTIFY`, `EXTENDED_PROPERTIES` |

### Handshake Sequence
1. Connect to the peripheral and discover GATT services.
2. Subscribe to `RESPONSE_CHAR_UUID` (await CCCD write completion).
3. Send `0x8405` (Handshake Init) → expect `0xD40501`.
4. Send `0x8400` (Handshake Ack) → speaker may emit `0xCF0B` followed by `0xD40001`, `0xD40002`, or `0xD40003` depending on active input/state. All three transition the state machine to `Ready`.

### Commands & Verified Responses

| Action | Command (TX) | Response (RX) |
| :--- | :--- | :--- |
| Bass Up | `0x8000` | `0xC000` |
| Bass Down | `0x8001` | `0xC001` |
| Volume Up | `0x8002` | `0xC002` |
| Volume Down | `0x8003` | `0xC003` |
| Play / Pause | `0x8004` | `0xC004` |
| Next Track | `0x8005` | `0xC005` |
| Previous Track | `0x8006` | `0xC006` |
| Input: Bluetooth | `0x8101` | `0xC101` (may emit `0xCF04`) |
| Input: AUX (3.5mm) | `0x8102` | `0xC102` |
| Input: USB | `0x8103` | `0xC103` |
| Bluetooth Pairing Mode | `0x8200` | `0xC200` |
| Factory Reset | `0x8300` | `0xC300` |

> **Note:** Volume and bass commands are relative increments/decrements — the Z407 hardware does not report an absolute numeric level over BLE.

---

## Architecture

```text
logi-z407-rs/
├── crates/
│   ├── z407-core/      # Pure, platform-agnostic protocol codec, state machine & ring-buffer log
│   └── z407-probe/     # CLI hardware probe (scan, test, pair, factory-reset, send <HEX>)
├── src-tauri/          # Tauri v2 backend (desktop btleplug + tray/hotkeys, Android blec)
└── src/                # Responsive dark-mode TypeScript + Vite UI (desktop & mobile touch)
```

---

## Hardware Verification & Classic BT A2DP Findings

Verified live against real **Z407** hardware using a **Windows 11 laptop** and a **Samsung Galaxy S21+ (Android 15)** (all device identifiers anonymized as `XX:XX:XX:XX:XX:XX`):

1. **BLE Discovery Quirk:** When active, the Z407 advertised `name=None` with service UUIDs `[0000ffc0-..., 0000fdc2-...]` and manufacturer data ID `0x01DA`. Name-only BLE filters miss the speaker.
2. **Handshake Variation:** Depending on active input/state, the Z407 responds to `84 00` with `D4 00 01`, `D4 00 02` (observed live on AUX), or `D4 00 03` after `CF 0B`. Accepting all `0xD400xx` completion codes makes both platforms rock-solid.
3. **A2DP Pairing Resolution (No Factory Reset Needed):** Before sending `0x8200`, the Z407 was invisible to Classic Bluetooth discovery. Sending `0x8101` (`C1 01` + `CF 04`) followed by `0x8200` (`C2 00`) immediately made the `Z407` speaker (class `0x240404`) discoverable on the Samsung Galaxy S21+. Pairing succeeded cleanly (`BOND_BONDED`, `hciReason: 0`) with **A2DP AudioSink (`Connected`)** and **AVRCP (`0x110e`)** active.
4. **Live Android Control Verified:** The release APK connected on the first attempt with zero GATT 133 errors, completed the BLE handshake, and received hardware ACKs for live commands (`80 02 -> C0 02`, `80 03 -> C0 03`).
5. **Single BLE Slot:** Only one BLE controller can hold the Z407 link at a time. Disconnect or close one app (or remove batteries from a physical dial) before connecting from another host.

---

## Build Instructions

### Prerequisites
- Rust (stable) + Cargo
- Node.js & npm
- Android builds: JDK 21, Android SDK (`platform-tools`, `build-tools`, `platforms`), NDK `27.x`, and Rust target `aarch64-linux-android`

### Install Frontend Dependencies & Check
```sh
npm install
npm run typecheck
npm run build
```

### Run CLI Probe (Optional)
```sh
cargo run -p z407-probe -- scan
cargo run -p z407-probe -- test
cargo run -p z407-probe -- pair
```

### Build Windows Desktop (`.exe`)
```sh
npx tauri build --no-bundle
```
Output: `target/release/logi-z407-rs.exe`

### Build Android APK (`.apk`)
```sh
npx tauri android init --ci
npx tauri android build --apk --target aarch64
```
Output: `src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release-unsigned.apk` (sign with your own keystore or `apksigner` before installing via `adb install -r`).

### Tests & Lint
```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

---

## Support / Donations

**Z407 Remote** is 100% free and open-source. If this app saved you from buying a replacement wireless dial or made your setup more enjoyable, optional cryptocurrency tips are greatly appreciated:

| Cryptocurrency | Network | Address |
| :--- | :--- | :--- |
| **Bitcoin (BTC)** | Bitcoin (Native SegWit) | `bc1qvczqecmg2mp004nhu7ama06l8sjfgh5rxckqwf` |
| **Ethereum (ETH)** | ERC-20 | `0x516D53F67b52e2496BBE3fAAE27cc35CE67987E0` |
| **Tether (USDT)** | ERC-20 | `0x516D53F67b52e2496BBE3fAAE27cc35CE67987E0` |
| **USD Coin (USDC)** | ERC-20 | `0x516D53F67b52e2496BBE3fAAE27cc35CE67987E0` |
| **USD Coin (USDC)** | Solana (SPL only) | `5TjjbUrZSfa24WSQAyDcCkkxfsuEjTrvJS6zyXWvnSZP` |
| **Tether (USDT)** | Solana (SPL only) | `5TjjbUrZSfa24WSQAyDcCkkxfsuEjTrvJS6zyXWvnSZP` |

> **Always verify the network before sending.** For **ERC-20** tokens (ETH, USDT, USDC), send only to `0x516D53F67b52e2496BBE3fAAE27cc35CE67987E0` on Ethereum mainnet. For **Solana (SPL only)** tokens (USDC, USDT), send only to `5TjjbUrZSfa24WSQAyDcCkkxfsuEjTrvJS6zyXWvnSZP`.

---

## License

[MIT](LICENSE) © 2026 **YayanOG**

*Independent open-source remote for Z407 speakers. Not affiliated with or endorsed by any hardware or OS brand.*
