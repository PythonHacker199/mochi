//! How strong each part of the sound is, from deep to high, for bars that dance.
//!
//! Windows hands over what the speakers play. It is turned into a few numbers in
//! memory and forgotten at once: nothing is recorded, saved or sent. MOCHI only
//! listens while something on the screen shows it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::core::Result;

pub const BANDS: usize = 40;
pub type Bands = [f32; BANDS];

const SAMPLES: usize = 2048;

struct Shared {
    bands: Mutex<Bands>,
    wanted: AtomicBool,
}

#[derive(Clone)]
pub struct Sound {
    shared: Arc<Shared>,
    worker: Thread,
}

impl Sound {
    pub fn start() -> Self {
        let shared = Arc::new(Shared { bands: Mutex::new([0.0; BANDS]), wanted: AtomicBool::new(false) });
        let ours = shared.clone();
        let worker = thread::spawn(move || {
            // SAFETY: first COM call on this thread.
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            loop {
                while !ours.wanted.load(Ordering::Acquire) {
                    ours.set([0.0; BANDS]);
                    thread::park();
                }
                // An error means the speakers changed or are in use; try again.
                let _ = listen(&ours);
                ours.set([0.0; BANDS]);
                thread::park_timeout(Duration::from_secs(2));
            }
        });
        Self { shared, worker: worker.thread().clone() }
    }

    pub fn want(&self, on: bool) {
        if self.shared.wanted.swap(on, Ordering::AcqRel) != on {
            self.worker.unpark();
        }
    }

    /// From 0 to 1, deep sounds first.
    pub fn bands(&self) -> Bands {
        *self.shared.bands.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Shared {
    fn set(&self, bands: Bands) {
        *self.bands.lock().unwrap_or_else(PoisonError::into_inner) = bands;
    }
}

fn listen(shared: &Shared) -> Result<()> {
    // SAFETY: COM is ready. Buffers are only read between GetBuffer and
    // ReleaseBuffer, for the length that Windows gives.
    unsafe {
        let list: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = list.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let format = client.GetMixFormat()?;
        let (rate, channels, bits) =
            ((*format).nSamplesPerSec, usize::from((*format).nChannels.max(1)), (*format).wBitsPerSample);
        let started = client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            2_000_000,
            0,
            format,
            None,
        );
        CoTaskMemFree(Some(format.cast()));
        started?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let mut ear = Ear::new(rate as f32);
        let mut last = Instant::now();
        let name = device.GetId()?;
        let mut check = Instant::now();
        while shared.wanted.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(16));
            let mut heard = false;
            while capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let count = frames as usize * channels;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 && !data.is_null() {
                    heard = true;
                    match bits {
                        32 => ear.hear(std::slice::from_raw_parts(data.cast::<f32>(), count), channels),
                        16 => {
                            let samples = std::slice::from_raw_parts(data.cast::<i16>(), count);
                            let floats: Vec<f32> = samples.iter().map(|v| f32::from(*v) / 32_768.0).collect();
                            ear.hear(&floats, channels);
                        }
                        _ => {}
                    }
                }
                capture.ReleaseBuffer(frames)?;
            }
            let elapsed = last.elapsed().as_secs_f32();
            last = Instant::now();
            shared.set(ear.bands(heard, elapsed));
            // Follow a switch from speakers to headphones.
            if check.elapsed() > Duration::from_secs(3) {
                check = Instant::now();
                let now = list.GetDefaultAudioEndpoint(eRender, eConsole)?.GetId()?;
                let same = now.to_string().ok() == name.to_string().ok();
                CoTaskMemFree(Some(now.0.cast()));
                if !same {
                    break;
                }
            }
        }
        CoTaskMemFree(Some(name.0.cast()));
        client.Stop()
    }
}

struct Ear {
    rate: f32,
    /// The last samples, oldest first from `at`.
    samples: Vec<f32>,
    at: usize,
    quiet: f32,
    shown: Bands,
    /// Follows the loudness, so quiet music also moves the bars.
    peak: f32,
}

impl Ear {
    fn new(rate: f32) -> Self {
        Self { rate, samples: vec![0.0; SAMPLES], at: 0, quiet: 0.0, shown: [0.0; BANDS], peak: 0.05 }
    }

    fn hear(&mut self, sound: &[f32], channels: usize) {
        for frame in sound.chunks_exact(channels) {
            self.samples[self.at] = frame.iter().sum::<f32>() / channels as f32;
            self.at = (self.at + 1) % SAMPLES;
        }
    }

    fn bands(&mut self, heard: bool, elapsed: f32) -> Bands {
        // When nothing plays, Windows sends nothing at all.
        self.quiet = if heard { 0.0 } else { self.quiet + elapsed };
        if self.quiet > 0.12 {
            self.samples.fill(0.0);
        }
        let raw = spectrum(&self.samples, self.at, self.rate);
        let top = raw.iter().copied().fold(0.0, f32::max);
        self.peak = if top > self.peak { top } else { (self.peak * (1.0 - 0.25 * elapsed)).max(0.02) };
        for (shown, raw) in self.shown.iter_mut().zip(raw) {
            let goal = (raw / self.peak).clamp(0.0, 1.0).powf(0.75);
            let speed = if goal > *shown { 28.0 } else { 7.0 };
            *shown += (goal - *shown) * (speed * elapsed).min(1.0);
            if *shown < 0.004 {
                *shown = 0.0;
            }
        }
        self.shown
    }
}

/// Splits the samples into bands that are evenly spaced to the ear.
fn spectrum(samples: &[f32], start: usize, rate: f32) -> Bands {
    let count = samples.len();
    let mut re: Vec<f32> = (0..count)
        .map(|i| {
            // Fading both ends stops the cut from sounding like a click.
            let window = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / count as f32).cos();
            samples[(start + i) % count] * window
        })
        .collect();
    let mut im = vec![0.0; count];
    transform(&mut re, &mut im);
    let (low, high) = (45.0f32, 14_000.0f32.min(rate * 0.45));
    let edge = |band: usize| low * (high / low).powf(band as f32 / BANDS as f32) * count as f32 / rate;
    std::array::from_fn(|band| {
        let first = (edge(band) as usize).max(1);
        let last = (edge(band + 1) as usize).max(first + 1).min(count / 2);
        let strongest = (first..last)
            .map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt() / count as f32 * 4.0)
            .fold(0.0, f32::max);
        // High sounds carry less energy but are just as easy to hear.
        strongest * (1.0 + band as f32 * 0.11)
    })
}

/// The fast Fourier transform, in place. The length is a power of two.
fn transform(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let shift = usize::BITS - n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> shift;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut size = 2;
    while size <= n {
        let step = -std::f32::consts::TAU / size as f32;
        for k in 0..size / 2 {
            let (sin, cos) = (step * k as f32).sin_cos();
            for a in (k..n).step_by(size) {
                let b = a + size / 2;
                let (x, y) = (re[b] * cos - im[b] * sin, re[b] * sin + im[b] * cos);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                re[a] += x;
                im[a] += y;
            }
        }
        size *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(pitch: f32, strength: f32) -> Vec<f32> {
        (0..SAMPLES).map(|i| (std::f32::consts::TAU * pitch * i as f32 / 48_000.0).sin() * strength).collect()
    }

    fn strongest(bands: &Bands) -> usize {
        (0..BANDS).max_by(|a, b| bands[*a].total_cmp(&bands[*b])).expect("there are bands")
    }

    #[test]
    fn deep_and_high_tones_land_in_the_right_bands() {
        let find = |pitch| strongest(&spectrum(&tone(pitch, 0.5), 0, 48_000.0));
        let (deep, middle, high) = (find(80.0), find(1000.0), find(9000.0));
        assert!(deep < 7 && (18..25).contains(&middle) && high > 33, "{deep} {middle} {high}");
        assert_eq!(spectrum(&[0.0; SAMPLES], 5, 48_000.0), [0.0; BANDS]);
    }

    #[test]
    fn bars_rise_with_sound_and_fall_to_rest() {
        let mut ear = Ear::new(48_000.0);
        ear.hear(&tone(1000.0, 0.3), 1);
        for _ in 0..20 {
            ear.bands(true, 0.016);
        }
        assert!(ear.shown.iter().all(|v| (0.0..=1.0).contains(v)) && ear.shown[strongest(&ear.shown)] > 0.8);
        for _ in 0..200 {
            ear.bands(false, 0.016);
        }
        assert_eq!(ear.shown, [0.0; BANDS]);
    }
}
