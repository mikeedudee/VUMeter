use core::fmt::write;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::thread::{Builder, JoinHandle};
use std::time::Duration;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
    DEVICE_STATE_ACTIVE, EDataFlow, IAudioCaptureClient, IAudioClient, IMMDevice,
    IMMDeviceCollection, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eCapture, eConsole,
    eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, STGM_READ,
};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW, SetEvent,
    WaitForSingleObject,
};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::config::{
    DEVICE_ID_CAP, DEVICE_NAME_CAP, MAX_AUDIO_DEVICES, StackWideWriter, WM_APP_AUDIO_WAKE,
};
use crate::dsp::{DspPacketOutput, DspProcessor, ZeroDspOutput};

const AUDIO_THREAD_STACK_BYTES: usize = 64 * 1024;
const EVENT_WATCHDOG_MS:        u32   = 35;
const RECONNECT_WATCHDOG_MS:    u32   = 500;
const SILENCE_PROBE_TICKS:      u32   = 10;
const STREAM_BUFFER_100NS:      i64   = 200_000;
const MAX_PACKETS_PER_WAKE:     u32   = 32;
const SILENCE_SIGNAL_THRESH:    f32   = 0.0005;
const BUFFER_FLAG_SILENT:       u32   = 0x2;

const WAVE_FORMAT_PCM_TAG:        u16 = 0x0001;
const WAVE_FORMAT_IEEE_FLOAT_TAG: u16 = 0x0003;
const WAVE_FORMAT_EXTENSIBLE_TAG: u16 = 0xFFFE;
const SUBFORMAT_PCM_DATA1:        u32 = 0x0000_0001;
const SUBFORMAT_IEEE_FLOAT_DATA1: u32 = 0x0000_0003;

static AUDIO_STOP_FLAG:         AtomicBool  = AtomicBool::new(false);
static AUDIO_UI_WAKE_PENDING:   AtomicBool  = AtomicBool::new(false);
static DSP_FEATURE_FLAGS:       AtomicU32   = AtomicU32::new(0);
static DSP_INPUT_TRIM_BITS:     AtomicU32   = AtomicU32::new(0x3F80_0000);
static AUDIO_LEFT_RMS_BITS:     AtomicU32   = AtomicU32::new(0);
static AUDIO_RIGHT_RMS_BITS:    AtomicU32   = AtomicU32::new(0);
static AUDIO_LEFT_SM_BITS:      AtomicU32   = AtomicU32::new(0);
static AUDIO_RIGHT_SM_BITS:     AtomicU32   = AtomicU32::new(0);
static AUDIO_LEFT_PEAK_BITS:    AtomicU32   = AtomicU32::new(0);
static AUDIO_RIGHT_PEAK_BITS:   AtomicU32   = AtomicU32::new(0);
static AUDIO_LEFT_TP_BITS:      AtomicU32   = AtomicU32::new(0);
static AUDIO_RIGHT_TP_BITS:     AtomicU32   = AtomicU32::new(0);
static AUDIO_LUFS_M_L_BITS:     AtomicU32   = AtomicU32::new(0xC2F0_0000);
static AUDIO_LUFS_M_R_BITS:     AtomicU32   = AtomicU32::new(0xC2F0_0000);
static AUDIO_LUFS_S_L_BITS:     AtomicU32   = AtomicU32::new(0xC2F0_0000);
static AUDIO_LUFS_S_R_BITS:     AtomicU32   = AtomicU32::new(0xC2F0_0000);
static AUDIO_LUFS_ST_M_BITS:    AtomicU32   = AtomicU32::new(0xC2F0_0000);
static AUDIO_LUFS_ST_S_BITS:    AtomicU32   = AtomicU32::new(0xC2F0_0000);
static AUDIO_PHASE_CORR_BITS:   AtomicU32   = AtomicU32::new(0);
static AUDIO_SAMPLE_RATE_HZ:    AtomicU32   = AtomicU32::new(0);
static AUDIO_CHANNEL_COUNT:     AtomicU32   = AtomicU32::new(0);
static AUDIO_TARGET_HWND:       AtomicIsize = AtomicIsize::new(0);

#[derive(Clone, Copy)]
pub struct AudioEndpointInfo {
    pub id_wide:     [u16; DEVICE_ID_CAP],
    pub name_wide:   [u16; DEVICE_NAME_CAP],
    pub is_loopback: bool,
}

#[allow(dead_code)]
#[derive(Clone, Copy)]
pub struct AudioSampleSnapshot {
    pub left_rms_lin:        f32,
    pub right_rms_lin:       f32,
    pub left_smooth_lin:     f32,
    pub right_smooth_lin:    f32,
    pub left_peak_lin:       f32,
    pub right_peak_lin:      f32,
    pub left_true_peak_lin:  f32,
    pub right_true_peak_lin: f32,
    pub lufs_m_l_db:         f32,
    pub lufs_m_r_db:         f32,
    pub lufs_s_l_db:         f32,
    pub lufs_s_r_db:         f32,
    pub lufs_stereo_m_db:    f32,
    pub lufs_stereo_s_db:    f32,
    pub phase_corr:          f32,
}

pub struct EndpointList {
    pub items: [AudioEndpointInfo; MAX_AUDIO_DEVICES],
    pub count: usize,
}

pub struct AudioEngine {
    pub worker:          Option<JoinHandle<()>>,
    pub active_endpoint: Option<AudioEndpointInfo>,
    pub stop_event_raw:  isize,
}

struct StreamFormat {
    channels:    u16,
    bits_sample: u16,
    block_align: u16,
    sample_rate: u32,
    is_float:    bool,
}

struct WorkerLaunchConfig {
    id_wide:        [u16; DEVICE_ID_CAP],
    is_loopback:    bool,
    stop_event_raw: isize,
}

pub fn InitEmptyEndpoint() -> AudioEndpointInfo {
    AudioEndpointInfo {
        id_wide:     [0u16; DEVICE_ID_CAP],
        name_wide:   [0u16; DEVICE_NAME_CAP],
        is_loopback: true,
    }
}

pub fn InitAudioEngine() -> AudioEngine {
    AudioEngine {
        worker:          None,
        active_endpoint: None,
        stop_event_raw:  0,
    }
}

#[allow(dead_code)]
pub fn SetDspFeatureFlags(flags: u32) {
    DSP_FEATURE_FLAGS.store(flags, Ordering::Release);
}

#[allow(dead_code)]
pub fn GetDspFeatureFlags() -> u32 {
    DSP_FEATURE_FLAGS.load(Ordering::Acquire)
}

#[allow(dead_code)]
pub fn SetInputTrimLinear(gain_lin: f32) {
    let clamped: f32 = gain_lin.clamp(0.1, 8.0);
    DSP_INPUT_TRIM_BITS.store(clamped.to_bits(), Ordering::Release);
}

#[allow(dead_code)]
pub fn GetInputTrimLinear() -> f32 {
    f32::from_bits(DSP_INPUT_TRIM_BITS.load(Ordering::Acquire))
}

pub fn WideBuffersEqual(a: &[u16], b: &[u16]) -> bool {
    let limit: usize = a.len().min(b.len());
    for idx in 0..limit {
        if a[idx] != b[idx] {
            return false;
        }
        if a[idx] == 0 {
            return true;
        }
    }
    true
}

fn CopyPwstrToFixed(src: PWSTR, dst: &mut [u16]) {
    if dst.is_empty() {
        return;
    }

    let mut idx:   usize = 0;
    let     limit: usize = dst.len() - 1;
    if !src.0.is_null() {
        while idx < limit {
            let ch: u16 = unsafe { *src.0.add(idx) };
            if ch == 0 {
                break;
            }
            dst[idx] = ch;
            idx += 1;
        }
    }
    dst[idx] = 0;
}

fn ReadDeviceInfo(device: &IMMDevice, is_loopback: bool) -> Option<AudioEndpointInfo> {
    let mut info: AudioEndpointInfo = InitEmptyEndpoint();
    info.is_loopback = is_loopback;

    let id_pwstr: PWSTR = unsafe { device.GetId().ok()? };
    CopyPwstrToFixed(id_pwstr, &mut info.id_wide);
    unsafe { CoTaskMemFree(Some(id_pwstr.0.cast())) };

    if let Ok(store) = unsafe { device.OpenPropertyStore(STGM_READ) } {
        let store_ref: &IPropertyStore = &store;
        if let Ok(prop) = unsafe { store_ref.GetValue(&PKEY_Device_FriendlyName) } {
            let mut writer: StackWideWriter = StackWideWriter::New(&mut info.name_wide);
            let _                           = write(&mut writer, format_args!("{}", prop));
        }
    }

    if info.name_wide[0] == 0 {
        let mut writer: StackWideWriter = StackWideWriter::New(&mut info.name_wide);
        let _                           = write(&mut writer, format_args!("Audio Device"));
    }

    Some(info)
}

pub fn EnumerateEndpoints(is_playback: bool) -> EndpointList {
    let mut list: EndpointList = EndpointList {
        items: [InitEmptyEndpoint(); MAX_AUDIO_DEVICES],
        count: 0,
    };

    let flow:       EDataFlow           = if is_playback { eRender } else { eCapture };
    let enumerator: IMMDeviceEnumerator = match unsafe {
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
    } {
        Ok(e)  => e,
        Err(_) => return list,
    };

    let collection: IMMDeviceCollection = match unsafe {
        enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)
    } {
        Ok(c)  => c,
        Err(_) => return list,
    };

    let raw_count: u32   = unsafe { collection.GetCount().unwrap_or(0) };
    let limit:     usize = (raw_count as usize).min(MAX_AUDIO_DEVICES);

    for idx in 0..limit {
        if let Ok(device) = unsafe { collection.Item(idx as u32) } {
            if let Some(info) = ReadDeviceInfo(&device, is_playback) {
                list.items[list.count] = info;
                list.count += 1;
            }
        }
    }

    list
}

pub fn FindActiveEndpointById(id_wide: &[u16], is_loopback: bool) -> Option<AudioEndpointInfo> {
    if id_wide.is_empty() || id_wide[0] == 0 {
        return None;
    }

    let list: EndpointList = EnumerateEndpoints(is_loopback);
    for idx in 0..list.count {
        if WideBuffersEqual(&list.items[idx].id_wide, id_wide) {
            return Some(list.items[idx]);
        }
    }
    None
}

pub fn QueryDefaultPlaybackEndpoint() -> Option<AudioEndpointInfo> {
    let enumerator: IMMDeviceEnumerator = unsafe {
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?
    };
    let device: IMMDevice = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()? };
    ReadDeviceInfo(&device, true)
}

pub fn ReadAudioSnapshot() -> AudioSampleSnapshot {
    AudioSampleSnapshot {
        left_rms_lin:        f32::from_bits(AUDIO_LEFT_RMS_BITS.load(Ordering::Relaxed)),
        right_rms_lin:       f32::from_bits(AUDIO_RIGHT_RMS_BITS.load(Ordering::Relaxed)),
        left_smooth_lin:     f32::from_bits(AUDIO_LEFT_SM_BITS.load(Ordering::Relaxed)),
        right_smooth_lin:    f32::from_bits(AUDIO_RIGHT_SM_BITS.load(Ordering::Relaxed)),
        left_peak_lin:       f32::from_bits(AUDIO_LEFT_PEAK_BITS.load(Ordering::Relaxed)),
        right_peak_lin:      f32::from_bits(AUDIO_RIGHT_PEAK_BITS.load(Ordering::Relaxed)),
        left_true_peak_lin:  f32::from_bits(AUDIO_LEFT_TP_BITS.load(Ordering::Relaxed)),
        right_true_peak_lin: f32::from_bits(AUDIO_RIGHT_TP_BITS.load(Ordering::Relaxed)),
        lufs_m_l_db:         f32::from_bits(AUDIO_LUFS_M_L_BITS.load(Ordering::Relaxed)),
        lufs_m_r_db:         f32::from_bits(AUDIO_LUFS_M_R_BITS.load(Ordering::Relaxed)),
        lufs_s_l_db:         f32::from_bits(AUDIO_LUFS_S_L_BITS.load(Ordering::Relaxed)),
        lufs_s_r_db:         f32::from_bits(AUDIO_LUFS_S_R_BITS.load(Ordering::Relaxed)),
        lufs_stereo_m_db:    f32::from_bits(AUDIO_LUFS_ST_M_BITS.load(Ordering::Relaxed)),
        lufs_stereo_s_db:    f32::from_bits(AUDIO_LUFS_ST_S_BITS.load(Ordering::Relaxed)),
        phase_corr:          f32::from_bits(AUDIO_PHASE_CORR_BITS.load(Ordering::Relaxed)),
    }
}

pub fn ReadStreamStats() -> (u32, u32) {
    let sr_hz: u32 = AUDIO_SAMPLE_RATE_HZ.load(Ordering::Relaxed);
    let ch:    u32 = AUDIO_CHANNEL_COUNT.load(Ordering::Relaxed);
    (sr_hz, ch)
}

pub fn ClearUiWakePending() {
    AUDIO_UI_WAKE_PENDING.store(false, Ordering::Release);
}

pub fn HasLiveAudioSignal() -> bool {
    let snap: AudioSampleSnapshot = ReadAudioSnapshot();
    snap.left_peak_lin > SILENCE_SIGNAL_THRESH
        || snap.right_peak_lin > SILENCE_SIGNAL_THRESH
        || snap.left_smooth_lin > SILENCE_SIGNAL_THRESH
        || snap.right_smooth_lin > SILENCE_SIGNAL_THRESH
        || snap.left_true_peak_lin > SILENCE_SIGNAL_THRESH
        || snap.right_true_peak_lin > SILENCE_SIGNAL_THRESH
}

fn PublishDspOutput(out: &DspPacketOutput) {
    AUDIO_LEFT_RMS_BITS.store(out.left_rms_lin.to_bits(), Ordering::Relaxed);
    AUDIO_RIGHT_RMS_BITS.store(out.right_rms_lin.to_bits(), Ordering::Relaxed);
    AUDIO_LEFT_SM_BITS.store(out.left_smooth_lin.to_bits(), Ordering::Relaxed);
    AUDIO_RIGHT_SM_BITS.store(out.right_smooth_lin.to_bits(), Ordering::Relaxed);
    AUDIO_LEFT_PEAK_BITS.store(out.left_peak_lin.to_bits(), Ordering::Relaxed);
    AUDIO_RIGHT_PEAK_BITS.store(out.right_peak_lin.to_bits(), Ordering::Relaxed);
    AUDIO_LEFT_TP_BITS.store(out.left_true_peak_lin.to_bits(), Ordering::Relaxed);
    AUDIO_RIGHT_TP_BITS.store(out.right_true_peak_lin.to_bits(), Ordering::Relaxed);
    AUDIO_LUFS_M_L_BITS.store(out.lufs_m_l_db.to_bits(), Ordering::Relaxed);
    AUDIO_LUFS_M_R_BITS.store(out.lufs_m_r_db.to_bits(), Ordering::Relaxed);
    AUDIO_LUFS_S_L_BITS.store(out.lufs_s_l_db.to_bits(), Ordering::Relaxed);
    AUDIO_LUFS_S_R_BITS.store(out.lufs_s_r_db.to_bits(), Ordering::Relaxed);
    AUDIO_LUFS_ST_M_BITS.store(out.lufs_stereo_m_db.to_bits(), Ordering::Relaxed);
    AUDIO_LUFS_ST_S_BITS.store(out.lufs_stereo_s_db.to_bits(), Ordering::Relaxed);
    AUDIO_PHASE_CORR_BITS.store(out.phase_corr.to_bits(), Ordering::Relaxed);
}

fn NotifyUiIfNeeded(out: &DspPacketOutput) {
    let active: bool = out.left_peak_lin > SILENCE_SIGNAL_THRESH
        || out.right_peak_lin > SILENCE_SIGNAL_THRESH
        || out.left_true_peak_lin > SILENCE_SIGNAL_THRESH
        || out.right_true_peak_lin > SILENCE_SIGNAL_THRESH;
    if !active {
        return;
    }

    if !AUDIO_UI_WAKE_PENDING.swap(true, Ordering::AcqRel) {
        let raw_hwnd: isize = AUDIO_TARGET_HWND.load(Ordering::Acquire);
        if raw_hwnd != 0 {
            let hwnd: HWND = raw_hwnd as HWND;
            unsafe {
                let _ = PostMessageW(hwnd, WM_APP_AUDIO_WAKE, 0, 0);
            }
        }
    }
}

fn ParseStreamFormat(fmt_ptr: *const WAVEFORMATEX) -> Option<StreamFormat> {
    if fmt_ptr.is_null() {
        return None;
    }

    let     fmt:      WAVEFORMATEX = unsafe { *fmt_ptr };
    let mut is_float: bool         = fmt.wFormatTag == WAVE_FORMAT_IEEE_FLOAT_TAG;

    if fmt.wFormatTag == WAVE_FORMAT_EXTENSIBLE_TAG && fmt.cbSize >= 22 {
        let base_ptr:  *const u8  = fmt_ptr.cast::<u8>();
        let data1_ptr: *const u32 = unsafe { base_ptr.add(24).cast::<u32>() };
        let sub_data1: u32        = unsafe { core::ptr::read_unaligned(data1_ptr) };
        is_float = sub_data1 == SUBFORMAT_IEEE_FLOAT_DATA1;
        if !is_float && sub_data1 != SUBFORMAT_PCM_DATA1 {
            return None;
        }
    } else if !is_float && fmt.wFormatTag != WAVE_FORMAT_PCM_TAG {
        return None;
    }

    if fmt.nChannels == 0 || fmt.nBlockAlign == 0 {
        return None;
    }

    Some(StreamFormat {
        channels:    fmt.nChannels,
        bits_sample: fmt.wBitsPerSample,
        block_align: fmt.nBlockAlign,
        sample_rate: fmt.nSamplesPerSec,
        is_float,
    })
}

#[inline]
fn DecodeSampleToNorm(sample_ptr: *const u8, fmt: &StreamFormat) -> f32 {
    unsafe {
        if fmt.is_float && fmt.bits_sample == 32 {
            return core::ptr::read_unaligned(sample_ptr.cast::<f32>()).clamp(-4.0, 4.0);
        }
        if fmt.bits_sample == 16 {
            let v: i16 = core::ptr::read_unaligned(sample_ptr.cast::<i16>());
            return (v as f32) / 32768.0;
        }
        if fmt.bits_sample == 24 {
            let b0:  i32 = *sample_ptr as i32;
            let b1:  i32 = *sample_ptr.add(1) as i32;
            let b2:  i32 = (*sample_ptr.add(2) as i8) as i32;
            let raw: i32 = (b2 << 16) | (b1 << 8) | b0;
            return (raw as f32) / 8_388_608.0;
        }
        if fmt.bits_sample == 32 {
            let v: i32 = core::ptr::read_unaligned(sample_ptr.cast::<i32>());
            return (v as f32) / 2_147_483_648.0;
        }
    }
    0.0
}

fn ProcessAudioPacket(
    dsp:         &mut DspProcessor,
    data_ptr:    *const u8,
    frame_count: u32,
    fmt:         &StreamFormat,
    is_silent:   bool,
) -> DspPacketOutput {
    let flags:         u32 = DSP_FEATURE_FLAGS.load(Ordering::Acquire);
    let trim_gain_lin: f32 = f32::from_bits(DSP_INPUT_TRIM_BITS.load(Ordering::Acquire));
    dsp.BeginPacket(flags, trim_gain_lin);

    if is_silent || data_ptr.is_null() {
        for _ in 0..(frame_count as usize) {
            dsp.PushSample(0.0, 0.0);
        }
        return dsp.FinalizePacket(frame_count, true);
    }

    let bytes_per_sample: usize = (fmt.bits_sample as usize) / 8;
    let stride_bytes:     usize = fmt.block_align as usize;
    let stereo_ready:     bool  = fmt.channels >= 2 && stride_bytes >= (2 * bytes_per_sample);

    for frame_idx in 0..(frame_count as usize) {
        let frame_ptr: *const u8 = unsafe { data_ptr.add(frame_idx * stride_bytes) };
        let sample_l:  f32       = DecodeSampleToNorm(frame_ptr, fmt);
        let sample_r:  f32       = if stereo_ready {
            DecodeSampleToNorm(unsafe { frame_ptr.add(bytes_per_sample) }, fmt)
        } else {
            sample_l
        };

        dsp.PushSample(sample_l, sample_r);
    }

    dsp.FinalizePacket(frame_count, false)
}

fn DrainCapturePackets(capture: &IAudioCaptureClient, fmt: &StreamFormat, dsp: &mut DspProcessor) -> bool {
    let mut packet_guard: u32 = 0;

    while packet_guard < MAX_PACKETS_PER_WAKE {
        packet_guard += 1;
        let next_frames: u32 = match unsafe { capture.GetNextPacketSize() } {
            Ok(n)  => n,
            Err(_) => return false,
        };
        if next_frames == 0 {
            break;
        }

        let mut data_ptr:    *mut u8 = null_mut();
        let mut frame_count: u32     = 0;
        let mut flags:       u32     = 0;

        if unsafe { capture.GetBuffer(&mut data_ptr, &mut frame_count, &mut flags, None, None) }.is_err() {
            return false;
        }

        let is_silent: bool            = (flags & BUFFER_FLAG_SILENT) != 0;
        let out:       DspPacketOutput = ProcessAudioPacket(dsp, data_ptr, frame_count, fmt, is_silent);
        if unsafe { capture.ReleaseBuffer(frame_count) }.is_err() {
            return false;
        }

        PublishDspOutput(&out);
        NotifyUiIfNeeded(&out);
    }

    true
}

fn RunWasapiSession(cfg: &WorkerLaunchConfig) {
    let enumerator: IMMDeviceEnumerator = match unsafe {
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
    } {
        Ok(e)  => e,
        Err(_) => return,
    };

    let device: IMMDevice = match unsafe { enumerator.GetDevice(PCWSTR(cfg.id_wide.as_ptr())) } {
        Ok(d)  => d,
        Err(_) => return,
    };

    let client: IAudioClient = match unsafe { device.Activate(CLSCTX_ALL, None) } {
        Ok(c)  => c,
        Err(_) => return,
    };

    let fmt_ptr: *mut WAVEFORMATEX = match unsafe { client.GetMixFormat() } {
        Ok(p)  => p,
        Err(_) => return,
    };

    let fmt_opt:      Option<StreamFormat> = ParseStreamFormat(fmt_ptr);
    let stream_flags: u32                  = AUDCLNT_STREAMFLAGS_EVENTCALLBACK
        | if cfg.is_loopback { AUDCLNT_STREAMFLAGS_LOOPBACK } else { 0 };

    let init_res = unsafe {
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, stream_flags, STREAM_BUFFER_100NS, 0, fmt_ptr, None)
    };
    unsafe { CoTaskMemFree(Some(fmt_ptr.cast())) };

    let fmt: StreamFormat = match (init_res, fmt_opt) {
        (Ok(()), Some(f)) => f,
        _                 => return,
    };

    let event: HANDLE = match unsafe { CreateEventW(None, false, false, PCWSTR::null()) } {
        Ok(h)  => h,
        Err(_) => return,
    };

    if unsafe { client.SetEventHandle(event) }.is_err() {
        let _ = unsafe { CloseHandle(event) };
        return;
    }

    let capture: IAudioCaptureClient = match unsafe { client.GetService() } {
        Ok(c)  => c,
        Err(_) => {
            let _ = unsafe { CloseHandle(event) };
            return;
        }
    };

    AUDIO_SAMPLE_RATE_HZ.store(fmt.sample_rate, Ordering::Relaxed);
    AUDIO_CHANNEL_COUNT.store(fmt.channels as u32, Ordering::Relaxed);

    let mut dsp: DspProcessor = DspProcessor::New(fmt.sample_rate);

    if unsafe { client.Start() }.is_ok() {
        let mut silence_ticks: u32 = 0;

        while !AUDIO_STOP_FLAG.load(Ordering::SeqCst) {
            let wait_res = unsafe { WaitForSingleObject(event, EVENT_WATCHDOG_MS) };
            if AUDIO_STOP_FLAG.load(Ordering::SeqCst) {
                break;
            }

            if wait_res == WAIT_OBJECT_0 {
                silence_ticks = 0;
                if !DrainCapturePackets(&capture, &fmt, &mut dsp) {
                    break;
                }
            } else {
                dsp.ResetOnSilence();
                let zero_out: DspPacketOutput = ZeroDspOutput();
                PublishDspOutput(&zero_out);

                silence_ticks = silence_ticks.saturating_add(1);
                if silence_ticks >= SILENCE_PROBE_TICKS {
                    silence_ticks = 0;
                    match unsafe { capture.GetNextPacketSize() } {
                        Ok(n) if n > 0 => {
                            if !DrainCapturePackets(&capture, &fmt, &mut dsp) {
                                break;
                            }
                        }
                        Ok(_)  => {}
                        Err(_) => break,
                    }
                }
            }
        }
        let _ = unsafe { client.Stop() };
    }

    let _ = unsafe { CloseHandle(event) };
}

fn AudioThreadMain(cfg: WorkerLaunchConfig) {
    let     com_hr        = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut task_idx: u32 = 0;
    let     mmcss_handle  = unsafe {
        AvSetMmThreadCharacteristicsW(PCWSTR(wide_ptr!("Pro Audio")), &mut task_idx)
    };

    while !AUDIO_STOP_FLAG.load(Ordering::SeqCst) {
        RunWasapiSession(&cfg);
        if AUDIO_STOP_FLAG.load(Ordering::SeqCst) {
            break;
        }

        let zero_out: DspPacketOutput = ZeroDspOutput();
        PublishDspOutput(&zero_out);
        AUDIO_SAMPLE_RATE_HZ.store(0, Ordering::Relaxed);
        AUDIO_CHANNEL_COUNT.store(0, Ordering::Relaxed);

        if cfg.stop_event_raw != 0 {
            let stop_h: HANDLE = HANDLE(cfg.stop_event_raw as *mut core::ffi::c_void);
            let _              = unsafe { WaitForSingleObject(stop_h, RECONNECT_WATCHDOG_MS) };
        } else {
            std::thread::sleep(Duration::from_millis(RECONNECT_WATCHDOG_MS as u64));
        }
    }

    if let Ok(h_task) = mmcss_handle {
        let _ = unsafe { AvRevertMmThreadCharacteristics(h_task) };
    }
    if com_hr.is_ok() {
        unsafe { CoUninitialize() };
    }
}

pub fn StopAudioStream(engine: &mut AudioEngine) {
    AUDIO_STOP_FLAG.store(true, Ordering::SeqCst);
    if engine.stop_event_raw != 0 {
        let stop_h: HANDLE = HANDLE(engine.stop_event_raw as *mut core::ffi::c_void);
        let _              = unsafe { SetEvent(stop_h) };
    }

    if let Some(handle) = engine.worker.take() {
        let _ = handle.join();
    }

    if engine.stop_event_raw != 0 {
        let stop_h: HANDLE    = HANDLE(engine.stop_event_raw as *mut core::ffi::c_void);
        let _                 = unsafe { CloseHandle(stop_h) };
        engine.stop_event_raw = 0;
    }

    let zero_out: DspPacketOutput = ZeroDspOutput();
    PublishDspOutput(&zero_out);
    AUDIO_SAMPLE_RATE_HZ.store(0, Ordering::Relaxed);
    AUDIO_CHANNEL_COUNT.store(0, Ordering::Relaxed);
    AUDIO_STOP_FLAG.store(false, Ordering::SeqCst);
}

pub fn StartAudioStream(engine: &mut AudioEngine, hwnd: HWND, endpoint: AudioEndpointInfo) {
    StopAudioStream(engine);

    AUDIO_TARGET_HWND.store(hwnd as isize, Ordering::Release);
    AUDIO_UI_WAKE_PENDING.store(false, Ordering::Release);

    let stop_ev_raw: isize = match unsafe { CreateEventW(None, true, false, PCWSTR::null()) } {
        Ok(h)  => h.0 as isize,
        Err(_) => 0,
    };

    let cfg: WorkerLaunchConfig = WorkerLaunchConfig {
        id_wide:        endpoint.id_wide,
        is_loopback:    endpoint.is_loopback,
        stop_event_raw: stop_ev_raw,
    };

    let spawn_res = Builder::new()
        .stack_size(AUDIO_THREAD_STACK_BYTES)
        .spawn(move || AudioThreadMain(cfg));

    if let Ok(handle) = spawn_res {
        engine.worker          = Some(handle);
        engine.active_endpoint = Some(endpoint);
        engine.stop_event_raw  = stop_ev_raw;
    } else if stop_ev_raw != 0 {
        let stop_h: HANDLE = HANDLE(stop_ev_raw as *mut core::ffi::c_void);
        let _              = unsafe { CloseHandle(stop_h) };
    }
}