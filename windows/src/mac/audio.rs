//! Records what the computer plays, or the microphone, as 16 kHz mono.

use super::allow;
use crate::mix::Mixer;
use crate::resample::Resampler;
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_av_foundation::AVAuthorizationStatus;
use objc2_core_audio::*;
use objc2_core_audio_types::{AudioBufferList, AudioStreamBasicDescription, AudioTimeStamp, kAudioFormatFlagIsFloat};
use objc2_core_foundation::CFDictionary;
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSUUID};
use std::ffi::{CStr, c_void};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
pub enum Source {
    Computer,
    Microphone,
}

/// Why there is no sound.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// The privacy settings keep the microphone, or (as far as can be told) the sound of other programs, from Livena.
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
    /// Calls `sound` from its own thread, and drops it at the end. `failed` is called at most once, before that. What the
    /// computer plays goes on being recorded after `NotAllowed`: it can still be allowed.
    pub fn start(source: Source, mut sound: impl FnMut(Vec<f32>) + Send + 'static, failed: impl FnOnce(Problem) + Send + 'static) -> Capture {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        std::thread::Builder::new()
            .name("sound".into())
            .spawn(move || {
                let mut failed = Some(failed);
                let mut fail = |p| {
                    if let Some(f) = failed.take() {
                        f(p);
                    }
                };
                if let Err(p) = record(source, &stopped, &mut sound, &mut fail) {
                    eprintln!("sound: {p:?}");
                    fail(p);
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

const READ_EVERY: Duration = Duration::from_millis(40);
/// People let go of the key while the last sound is still in the air.
const AFTER_STOP: Duration = Duration::from_millis(250);
/// Another program plays, but Livena gets nothing but zeros for so many seconds: not allowed, or macOS has got stuck.
const NOTHING: u32 = 4;

fn record(source: Source, stop: &AtomicBool, sound: &mut impl FnMut(Vec<f32>), fail: &mut impl FnMut(Problem)) -> Result<(), Problem> {
    if source == Source::Microphone && !may_use_microphone(stop)? {
        return Ok(());
    }
    let start = Instant::now();
    let now = || start.elapsed().as_secs_f64();
    let mut mixer = Mixer::new(now());
    let mut before = Setup::now(source);
    let mut open = Some(Device::open(source)?);
    let mut checked = Instant::now();
    let mut ending: Option<Instant> = None;
    let (mut heard, mut heard_ever, mut nothing) = (false, false, 0);
    loop {
        if ending.is_none() && stop.load(Ordering::Relaxed) {
            ending = Some(Instant::now());
        }
        if ending.is_some_and(|e| source == Source::Computer || e.elapsed() >= AFTER_STOP) {
            return Ok(());
        }
        std::thread::sleep(READ_EVERY);

        let block = open.as_mut().map(Device::read).unwrap_or_default();
        heard |= block.iter().any(|x| *x != 0.0);
        let block = mixer.mix(now(), &[block]);
        if !block.is_empty() {
            sound(block);
        }
        if checked.elapsed() < Duration::from_secs(1) {
            continue;
        }
        checked = Instant::now();
        // Headphones plugged in or out, another device chosen, or a call that changes how the headphones work.
        let setup = Setup::now(source);
        let mut again = setup != before;
        before = setup;
        if source == Source::Computer {
            heard_ever |= heard;
            nothing = if !heard && others_play() { nothing + 1 } else { 0 };
            heard = false;
            if nothing >= NOTHING {
                nothing = 0;
                again = true;
                if !heard_ever {
                    fail(Problem::NotAllowed);
                }
            }
        }
        if again || open.is_none() {
            open = None; // first, so that two do not get in each other's way
            match Device::open(source) {
                Ok(new) => open = Some(new),
                Err(p) if source == Source::Microphone => return Err(p),
                Err(_) => {} // nothing can play now: silence, until there is a device again
            }
        }
    }
}

/// Asks the user the first time. False: stopped before there was an answer.
fn may_use_microphone(stop: &AtomicBool) -> Result<bool, Problem> {
    match allow::microphone() {
        AVAuthorizationStatus::Authorized => return Ok(true),
        AVAuthorizationStatus::NotDetermined => {}
        _ => return Err(Problem::NotAllowed),
    }
    let (to, answer) = channel();
    allow::ask_microphone(move |yes| {
        let _ = to.send(yes);
    });
    loop {
        match answer.recv_timeout(Duration::from_millis(100)) {
            Ok(true) => return Ok(true),
            Ok(false) | Err(RecvTimeoutError::Disconnected) => return Err(Problem::NotAllowed),
            Err(RecvTimeoutError::Timeout) if stop.load(Ordering::Relaxed) => return Ok(false),
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

// ---- Asking Core Audio

const SYSTEM: AudioObjectID = kAudioObjectSystemObject as AudioObjectID;

fn address(what: AudioObjectPropertySelector, scope: AudioObjectPropertyScope) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress { mSelector: what, mScope: scope, mElement: kAudioObjectPropertyElementMain }
}

/// `T` must be what Core Audio writes for `what`: numbers only.
fn get<T: Copy>(of: AudioObjectID, what: AudioObjectPropertySelector, scope: AudioObjectPropertyScope, mut value: T) -> Option<T> {
    let mut size = size_of::<T>() as u32;
    let done = unsafe { AudioObjectGetPropertyData(of, NonNull::from(&address(what, scope)), 0, std::ptr::null(), NonNull::from(&mut size), NonNull::from(&mut value).cast()) };
    (done == 0 && size as usize == size_of::<T>()).then_some(value)
}

fn default_device(source: Source) -> AudioObjectID {
    let what = if source == Source::Computer { kAudioHardwarePropertyDefaultOutputDevice } else { kAudioHardwarePropertyDefaultInputDevice };
    get(SYSTEM, what, kAudioObjectPropertyScopeGlobal, 0).unwrap_or(0)
}

/// When this changes, recording has to start anew.
#[derive(PartialEq)]
struct Setup {
    device: AudioObjectID,
    rate: f64,
}

impl Setup {
    fn now(source: Source) -> Setup {
        let device = default_device(source);
        Setup { device, rate: get(device, kAudioDevicePropertyNominalSampleRate, kAudioObjectPropertyScopeGlobal, 0.0).unwrap_or(0.0) }
    }
}

/// Whether a program other than Livena, which never plays anything, has a loudspeaker running.
fn others_play() -> bool {
    let list = address(kAudioHardwarePropertyProcessObjectList, kAudioObjectPropertyScopeGlobal);
    let mut size = 0;
    if unsafe { AudioObjectGetPropertyDataSize(SYSTEM, NonNull::from(&list), 0, std::ptr::null(), NonNull::from(&mut size)) } != 0 || size == 0 {
        return false;
    }
    let mut all = vec![0 as AudioObjectID; size as usize / size_of::<AudioObjectID>()];
    let Some(to) = NonNull::new(all.as_mut_ptr() as *mut c_void) else { return false };
    if unsafe { AudioObjectGetPropertyData(SYSTEM, NonNull::from(&list), 0, std::ptr::null(), NonNull::from(&mut size), to) } != 0 {
        return false;
    }
    all.truncate(size as usize / size_of::<AudioObjectID>());
    all.into_iter().any(|p| get(p, kAudioProcessPropertyIsRunningOutput, kAudioObjectPropertyScopeGlobal, 0u32) == Some(1))
}

fn worked(done: i32, what: &str) -> Result<(), Problem> {
    if done == 0 { Ok(()) } else { Err(Problem::Other(format!("{what} {done}"))) }
}

// ---- One device

/// Sound that has come and was not read yet, mono, at the rate of the device.
type Incoming = Mutex<Vec<f32>>;

struct Device {
    id: AudioObjectID,
    started: AudioDeviceIOProcID,
    incoming: &'static Incoming,
    resampler: Resampler,
    _tap: Option<Tap>, // last, since the device uses it
}

/// macOS gives what programs play through a "tap", which has to be put into a device of its own.
struct Tap {
    tap: AudioObjectID,
    device: AudioObjectID,
}

impl Tap {
    fn new() -> Result<Tap, Problem> {
        unsafe {
            let about = CATapDescription::initMonoGlobalTapButExcludeProcesses(CATapDescription::alloc(), &NSArray::<NSNumber>::new());
            about.setName(&NSString::from_str("Livena"));
            about.setPrivate(true);
            let mut made = Tap { tap: 0, device: 0 };
            worked(AudioHardwareCreateProcessTap(Some(&about), &mut made.tap), "tap")?;

            let key = |k: &CStr| NSString::from_str(&k.to_string_lossy());
            let text = |s: Retained<NSString>| -> Retained<AnyObject> { Retained::into_super(Retained::into_super(s)) };
            let yes = || -> Retained<AnyObject> { Retained::into_super(Retained::into_super(Retained::into_super(NSNumber::new_bool(true)))) };
            let tap = NSDictionary::from_retained_objects(&[&*key(kAudioSubTapUIDKey), &*key(kAudioSubTapDriftCompensationKey)], &[text(about.UUID().UUIDString()), yes()]);
            let taps: Retained<AnyObject> = Retained::into_super(Retained::into_super(NSArray::from_retained_slice(&[tap])));
            let device = NSDictionary::from_retained_objects(
                &[&*key(kAudioAggregateDeviceNameKey), &*key(kAudioAggregateDeviceUIDKey), &*key(kAudioAggregateDeviceIsPrivateKey), &*key(kAudioAggregateDeviceTapAutoStartKey), &*key(kAudioAggregateDeviceTapListKey)],
                &[text(NSString::from_str("Livena")), text(NSUUID::new().UUIDString()), yes(), yes(), taps],
            );
            // The two kinds of dictionary are the same thing.
            let device: &CFDictionary = &*(Retained::as_ptr(&device) as *const CFDictionary);
            worked(AudioHardwareCreateAggregateDevice(device, NonNull::from(&mut made.device)), "device")?;
            Ok(made)
        }
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        unsafe {
            if self.device != 0 {
                AudioHardwareDestroyAggregateDevice(self.device);
            }
            if self.tap != 0 {
                AudioHardwareDestroyProcessTap(self.tap);
            }
        }
    }
}

impl Device {
    fn open(source: Source) -> Result<Device, Problem> {
        let default = default_device(source);
        if default == 0 {
            return Err(Problem::NoDevice);
        }
        let tap = if source == Source::Computer { Some(Tap::new()?) } else { None };
        let id = tap.as_ref().map_or(default, |t| t.device);
        // A new device needs a moment.
        let zero: AudioStreamBasicDescription = unsafe { std::mem::zeroed() };
        let mut format = None;
        for _ in 0..50 {
            format = get(id, kAudioDevicePropertyStreamFormat, kAudioObjectPropertyScopeInput, zero).filter(|f| f.mSampleRate > 0.0);
            if format.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let format = format.ok_or(Problem::Other("no format".into()))?;
        if format.mFormatFlags & kAudioFormatFlagIsFloat == 0 || format.mBitsPerChannel != 32 {
            return Err(Problem::Other(format!("format {} {}", format.mFormatFlags, format.mBitsPerChannel)));
        }
        // Never given back: a last call of `on_sound` may still be on its way when the device is closed.
        let incoming: &'static Incoming = Box::leak(Box::default());
        let mut device = Device { id, started: None, incoming, resampler: Resampler::new(format.mSampleRate), _tap: tap };
        unsafe {
            worked(AudioDeviceCreateIOProcID(id, Some(on_sound), incoming as *const Incoming as *mut c_void, NonNull::from(&mut device.started)), "sound")?;
            worked(AudioDeviceStart(id, device.started), "start")?;
        }
        eprintln!("sound: {} Hz, {} channels, {}", format.mSampleRate, format.mChannelsPerFrame, if source == Source::Computer { "computer" } else { "microphone" });
        Ok(device)
    }

    /// All that has come since the last call.
    fn read(&mut self) -> Vec<f32> {
        let new = std::mem::take(&mut *self.incoming.lock().unwrap());
        self.resampler.push(&new)
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        if self.started.is_some() {
            unsafe {
                AudioDeviceStop(self.id, self.started);
                AudioDeviceDestroyIOProcID(self.id, self.started);
            }
        }
        *self.incoming.lock().unwrap() = Vec::new();
    }
}

unsafe extern "C-unwind" fn on_sound(
    _: AudioObjectID,
    _: NonNull<AudioTimeStamp>,
    input: NonNull<AudioBufferList>,
    _: NonNull<AudioTimeStamp>,
    _: NonNull<AudioBufferList>,
    _: NonNull<AudioTimeStamp>,
    incoming: *mut c_void,
) -> i32 {
    let (list, incoming) = unsafe { (input.as_ref(), &*(incoming as *const Incoming)) };
    let b = &list.mBuffers[0];
    if list.mNumberBuffers == 0 || b.mData.is_null() || b.mNumberChannels == 0 {
        return 0;
    }
    let sound = unsafe { std::slice::from_raw_parts(b.mData as *const f32, b.mDataByteSize as usize / 4) };
    if let Ok(mut to) = incoming.lock()
        && to.len() < 2_000_000
    {
        let n = b.mNumberChannels as usize;
        to.extend(sound.chunks_exact(n).map(|c| c.iter().sum::<f32>() / n as f32));
    }
    0
}
