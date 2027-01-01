// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The speakers, through WASAPI. (Linux has its own in linux/speakers.rs.)

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::WAVE_FORMAT_EXTENSIBLE;
use windows::Win32::Media::Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::core::{HSTRING, Result as WinResult, w};

pub struct Output {
    client: IAudioClient,
    render: IAudioRenderClient,
    /// The system's own volume for this sound. Some devices don't have one that works: then it's `gain`.
    volume: Option<IAudioStreamVolume>,
    /// What Yield turns the sound down to by itself.
    gain: f32,
    event: HANDLE,
    frames: u32,
    pub rate: u32,
    pub id: String,
    /// Seconds from here to the ear, on top of what waits.
    pub delay: f64,
    pub running: bool,
    pub set_volume: f32,
    /// What waits and is louder than full scale: until which sample, and how loud.
    pub peaks: std::collections::VecDeque<(u64, f32)>,
}

/// The thread that hands over the sound goes before others.
pub fn ready_thread() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mut task = 0;
        let _ = AvSetMmThreadCharacteristicsW(w!("Audio"), &mut task);
    }
}

fn plain(e: windows::core::Error) -> String {
    e.to_string()
}

impl Output {
    pub fn open(device: Option<&str>, rate: u32) -> Result<Output, String> {
        open(device, rate).map_err(plain)
    }

    pub fn stop(&mut self) {
        unsafe { let _ = self.client.Stop(); }
    }

    /// Forgets what waits.
    pub fn reset(&mut self) {
        unsafe { let _ = self.client.Reset(); }
    }

    pub fn start(&mut self) -> Result<(), String> {
        unsafe { self.client.Start() }.map_err(plain)
    }

    /// (A volume that can't be set is no reason not to play. It used to count as speakers that went away: some devices, mostly
    /// ones with virtual surround, want another number of volumes than the two sides of a song. Every song stood still at 0:00.)
    pub fn volume(&mut self, v: f32) -> Result<(), String> {
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 1.0 };
        let set = |s: &IAudioStreamVolume| unsafe {
            let n = s.GetChannelCount()?.clamp(1, 32) as usize;
            s.SetAllVolumes(&vec![v; n])
        };
        match self.volume.as_ref().map(set) {
            Some(Ok(())) => self.gain = 1.0,
            tried => {
                if let Some(Err(e)) = tried {
                    // (Speakers that are really gone say so to whatever is asked next.)
                    crate::store::log(&format!("audio: the system's volume doesn't work here, so it's done in Yield: {e}"));
                    self.volume = None;
                }
                self.gain = v;
            }
        }
        Ok(())
    }

    /// How many samples (of each side) were handed over and not heard yet.
    pub fn waiting(&mut self) -> Result<u32, String> {
        unsafe { self.client.GetCurrentPadding() }.map_err(plain)
    }

    /// How many more there's room for.
    pub fn room(&self, waiting: u32) -> usize {
        (self.frames - waiting) as usize
    }

    pub fn write(&mut self, stereo: &[f32]) -> Result<(), String> {
        let n = stereo.len() as u32 / 2;
        unsafe {
            let to = self.render.GetBuffer(n).map_err(plain)?;
            if self.gain == 1.0 {
                std::ptr::copy_nonoverlapping(stereo.as_ptr(), to as *mut f32, stereo.len());
            } else {
                std::slice::from_raw_parts_mut(to as *mut f32, stereo.len()).iter_mut().zip(stereo).for_each(|(t, s)| *t = s * self.gain);
            }
            self.render.ReleaseBuffer(n, 0).map_err(plain)
        }
    }

    /// Until there's room again.
    pub fn wait(&self) {
        unsafe { WaitForSingleObject(self.event, 60) };
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
            let _ = windows::Win32::Foundation::CloseHandle(self.event);
        }
    }
}

fn devices() -> WinResult<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn id_of(d: &IMMDevice) -> String {
    unsafe {
        d.GetId().map_or(String::new(), |p| {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            s
        })
    }
}

/// The speakers and headphones there are: (id, name).
pub fn outputs() -> Vec<(String, String)> {
    let list = || -> WinResult<Vec<(String, String)>> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let all = devices()?.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut out = Vec::new();
            for i in 0..all.GetCount()? {
                let d = all.Item(i)?;
                let name = d.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?.to_string();
                out.push((id_of(&d), name));
            }
            Ok(out)
        }
    };
    list().unwrap_or_default()
}

fn open(device: Option<&str>, rate: u32) -> WinResult<Output> {
    unsafe {
        let all = devices()?;
        let picked = device.and_then(|id| all.GetDevice(&HSTRING::from(id)).ok()).filter(|d| d.GetState().is_ok_and(|s| s == DEVICE_STATE_ACTIVE));
        let device = match picked {
            Some(d) => d,
            None => all.GetDefaultAudioEndpoint(eRender, eMultimedia)?,
        };
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let format = WAVEFORMATEXTENSIBLE {
            Format: WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_EXTENSIBLE as u16,
                nChannels: 2,
                nSamplesPerSec: rate,
                nAvgBytesPerSec: rate * 8,
                nBlockAlign: 8,
                wBitsPerSample: 32,
                cbSize: 22,
            },
            Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: 32 },
            dwChannelMask: 3,
            SubFormat: KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
        };
        // Windows converts to what the speakers want, in good quality.
        let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &format.Format, None)?;
        let event = CreateEventW(None, false, false, None)?;
        client.SetEventHandle(event)?;
        Ok(Output {
            frames: client.GetBufferSize()?,
            render: client.GetService()?,
            volume: client.GetService().ok(),
            gain: 1.0,
            delay: client.GetStreamLatency().unwrap_or(0) as f64 / 1e7,
            id: id_of(&device),
            client,
            event,
            rate,
            running: false,
            set_volume: -1.0,
            peaks: Default::default(),
        })
    }
}

pub fn default_id() -> Option<String> {
    unsafe { devices().ok()?.GetDefaultAudioEndpoint(eRender, eMultimedia).ok().map(|d| id_of(&d)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether sound that's louder than full scale survives until the system has turned it down: some drivers' own effects come
    /// before that. Plays a tone nobody can hear, and listens to what arrives.
    #[test]
    #[ignore]
    fn louder_than_full_scale() {
        ready_thread();
        // (The last one is cut off here, to see that this would be noticed.)
        for (loud, cut) in [(0.5f32, 9.0f32), (4.0, 9.0), (8.0, 9.0), (4.0, 1.0)] {
            let mut o = Output::open(None, 48000).unwrap();
            let v = 1.0e-4f32;
            o.volume(v / loud).unwrap();
            let heard = unsafe {
                let device = devices().unwrap().GetDefaultAudioEndpoint(eRender, eMultimedia).unwrap();
                let c: IAudioClient = device.Activate(CLSCTX_ALL, None).unwrap();
                let format = c.GetMixFormat().unwrap();
                let (n, rate) = ((*format).nChannels as usize, (*format).nSamplesPerSec as f64);
                c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 5_000_000, 0, format, None).unwrap();
                let get: IAudioCaptureClient = c.GetService().unwrap();
                let (mut at, mut out) = (0u64, Vec::<f32>::new());
                let mut feed = |o: &mut Output| {
                    let w = o.waiting().unwrap();
                    let block: Vec<f32> = (0..o.room(w)).flat_map(|_| { at += 1; [((std::f64::consts::TAU * 7000.0 * at as f64 / 48000.0).sin() as f32 * loud).clamp(-cut, cut); 2] }).collect();
                    o.write(&block).unwrap();
                };
                feed(&mut o);
                o.start().unwrap();
                c.Start().unwrap();
                let since = std::time::Instant::now();
                while since.elapsed().as_millis() < 2500 {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                    feed(&mut o);
                    while get.GetNextPacketSize().unwrap() > 0 {
                        let (mut p, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                        get.GetBuffer(&mut p, &mut frames, &mut flags, None, None).unwrap();
                        let all = std::slice::from_raw_parts(p as *const f32, frames as usize * n);
                        out.extend(all.iter().step_by(n));
                        get.ReleaseBuffer(frames).unwrap();
                    }
                }
                c.Stop().unwrap();
                (out, rate)
            };
            let (s, rate) = heard;
            let s = &s[s.len() / 3..];
            let part = |hz: f64| {
                let (mut re, mut im) = (0.0, 0.0);
                for (i, x) in s.iter().enumerate() {
                    let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / s.len() as f64).cos();
                    let (sin, cos) = (std::f64::consts::TAU * hz * i as f64 / rate).sin_cos();
                    (re, im) = (re + *x as f64 * w * cos, im + *x as f64 * w * sin);
                }
                (re * re + im * im).sqrt() * 4.0 / s.len() as f64
            };
            // (Other music may be playing: up there it has nothing. A third of the tone's own pitch only comes from something that cuts it off.)
            println!("{loud} (cut at {cut}): its third at 21 kHz {:.1} % of the tone; next to it {:.1} % ({} samples at {rate})", 100.0 * part(21000.0) / v as f64, 100.0 * part(20900.0) / v as f64, s.len());
        }
    }

    /// On the real speakers of this PC, without a sound. (Where there are none, there's nothing to test.)
    #[test]
    fn plays_with_and_without_the_systems_volume() {
        ready_thread();
        let Ok(mut o) = Output::open(None, 48000) else { return };
        for v in [0.0, 0.3, 1.0, 7.0, f32::NAN] {
            o.volume(v).unwrap();
            assert!(o.volume.is_some() && o.gain == 1.0, "{v}");
        }
        o.volume = None;
        o.volume(0.0).unwrap();
        assert_eq!(o.gain, 0.0);
        let waits = o.waiting().unwrap();
        let room = o.room(waits);
        assert!(room > 0);
        o.write(&vec![0.5; room * 2]).unwrap(); // (times nothing: silence)
        o.start().unwrap();
        o.wait();
        std::thread::sleep(std::time::Duration::from_millis(60));
        assert!((o.waiting().unwrap() as usize) < room, "nothing was played");
    }
}
