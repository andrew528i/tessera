#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

const READ_EVERY: Duration = Duration::from_millis(120);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pixels {
    Yuyv,
    Nv12,
    I420,
    Rgb,
    Bgr,
    Rgbx,
    Bgrx,
    Grey,
    Jpeg,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Source {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    Missing,
    Refused,
    Busy,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Report {
    Sources { sources: Vec<Source>, current: String },
    Live,
    Code(String),
    Trouble(Trouble),
}

pub trait Viewer {
    fn stopped(&self) -> bool;
    fn sources(&self, sources: Vec<Source>, current: &str);
    fn show(&self, picture: Picture);
}

struct Latest {
    serial: u64,
    picture: Option<Picture>,
}

static LATEST: Mutex<Latest> = Mutex::new(Latest { serial: 0, picture: None });
static WATCHES: AtomicU64 = AtomicU64::new(0);

fn latest() -> MutexGuard<'static, Latest> {
    LATEST.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn newer(seen: u64) -> Option<(u64, Picture)> {
    let latest = latest();
    (latest.serial != seen).then(|| latest.picture.clone().map(|picture| (latest.serial, picture))).flatten()
}

pub struct Camera {
    stop: Arc<AtomicBool>,
}

struct Watch {
    id: u64,
    stop: Arc<AtomicBool>,
    live: AtomicBool,
    tell: Arc<dyn Fn(Report) + Send + Sync>,
}

impl Viewer for Watch {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn sources(&self, sources: Vec<Source>, current: &str) {
        (self.tell)(Report::Sources { sources, current: current.to_owned() });
    }

    fn show(&self, picture: Picture) {
        if self.stopped() || self.id != WATCHES.load(Ordering::Relaxed) {
            return;
        }
        let mut latest = latest();
        latest.serial += 1;
        latest.picture = Some(picture);
        drop(latest);
        if !self.live.swap(true, Ordering::Relaxed) {
            (self.tell)(Report::Live);
        }
    }
}

impl Camera {
    pub fn open(chosen: String, tell: impl Fn(Report) + Send + Sync + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let tell: Arc<dyn Fn(Report) + Send + Sync> = Arc::new(tell);
        let id = WATCHES.fetch_add(1, Ordering::Relaxed) + 1;
        latest().picture = None;
        let watch = Watch { id, stop: stop.clone(), live: AtomicBool::new(false), tell: tell.clone() };
        let (read, reader) = (stop.clone(), tell.clone());
        thread::spawn(move || read_codes(&read, reader.as_ref()));
        thread::spawn(move || {
            let ended = crate::platform::camera::watch(&chosen, &watch);
            if let Err(trouble) = ended
                && !watch.stopped()
            {
                watch.stop.store(true, Ordering::Relaxed);
                tell(Report::Trouble(trouble));
            }
            if watch.id == WATCHES.load(Ordering::Relaxed) {
                latest().picture = None;
            }
        });
        Self { stop }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn read_codes(stop: &AtomicBool, tell: &(dyn Fn(Report) + Send + Sync)) {
    let mut seen = 0;
    let mut told = None;
    while !stop.load(Ordering::Relaxed) {
        thread::sleep(READ_EVERY);
        let Some((serial, picture)) = newer(seen) else {
            continue;
        };
        seen = serial;
        if let Some(text) = code(&picture)
            && told.as_ref() != Some(&text)
            && !stop.load(Ordering::Relaxed)
        {
            told = Some(text.clone());
            tell(Report::Code(text));
        }
    }
}

pub fn code(picture: &Picture) -> Option<String> {
    let grey: Vec<u8> = picture.rgb.chunks_exact(3).map(|pixel| ((u32::from(pixel[0]) * 77 + u32::from(pixel[1]) * 150 + u32::from(pixel[2]) * 29) >> 8) as u8).collect();
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(picture.width, picture.height, |x, y| grey[y * picture.width + x]);
    prepared.detect_grids().iter().find_map(|grid| grid.decode().ok().map(|(_, text)| text))
}

pub fn picture(pixels: Pixels, width: usize, height: usize, planes: &[(&[u8], usize)]) -> Option<Picture> {
    let (first, stride) = *planes.first()?;
    if pixels == Pixels::Jpeg {
        let decoded = image::load_from_memory_with_format(first, image::ImageFormat::Jpeg).ok()?.into_rgb8();
        return Some(Picture { width: decoded.width() as usize, height: decoded.height() as usize, rgb: decoded.into_raw() });
    }
    if width == 0 || height == 0 {
        return None;
    }
    let bytes = match pixels {
        Pixels::Yuyv => 2,
        Pixels::Rgb | Pixels::Bgr => 3,
        Pixels::Rgbx | Pixels::Bgrx => 4,
        _ => 1,
    };
    let stride = if stride == 0 { width * bytes } else { stride };
    if stride < width * bytes || first.len() < stride * (height - 1) + width * bytes {
        return None;
    }
    let half = height.div_ceil(2);
    let plane = |index: usize, offset: usize, own: usize, needed: usize| -> Option<(&[u8], usize)> {
        let (data, stride) = match planes.get(index) {
            Some((data, stride)) => (*data, if *stride == 0 { own } else { *stride }),
            None => (first.get(offset..)?, own),
        };
        (stride >= needed && data.len() >= stride * (half - 1) + needed).then_some((data, stride))
    };
    let chroma = match pixels {
        Pixels::Nv12 => {
            let (data, step) = plane(1, stride * height, stride, width.div_ceil(2) * 2)?;
            Some([(data, step, 2, 0), (data, step, 2, 1)])
        }
        Pixels::I420 => {
            let own = stride.div_ceil(2);
            let (blue, blue_step) = plane(1, stride * height, own, width.div_ceil(2))?;
            let (red, red_step) = plane(2, stride * height + own * half, own, width.div_ceil(2))?;
            Some([(blue, blue_step, 1, 0), (red, red_step, 1, 0)])
        }
        _ => None,
    };
    let mut rgb = Vec::with_capacity(width * height * 3);
    for y in 0..height {
        let row = &first[y * stride..];
        for x in 0..width {
            let pixel = match pixels {
                Pixels::Rgb => [row[x * 3], row[x * 3 + 1], row[x * 3 + 2]],
                Pixels::Bgr => [row[x * 3 + 2], row[x * 3 + 1], row[x * 3]],
                Pixels::Rgbx => [row[x * 4], row[x * 4 + 1], row[x * 4 + 2]],
                Pixels::Bgrx => [row[x * 4 + 2], row[x * 4 + 1], row[x * 4]],
                Pixels::Grey | Pixels::Jpeg => [row[x]; 3],
                Pixels::Yuyv => {
                    let pair = x / 2 * 4;
                    let end = width * 2;
                    let red = if pair + 3 < end { row[pair + 3] } else { 128 };
                    colour(row[x * 2], row[pair + 1], red)
                }
                Pixels::Nv12 | Pixels::I420 => {
                    let [(blue, blue_step, blue_size, blue_at), (red, red_step, red_size, red_at)] = chroma?;
                    colour(row[x], blue[y / 2 * blue_step + x / 2 * blue_size + blue_at], red[y / 2 * red_step + x / 2 * red_size + red_at])
                }
            };
            rgb.extend_from_slice(&pixel);
        }
    }
    Some(Picture { width, height, rgb })
}

fn colour(light: u8, blue: u8, red: u8) -> [u8; 3] {
    let light = (i32::from(light) - 16) * 298;
    let (blue, red) = (i32::from(blue) - 128, i32::from(red) - 128);
    let clamp = |value: i32| ((value + 128) >> 8).clamp(0, 255) as u8;
    [clamp(light + 409 * red), clamp(light - 100 * blue - 208 * red), clamp(light + 516 * blue)]
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: &str = "TESSERA://JOIN/AFYXOYLTONSXEZLUFZXW4ZJAORSXG5BAMNXWIZJAORUGC5BANFZSAYLMNVXXG5BAMFZSA3DPNZTSAYLTEB2GQZJAOJSWC3BAN5XGKLROFYXC4LROFYXC4LROFY";

    fn grey_code() -> (usize, Vec<u8>) {
        let rows = crate::qr::matrix(LINK);
        let scale = 5;
        let side = rows.len() * scale / 2 * 2;
        let grey = (0..side * side).map(|index| if rows[index / side / scale][index % side / scale] { 16 } else { 235 }).collect();
        (side, grey)
    }

    #[test]
    fn a_code_is_read_from_every_pixel_format_a_camera_may_send() {
        let (side, grey) = grey_code();
        let wide = side + 6;
        let padded = |bytes: &dyn Fn(u8) -> Vec<u8>| -> Vec<u8> {
            let size = bytes(0).len();
            grey.chunks(side).flat_map(|row| row.iter().flat_map(|light| bytes(*light)).chain(vec![0; (wide - side) * size]).collect::<Vec<u8>>()).collect()
        };
        let neutral = vec![128; wide * side];
        for (pixels, size, data) in [
            (Pixels::Grey, 1, padded(&|light| vec![light])),
            (Pixels::Rgb, 3, padded(&|light| vec![light; 3])),
            (Pixels::Bgrx, 4, padded(&|light| vec![light, light, light, 0])),
            (Pixels::Yuyv, 2, padded(&|light| vec![light, 128])),
            (Pixels::Nv12, 1, [padded(&|light| vec![light]), neutral.clone()].concat()),
            (Pixels::I420, 1, [padded(&|light| vec![light]), neutral.clone()].concat()),
        ] {
            let seen = picture(pixels, side, side, &[(&data, wide * size)]).unwrap_or_else(|| panic!("{pixels:?}"));
            assert_eq!((seen.width, seen.height, seen.rgb.len()), (side, side, side * side * 3));
            assert_eq!(code(&seen).as_deref(), Some(LINK), "{pixels:?}");
        }
        let split = picture(Pixels::Nv12, side, side, &[(&padded(&|light| vec![light]), wide), (&neutral, wide)]).unwrap();
        assert_eq!(code(&split).as_deref(), Some(LINK), "planes in separate buffers");
        let mut jpeg = std::io::Cursor::new(Vec::new());
        image::GrayImage::from_raw(side as u32, side as u32, grey).unwrap().write_to(&mut jpeg, image::ImageFormat::Jpeg).unwrap();
        assert_eq!(code(&picture(Pixels::Jpeg, 0, 0, &[(jpeg.get_ref(), 0)]).unwrap()).as_deref(), Some(LINK));
    }

    #[test]
    fn colours_survive_and_short_frames_are_dropped() {
        assert_eq!(colour(16, 128, 128), [0, 0, 0]);
        assert_eq!(colour(235, 128, 128), [255, 255, 255]);
        let [red, green, blue] = colour(81, 90, 240);
        assert!(red > 250 && green < 5 && blue < 5, "red stays red");
        for pixels in [Pixels::Yuyv, Pixels::Nv12, Pixels::I420, Pixels::Rgb, Pixels::Bgrx, Pixels::Grey, Pixels::Jpeg] {
            assert_eq!(picture(pixels, 64, 64, &[(&[0; 100], 0)]), None, "{pixels:?}");
            assert_eq!(picture(pixels, 64, 64, &[]), None);
        }
        assert_eq!(code(&Picture { width: 32, height: 32, rgb: vec![200; 32 * 32 * 3] }), None);
    }
}
