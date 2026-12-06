//! Records what the computer is playing, through Windows' process loopback.
//!
//! shortcut: it hears every app, not just this browser. Windows does not count
//! Chromium's sound as ours: a capture of this process tree, or of the audio
//! service alone, hears silence. So this asks for everything but the System
//! process, which plays nothing. Upgrade if Windows ever attributes it.

use std::time::{Duration, Instant};

use windows::core::{implement, Interface, Ref, Result as WinResult, HRESULT};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation,
    IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl,
    IAudioCaptureClient, IAudioClient, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
    VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVEFORMATEX, WAVE_FORMAT_PCM,
};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, BLOB, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;

use super::signature::SAMPLE_RATE;

/// Signals an event once Windows has the audio client ready.
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(HANDLE);

impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> WinResult<()> {
        unsafe { SetEvent(self.0) }
    }
}

/// What Windows records in: process loopback hears nothing in a format far
/// from the mixer's, like 16 kHz mono, so this is turned into that here.
const RATE: u32 = 48_000;
const CHANNELS: u16 = 2;

/// The System process: always there, never playing.
const SYSTEM: u32 = 4;

/// Records the computer's sound, handing `heard` all of it so far, as 16-bit
/// mono at [`SAMPLE_RATE`], once each of `checks` in has gone by. Stops when
/// `heard` says so, or after the last. Blocks, so keep it off the main thread.
pub fn record(checks: &[Duration], heard: &mut dyn FnMut(&[i16]) -> bool) -> Result<(), String> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(|e| format!("COM: {e}"))?;
        let recorded = record_inner(checks, heard).map_err(|e| format!("recording: {e}"));
        CoUninitialize();
        recorded
    }
}

unsafe fn record_inner(
    checks: &[Duration],
    heard: &mut dyn FnMut(&[i16]) -> bool,
) -> WinResult<()> {
    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: SYSTEM,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    // Never dropped: windows-rs clears a PROPVARIANT on drop, and clearing a
    // blob frees its data, which here is `params` on the stack.
    let variant = std::mem::ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB {
                        cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                        pBlobData: &mut params as *mut _ as *mut u8,
                    },
                },
                ..Default::default()
            }),
        },
    });

    let event = unsafe { CreateEventW(None, false, false, None)? };
    let handler: IActivateAudioInterfaceCompletionHandler = Activated(event).into();
    let activated = unsafe {
        ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*variant),
            &handler,
        )
    };
    let waited = unsafe { WaitForSingleObject(event, 5_000) };
    unsafe { CloseHandle(event).ok() };
    let operation = activated?;
    if waited != WAIT_OBJECT_0 {
        return Err(windows::core::Error::new(
            HRESULT(0x8000_000Au32 as i32),
            "Windows did not open the recording in time",
        ));
    }
    let mut result = HRESULT(0);
    let mut client = None;
    unsafe { operation.GetActivateResult(&mut result, &mut client)? };
    result.ok()?;
    let client: IAudioClient = client
        .ok_or_else(|| windows::core::Error::from(HRESULT(0x80004003u32 as i32)))?
        .cast()?;

    let block = 2 * CHANNELS;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: CHANNELS,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * block as u32,
        nBlockAlign: block,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            // Five seconds of buffer, in 100 ns units: room for `heard` to
            // ask Shazam while it fills.
            50_000_000,
            0,
            &format,
            None,
        )?;
    }
    let capture: IAudioCaptureClient = unsafe { client.GetService()? };
    unsafe { client.Start()? };

    // Interleaved: left, right, left...
    let samples_in =
        |time: Duration| (RATE as f64 * time.as_secs_f64()) as usize * CHANNELS as usize;
    let last = checks.last().copied().unwrap_or_default();
    let mut samples = Vec::with_capacity(samples_in(last));
    // Packets can stop coming: the clock, not the count, ends it then.
    let deadline = Instant::now() + last + Duration::from_secs(2);
    let mut next = 0;
    while next < checks.len() {
        std::thread::sleep(Duration::from_millis(20));
        loop {
            let packet = unsafe { capture.GetNextPacketSize()? };
            if packet == 0 {
                break;
            }
            let mut data = std::ptr::null_mut();
            let mut frames = 0;
            let mut flags = 0;
            unsafe { capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)? };
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                samples.extend(std::iter::repeat_n(0, frames as usize * CHANNELS as usize));
            } else {
                let count = frames as usize * CHANNELS as usize;
                let pcm = unsafe { std::slice::from_raw_parts(data as *const i16, count) };
                samples.extend_from_slice(pcm);
            }
            unsafe { capture.ReleaseBuffer(frames)? };
        }
        let wanted = samples_in(checks[next]);
        let late = Instant::now() >= deadline;
        if samples.len() >= wanted || late {
            next += 1;
            let so_far = downsample(&samples[..wanted.min(samples.len())]);
            if heard(&so_far) || late {
                break;
            }
        }
    }
    unsafe { client.Stop().ok() };
    Ok(())
}

/// Interleaved stereo at [`RATE`] to mono at [`SAMPLE_RATE`]: mixed, then cut
/// off below the new Nyquist so nothing folds into the bands Shazam reads.
fn downsample(stereo: &[i16]) -> Vec<i16> {
    const STEP: usize = (RATE / SAMPLE_RATE) as usize;
    const TAPS: usize = 31;
    let mono: Vec<f32> = stereo
        .as_chunks::<{ CHANNELS as usize }>()
        .0
        .iter()
        .map(|frame| frame.iter().map(|&s| s as f32).sum::<f32>() / CHANNELS as f32)
        .collect();
    // Windowed sinc, cut off at 7 kHz.
    let cutoff = 7_000. / RATE as f32;
    let middle = (TAPS / 2) as f32;
    let mut taps: Vec<f32> = (0..TAPS)
        .map(|n| {
            let x = n as f32 - middle;
            let sinc = if x == 0. {
                2. * cutoff
            } else {
                (2. * std::f32::consts::PI * cutoff * x).sin() / (std::f32::consts::PI * x)
            };
            let hamming =
                0.54 - 0.46 * (2. * std::f32::consts::PI * n as f32 / (TAPS - 1) as f32).cos();
            sinc * hamming
        })
        .collect();
    let gain: f32 = taps.iter().sum();
    taps.iter_mut().for_each(|tap| *tap /= gain);
    (0..mono.len().saturating_sub(TAPS))
        .step_by(STEP)
        .map(|start| {
            let value: f32 = taps
                .iter()
                .zip(&mono[start..])
                .map(|(tap, s)| tap * s)
                .sum();
            value.clamp(i16::MIN as f32, i16::MAX as f32) as i16
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, seconds: f32) -> Vec<i16> {
        (0..(RATE as f32 * seconds) as usize)
            .flat_map(|n| {
                let s = (2. * std::f32::consts::PI * hz * n as f32 / RATE as f32).sin() * 10_000.;
                [s as i16; CHANNELS as usize]
            })
            .collect()
    }

    fn peak(samples: &[i16]) -> i16 {
        samples.iter().map(|s| s.saturating_abs()).max().unwrap()
    }

    #[test]
    fn downsampling_keeps_what_shazam_hears_and_drops_what_would_fold() {
        let heard = downsample(&tone(1_000., 1.));
        assert!((15_900..16_000).contains(&heard.len()));
        assert!(peak(&heard) > 9_000);
        // 12 kHz would fold to 4 kHz, inside Shazam's top band.
        assert!(peak(&downsample(&tone(12_000., 1.))) < 1_000);
    }
}
