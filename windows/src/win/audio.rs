//! Records what the computer plays, or the microphone, as 16 kHz mono.

use crate::mix::Mixer;
use crate::transcriber::RATE;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::core::Result;

#[derive(Clone, Copy, PartialEq)]
pub enum Source {
    Computer,
    Microphone,
}

/// Why there is no sound.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// Windows' privacy settings keep the microphone from Livena.
    NotAllowed,
    /// No microphone, or no loudspeaker or headphones.
    NoDevice,
    Other(String),
}

/// Records until it is dropped or stopped.
pub struct Capture {
    stop: Arc<AtomicBool>,
}

impl Capture {
    /// Calls `sound` from its own thread, and drops it at the end. `failed` is called at most once, before that.
    pub fn start(source: Source, mut sound: impl FnMut(Vec<f32>) + Send + 'static, failed: impl FnOnce(Problem) + Send + 'static) -> Capture {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        std::thread::Builder::new()
            .name("sound".into())
            .spawn(move || {
                // Sound from another process can only be read from a thread that has joined COM.
                let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
                if let Err(e) = record(source, &stopped, &mut sound) {
                    failed(problem(e));
                }
                drop(sound);
                if com {
                    unsafe { CoUninitialize() };
                }
            })
            .expect("a thread");
        Capture { stop }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn problem(e: windows::core::Error) -> Problem {
    const NOT_FOUND: windows::core::HRESULT = windows::core::HRESULT(0x80070490u32 as i32);
    match e.code() {
        E_ACCESSDENIED => Problem::NotAllowed,
        NOT_FOUND => Problem::NoDevice,
        _ => Problem::Other(format!("{} (0x{:08X})", e.message(), e.code().0)),
    }
}

const READ_EVERY: Duration = Duration::from_millis(40);
/// People let go of the key while the last sound is still in the air.
const AFTER_STOP: Duration = Duration::from_millis(250);

fn record(source: Source, stop: &AtomicBool, sound: &mut impl FnMut(Vec<f32>)) -> Result<()> {
    let devices: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    let start = Instant::now();
    let now = || start.elapsed().as_secs_f64();
    let mut mixer = Mixer::new(now());
    let mut open = open_all(&devices, source)?;
    let mut checked = Instant::now();
    let mut ending: Option<Instant> = None;
    loop {
        if ending.is_none() && stop.load(Ordering::Relaxed) {
            ending = Some(Instant::now());
        }
        if ending.is_some_and(|e| source == Source::Computer || e.elapsed() >= AFTER_STOP) {
            return Ok(());
        }
        std::thread::sleep(READ_EVERY);

        let mut lost = false;
        let blocks: Vec<Vec<f32>> = open.iter().map(|d| d.read().unwrap_or_else(|_| { lost = true; Vec::new() })).collect();
        let block = mixer.mix(now(), &blocks);
        if !block.is_empty() {
            sound(block);
        }
        // Headphones plugged in or out, or another device chosen.
        if lost || checked.elapsed() >= Duration::from_secs(1) {
            checked = Instant::now();
            let ids = default_ids(&devices, source);
            if lost || ids.iter().ne(open.iter().map(|d| &d.id)) {
                open.clear();
                match open_all(&devices, source) {
                    Ok(new) => open = new,
                    Err(e) if source == Source::Microphone => return Err(e),
                    Err(_) => {} // nothing can play now: silence, until there is a device again
                }
            }
        }
    }
}

struct Device {
    id: String,
    client: IAudioClient,
    capture: IAudioCaptureClient,
}

/// Programs for calls, such as Teams, may play on another device than everything else, so there can be two.
fn defaults(devices: &IMMDeviceEnumerator, source: Source) -> Result<Vec<(String, IMMDevice)>> {
    let get = |role| unsafe {
        let d = devices.GetDefaultAudioEndpoint(if source == Source::Computer { eRender } else { eCapture }, role)?;
        let id = d.GetId()?;
        let text = id.to_string().unwrap_or_default();
        CoTaskMemFree(Some(id.0 as *const _));
        Ok::<_, windows::core::Error>((text, d))
    };
    let mut found = vec![get(eConsole)?];
    if source == Source::Computer
        && let Ok(calls) = get(eCommunications)
        && calls.0 != found[0].0
    {
        found.push(calls);
    }
    Ok(found)
}

fn default_ids(devices: &IMMDeviceEnumerator, source: Source) -> Vec<String> {
    defaults(devices, source).map(|d| d.into_iter().map(|d| d.0).collect()).unwrap_or_default()
}

fn open_all(devices: &IMMDeviceEnumerator, source: Source) -> Result<Vec<Device>> {
    let mut open = Vec::new();
    let mut error = None;
    for (id, device) in defaults(devices, source)? {
        match Device::open(id, &device, source) {
            Ok(d) => open.push(d),
            Err(e) => error = Some(e),
        }
    }
    match error {
        Some(e) if open.is_empty() => Err(e),
        _ => Ok(open),
    }
}

impl Device {
    fn open(id: String, device: &IMMDevice, source: Source) -> Result<Device> {
        let format = WAVEFORMATEX {
            wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
            nChannels: 1,
            nSamplesPerSec: RATE as u32,
            nAvgBytesPerSec: RATE as u32 * 4,
            nBlockAlign: 4,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let mut flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY; // Windows resamples
        if source == Source::Computer {
            flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
        }
        unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 10_000_000, 0, &format, None)?; // room for 1 s
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Device { id, client, capture })
        }
    }

    /// All that has come since the last call.
    fn read(&self) -> Result<Vec<f32>> {
        let mut out = Vec::new();
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    out.resize(out.len() + frames as usize, 0.0);
                } else {
                    out.extend_from_slice(std::slice::from_raw_parts(data as *const f32, frames as usize));
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(out)
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}
