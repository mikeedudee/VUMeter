# VUMeter (`vumeter_rs`)

A lightweight, native Rust Win32 stereo VU / PPM / LUFS audio meter engineered for ultra-low overhead (~2.4 MB RAM, ~0.3–0.5% active CPU, 0.0% idle). Captures Windows playback (WASAPI Loopback) or microphone/line-in devices directly with zero external DLLs or asset folders.

## Features

- **Switchable Scale Ranges:** Classic VU (`-20 to +3 VU`), Extended Studio (`-40 to +6 dB`, default), and Broadcast DIN 45406 (`-50 to +5 dB`).
- **Ballistics & Detectors:** ANSI C16.5 VU (300 ms moving-coil physics), Broadcast PPM, and Fast Peak paired with Peak-Matched, Direct RMS (10 ms), Smoothed RMS (80 ms), or K-weighted ITU-R BS.1770 LUFS (Momentary 400 ms / Short-Term 3.0 s).
- **Studio DSP:** 4x oversampling True Peak (`dBTP`), Mid/Side (`M/S`) channel routing, software pre-detector Input Trim (`-12 dB` to `+12 dB`), Peak-Hold Ghost Needle, Phase Correlation Strip (`-1` to `+1`), and lower-bezel Numeric Readout.
- **DAC-Safe Clip Protection:** Selectable Clip LED thresholds — **DAC-Safe (`-2.0 / -0.3 dBFS`)** catches Windows `CAudioLimiter` engagement and inter-sample DAC overshoots, alongside **Standard (`-1.0 / 0.0 dBFS`)**.
- **Layouts & Themes:** Horizontal Stereo, Vertical Stack, Single Mono, and Single Dual-Needle rendered in Vintage Ivory, Warm Studio Amber, or Dark Broadcast with optional tungsten Idle Lamp Dimming.
- **Desktop & Multi-Instance Workflow:** System tray integration, Always on Top, opacity presets, Borderless Mode, anti-lockout Click-Through overlay, automatic WASAPI stream recovery, and per-profile single-instance isolation.

## Controls & Shortcuts

| Action | Control |
| :--- | :--- |
| **Open Settings Menu** | Click the top-left window icon (or top-left corner in Borderless Mode), or right-click the System Tray icon |
| **Toggle Setting Without Closing Menu** | **Right-click** any option inside the Settings menu (FL Studio style); **Left-click** applies and closes |
| **Option Usage Help** | Pause cursor over any menu item for ~1 second to show the floating helper tooltip |
| **Reset Clip LED & Peak Latches** | Click a glowing Clip LED, click the Numeric Readout, or press **`R`** / **`Space`** while focused |
| **Unlock Click-Through Overlay** | Press **`Ctrl+Alt+V`** (auto-falls back to `Ctrl+Alt+Shift+V` / `Ctrl+Alt+F12`), or right-click the Tray Icon |
| **Move Borderless Window** | Left-click and drag anywhere on the faceplate |

## Multi-Instance Profiles

Monitor playback and capture buses simultaneously using isolated `.ini` files stored next to the executable:

```powershell
# Default instance (uses vumeter.ini)
.\vumeter_rs.exe

# Isolated microphone instance (uses vumeter_mic.ini)
.\vumeter_rs.exe --profile mic

# Isolated master bus instance (uses vumeter_master.ini)
.\vumeter_rs.exe --profile master