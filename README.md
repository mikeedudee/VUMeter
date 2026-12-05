# VUMeter

<img width="880" height="362" alt="VUMeter" src="https://github.com/user-attachments/assets/53f3e175-b06f-4169-8783-f6d048aeaf0b" />

A native Rust and Win32 stereo VU, PPM, and LUFS audio meter engineered for ultra-low system overhead. Built without external frameworks, webviews, or runtime DLLs, it runs as a single portable Windows executable consuming **less than 2.6 MB RAM** (at Small meter size) and **~0.3–0.5% active CPU** (**0.0% idle**).

## Inspiration & Design Goal

This project is inspired by the classic Windows **VUMeter** created by **James Chapman**. That original utility proved how indispensable a clean, always-available analog desktop meter can be. My `VUMeter` builds on that foundation from scratch in native Rust—expanding flexibility, metering depth, and modern DSP accuracy while holding memory and CPU consumption as low as possible. No textures or images used; UI is procedurally generated raw code.

It is engineered to serve two workflows equally well:

- **Studio Monitoring & Audio Professionals:** Switchable analog and broadcast scales (`VU`, `Extended Studio`, `DIN 45406`), ITU-R BS.1770 K-weighted LUFS, 4x oversampling True Peak (`dBTP`), Mid/Side routing, Phase Correlation, pre-detector Input Trim, and isolated multi-instance profiles for simultaneous bus monitoring.
- **Everyday Desktop Listeners & Creators:** A quiet, unobtrusive desk meter that tracks Windows playback or microphone levels in real time—helping daily users spot hidden distortion, inter-sample overshoots, Windows `CAudioLimiter` engagement, and digital clipping before damaged audio reaches their DAC, headphones, or speakers.

## Performance & Architecture

| Metric | Specification |
| :--- | :--- |
| **Language & UI Stack** | Pure Rust + Native Win32 API + Custom GDI Surface Rasterization |
| **Memory Footprint** | `< 2.6 MB` RAM at Small size (zero heap allocations in the real-time audio and render loops) |
| **CPU Usage** | `~0.3–0.5%` active playback (DWM-synced dirty-rectangle compositing), `0.0%` when silent or hidden |
| **Audio Engine** | Event-driven WASAPI Loopback & Capture on a Windows MMCSS `Pro Audio` thread |
| **Resilience** | Automatic `500 ms` WASAPI stream recovery across sample-rate switches, DAC reconnects, and exclusive-mode DAW handoffs |
| **Distribution** | Single standalone `.exe` with embedded icon and metadata; zero installers or external asset folders |

## Features

### Scales, Ballistics & Calibration
- **Switchable Scale Ranges:**
  - **Extended Studio (`-40 to +6 dB`)** *(Default)* — Wide dynamic range for modern mixing and desktop monitoring.
  - **Classic VU (`-20 to +3 VU`)** — Traditional vintage analog arc.
  - **Broadcast DIN 45406 (`-50 to +5 dB`)** — Deep noise-floor view for broadcast and voice chains.
- **Meter Physics:** ANSI C16.5 VU (`300 ms` moving-coil physics with authentic overshoot), Broadcast PPM (`10 ms` attack / `450 ms` release), and Fast Peak (`4 ms` attack / `160 ms` release).
- **Detectors & Loudness:** Peak-Matched (pins `0.0 dBFS` to the top stop of the active scale), Direct RMS (`10 ms`), Smoothed RMS (`80 ms` buffer), and ITU-R BS.1770 K-weighted **LUFS Momentary (`400 ms`)** and **LUFS Short-Term (`3.0 s`)**.
- **Selectable 0 Reference:** `-18`, `-14`, `-12`, or `-6 dBFS / LUFS` calibration targets for RMS and LUFS modes.

### Studio DSP & Clip Protection
- **4x Oversampling True Peak (`dBTP`):** Detects inter-sample overs that exceed `0.0 dBFS` during digital-to-analog conversion.
- **DAC-Safe Clip LEDs:** Choose between **DAC-Safe (`-2.0 dBTP` warn / `-0.3 dBFS` latch)** to catch Windows `CAudioLimiter` engagement before audible distortion, or **Standard (`-1.0 / 0.0 dBFS`)**.
- **LED Modes:** Hybrid (`0+` soft glow + sticky clip latch), Redline (sustained `0+` indicator), or Digital Clip (dark until warn/clip).
- **Channel & Gain Tools:** Mid/Side (`M/S`) routing (Left = Mono Center, Right = Stereo Width) and pre-detector software **Input Trim** (`-12 dB` to `+12 dB` in `3 dB` steps) without affecting speaker volume.
- **Visual Readouts:** Peak-Hold Ghost Needle (`1 s` hold), real-time **Phase Correlation Strip** (`-1` to `+1`), and lower-bezel **Numeric Readout** (live dB/LUFS + latched Peak Hold).

### Layouts, Themes & Desktop Ergonomics
- **4 Layouts & Aspect-Locked Sizes:** Horizontal Stereo (`L | R`), Vertical Stack (`L / R`), Single Mono (`L + R`), and Single Dual-Needle (`L & R`), each with Small, Medium, Large, and Extra Large presets.
- **Faceplate Themes & Dimming:** Vintage Ivory, Warm Studio Amber, and Dark Broadcast, paired with `100% / 85% / 70%` opacity and optional **Tungsten Idle Lamp Dimming** after 10 seconds of silence.
- **Overlay & Tray Integration:** Borderless Mode, Always on Top, System Tray icon, Minimize-to-Tray, Tray-Only mode, anti-lockout Click-Through overlay, automatic Windows default-device following, and verified **Start with Windows** registration.
- **Fast Menu Workflow:** FL Studio-style right-click toggles keep Settings open while adjusting live, with standard delayed (~0.9 s) hover tooltips explaining every option.

## Controls & Shortcuts

| Action | Control |
| :--- | :--- |
| **Open Settings Menu** | Click the top-left window icon (or top-left corner in Borderless Mode), or right-click the System Tray icon |
| **Toggle Without Closing Menu** | **Right-click** any option inside Settings (`Left-click` applies and closes) |
| **View Option Help** | Hover your cursor over any menu option for ~1 second |
| **Reset Clip LED & Peak Latches** | Click a glowing Clip LED, click the Numeric Readout, or press **`R`** or **`Space`** while focused |
| **Unlock Click-Through Overlay** | Press **`Ctrl+Alt+V`** (auto-falls back to `Ctrl+Alt+Shift+V` / `Ctrl+Alt+F12`), or use the System Tray menu |
| **Move Borderless Window** | Left-click and drag anywhere on the meter faceplate |

## Multi-Instance Profiles

Run multiple independent meters simultaneously (for example, Master Output alongside a Microphone) with isolated `.ini` settings saved next to the executable:

```powershell
# Default instance (uses vumeter.ini)
.\vumeter_rs.exe

# Isolated microphone instance (uses vumeter_mic.ini)
.\vumeter_rs.exe --profile mic

# Isolated master bus instance (uses vumeter_master.ini)
.\vumeter_rs.exe --profile master
```

You can also launch `master`, `mic`, `aux1`, and `aux2` directly from Settings → **Desktop & Tray → Multi-Instance Profiles**. Each profile enforces its own single-instance kernel mutex (`Local\VUMeterRS_<profile>`), waking the running window instead of opening duplicates.


## Download & Usage
1. Download the latest standalone VUMeter.exe from the [[VUMeter](https://github.com/mikeedudee/VUMeter/releases/tag/v1.0.0)] page.
2. Place it in any dedicated folder (recommended so vumeter.ini stays tidy beside it) and double-click to run.

**Note on Windows SmartScreen**: Because `VUMeter.exe` is an unsigned independent open-source binary, Windows SmartScreen may display an "Unknown publisher" notice on first launch. Click More info → Run anyway, verify the SHA-256 hash listed on the Releases page.
