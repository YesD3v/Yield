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
    volume: IAudioStreamVolume,
    event: HANDLE,
    frames: u32,
    pub rate: u32,
    pub id: String,
    /// Seconds from here to the ear, on top of what waits.
    pub delay: f64,
    pub running: bool,
    pub set_volume: f32,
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

    pub fn volume(&mut self, v: f32) -> Result<(), String> {
        unsafe { self.volume.SetAllVolumes(&[v, v]) }.map_err(plain)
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
            std::ptr::copy_nonoverlapping(stereo.as_ptr(), to as *mut f32, stereo.len());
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
            volume: client.GetService()?,
            delay: client.GetStreamLatency().unwrap_or(0) as f64 / 1e7,
            id: id_of(&device),
            client,
            event,
            rate,
            running: false,
            set_volume: -1.0,
        })
    }
}

pub fn default_id() -> Option<String> {
    unsafe { devices().ok()?.GetDefaultAudioEndpoint(eRender, eMultimedia).ok().map(|d| id_of(&d)) }
}
