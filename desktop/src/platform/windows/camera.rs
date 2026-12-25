use std::ptr;
use std::slice;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_ACCESSDENIED, RPC_E_CHANGED_MODE};
use windows::Win32::Media::MediaFoundation::{
    IMFActivate, IMFMediaSource, IMFSample, IMFSourceReader, MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK, MF_E_HW_MFT_FAILED_START_STREAMING, MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED, MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED, MF_MT_FRAME_SIZE,
    MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_VERSION, MFCreateAttributes,
    MFCreateMediaType, MFCreateSourceReaderFromMediaSource, MFEnumDeviceSources, MFMediaType_Video, MFSTARTUP_NOSOCKET, MFShutdown, MFStartup, MFVideoFormat_NV12,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::core::{Error, GUID, PWSTR, Result};

use crate::camera::{Picture, Pixels, Source, Trouble, Viewer, picture};

const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const FIRST_PICTURE: Duration = Duration::from_secs(8);

struct MediaFoundation {
    uninitialize: bool,
}

impl MediaFoundation {
    fn start() -> Result<Self> {
        let entered = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if entered.is_err() && entered != RPC_E_CHANGED_MODE {
            return Err(entered.into());
        }
        let started = Self { uninitialize: entered.is_ok() };
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) }?;
        Ok(started)
    }
}

impl Drop for MediaFoundation {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            if self.uninitialize {
                CoUninitialize();
            }
        }
    }
}

struct Device {
    activate: IMFActivate,
    source: Source,
}

fn devices() -> Result<Vec<Device>> {
    unsafe {
        let mut wanted = None;
        MFCreateAttributes(&mut wanted, 1)?;
        let wanted = wanted.ok_or_else(Error::empty)?;
        wanted.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;
        let (mut list, mut count) = (ptr::null_mut::<Option<IMFActivate>>(), 0);
        MFEnumDeviceSources(&wanted, &mut list, &mut count)?;
        let found: Vec<IMFActivate> = (0..count as usize).filter_map(|index| list.add(index).read()).collect();
        CoTaskMemFree(Some(list.cast_const().cast()));
        Ok(found
            .into_iter()
            .filter_map(|activate| {
                let id = text(&activate, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK)?;
                let name = text(&activate, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME).unwrap_or_else(|| id.clone());
                Some(Device { activate, source: Source { id, name } })
            })
            .collect())
    }
}

fn text(device: &IMFActivate, key: &GUID) -> Option<String> {
    let (mut value, mut length) = (PWSTR::null(), 0);
    unsafe {
        device.GetAllocatedString(key, &mut value, &mut length).ok()?;
        let text = value.to_string().ok();
        CoTaskMemFree(Some(value.0.cast_const().cast()));
        text
    }
}

fn trouble(error: Error) -> Trouble {
    match error.code() {
        E_ACCESSDENIED => Trouble::Refused,
        MF_E_HW_MFT_FAILED_START_STREAMING | MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED => Trouble::Busy,
        MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED => Trouble::Missing,
        _ => Trouble::Failed(error.to_string()),
    }
}

pub fn present() -> bool {
    MediaFoundation::start().and_then(|_running| devices()).is_ok_and(|found| !found.is_empty())
}

pub fn watch(chosen: &str, viewer: &dyn Viewer) -> std::result::Result<(), Trouble> {
    let _running = MediaFoundation::start().map_err(trouble)?;
    let found = devices().map_err(trouble)?;
    let Some(device) = found.iter().find(|device| device.source.id == chosen).or_else(|| found.first()) else {
        return Err(Trouble::Missing);
    };
    viewer.sources(found.iter().map(|device| device.source.clone()).collect(), &device.source.id);
    let shown = show(device, viewer);
    unsafe {
        let _ = device.activate.ShutdownObject();
    }
    shown
}

fn show(device: &Device, viewer: &dyn Viewer) -> std::result::Result<(), Trouble> {
    let reader = reader(&device.activate).map_err(trouble)?;
    let mut size = frame_size(&reader).map_err(trouble)?;
    let mut last = Instant::now();
    while !viewer.stopped() {
        let (mut flags, mut sample) = (0, None);
        unsafe { reader.ReadSample(STREAM, 0, None, Some(&mut flags), None, Some(&mut sample)) }.map_err(trouble)?;
        if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
            size = frame_size(&reader).map_err(trouble)?;
        }
        if let Some(taken) = sample.and_then(|sample| frame(&sample, size)) {
            last = Instant::now();
            viewer.show(taken);
        } else if last.elapsed() > FIRST_PICTURE {
            eprintln!("The camera {} sent no picture", device.source.name);
            return Err(Trouble::Busy);
        }
    }
    Ok(())
}

fn reader(device: &IMFActivate) -> Result<IMFSourceReader> {
    unsafe {
        let source: IMFMediaSource = device.ActivateObject()?;
        let mut options = None;
        MFCreateAttributes(&mut options, 1)?;
        let options = options.ok_or_else(Error::empty)?;
        options.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
        let reader = MFCreateSourceReaderFromMediaSource(&source, &options)?;
        let format = MFCreateMediaType()?;
        format.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        format.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        reader.SetCurrentMediaType(STREAM, None, &format)?;
        Ok(reader)
    }
}

fn frame_size(reader: &IMFSourceReader) -> Result<(usize, usize)> {
    let packed = unsafe { reader.GetCurrentMediaType(STREAM)?.GetUINT64(&MF_MT_FRAME_SIZE)? };
    Ok(((packed >> 32) as usize, (packed & 0xffff_ffff) as usize))
}

fn frame(sample: &IMFSample, (width, height): (usize, usize)) -> Option<Picture> {
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer().ok()?;
        let (mut data, mut length) = (ptr::null_mut(), 0);
        buffer.Lock(&mut data, None, Some(&mut length)).ok()?;
        let taken = picture(Pixels::Nv12, width, height, &[(slice::from_raw_parts(data, length as usize), width)]);
        let _ = buffer.Unlock();
        taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looking_for_cameras_works_with_and_without_one() {
        let _running = MediaFoundation::start().unwrap();
        let found = devices().unwrap();
        assert!(found.iter().all(|device| !device.source.id.is_empty() && !device.source.name.is_empty()));
        assert_eq!(present(), !found.is_empty());
    }
}
