use std::io;
use std::path::PathBuf;
use std::ptr;

use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY,
    SelectObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN};

pub fn screens() -> io::Result<PathBuf> {
    let [left, top, width, height] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|metric| unsafe { GetSystemMetrics(metric) });
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let copied = unsafe {
        let screen = GetDC(ptr::null_mut());
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let previous = SelectObject(memory, bitmap);
        let drawn = BitBlt(memory, 0, 0, width, height, screen, left, top, SRCCOPY | CAPTUREBLT);
        SelectObject(memory, previous);
        let mut format = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let lines = GetDIBits(memory, bitmap, 0, height as u32, pixels.as_mut_ptr().cast(), &mut format, DIB_RGB_COLORS);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(ptr::null_mut(), screen);
        drawn != 0 && lines == height
    };
    if !copied {
        return Err(io::Error::last_os_error());
    }
    let grey: Vec<u8> = pixels.chunks_exact(4).map(|pixel| ((u32::from(pixel[0]) + 6 * u32::from(pixel[1]) + 3 * u32::from(pixel[2])) / 10) as u8).collect();
    let path = std::env::temp_dir().join(format!("tessera-screen-{}.png", tessera_core::Id::random().map_err(io::Error::other)?));
    let file = tessera_core::files::create_private(&path, true)?;
    let encoder = image::codecs::png::PngEncoder::new(file);
    image::ImageEncoder::write_image(encoder, &grey, width as u32, height as u32, image::ExtendedColorType::L8).map_err(io::Error::other)?;
    Ok(path)
}
