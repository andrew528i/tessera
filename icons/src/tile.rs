use image::imageops::{self, FilterType};
use image::{Rgba, RgbaImage};

pub const SIZE: u32 = 192;
pub const CORNER: f32 = 0.28;
const GLYPH_SHARE: f32 = 0.62;
const VISIBLE: u8 = 32;
const BORDER_OPAQUE: u8 = 240;
const CRISP_SCALE: f32 = 2.0;
const LIGHT_TILE: Rgba<u8> = Rgba([0xf2, 0xf3, 0xf5, 255]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Area {
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
}

impl Area {
    fn width(&self) -> u32 {
        self.right - self.left
    }

    fn height(&self) -> u32 {
        self.bottom - self.top
    }
}

pub fn app_tile(source: &RgbaImage) -> RgbaImage {
    let (width, height) = source.dimensions();
    let scale = SIZE as f32 / width.max(height) as f32;
    let drawn_width = ((width as f32 * scale).round() as u32).clamp(1, SIZE);
    let drawn_height = ((height as f32 * scale).round() as u32).clamp(1, SIZE);
    let fitted = if (width, height) == (drawn_width, drawn_height) {
        source.clone()
    } else {
        let reduced = imageops::resize(&premultiplied(source), drawn_width, drawn_height, FilterType::CatmullRom);
        unpremultiplied(&reduced)
    };
    let mut canvas = RgbaImage::from_pixel(SIZE, SIZE, Rgba([0, 0, 0, 0]));
    let left = (SIZE - drawn_width) / 2;
    let top = (SIZE - drawn_height) / 2;
    for (x, y, pixel) in fitted.enumerate_pixels() {
        canvas.put_pixel(left + x, top + y, *pixel);
    }
    rounded(&canvas)
}

fn rounded(source: &RgbaImage) -> RgbaImage {
    let side = source.width() as f32;
    let radius = side * CORNER;
    let mut rounded = source.clone();
    for (x, y, pixel) in rounded.enumerate_pixels_mut() {
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let dx = (radius - px).max(px - (side - radius)).max(0.0);
        let dy = (radius - py).max(py - (side - radius)).max(0.0);
        let coverage = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
        pixel[3] = (pixel[3] as f32 * coverage).round() as u8;
    }
    rounded
}

fn unpremultiplied(image: &RgbaImage) -> RgbaImage {
    let mut copy = image.clone();
    for pixel in copy.pixels_mut() {
        let alpha = u32::from(pixel[3]);
        if alpha > 0 && alpha < 255 {
            for channel in 0..3 {
                pixel[channel] = (u32::from(pixel[channel]) * 255 / alpha).min(255) as u8;
            }
        }
    }
    copy
}

pub fn opaque(source: &RgbaImage) -> bool {
    let (width, height) = source.dimensions();
    if width == 0 || height == 0 {
        return false;
    }
    let ring = (0..width).map(|x| (x, 0)).chain((0..width).map(|x| (x, height - 1))).chain((0..height).map(|y| (0, y))).chain((0..height).map(|y| (width - 1, y)));
    ring.into_iter().all(|(x, y)| source.get_pixel(x, y)[3] >= BORDER_OPAQUE)
}

pub fn tile(source: &RgbaImage) -> RgbaImage {
    let whole = Area { left: 0, top: 0, right: source.width(), bottom: source.height() };
    if opaque(source) {
        return draw(source, whole, 1.0, LIGHT_TILE);
    }
    let glyph = bounds(source, whole).unwrap_or(whole);
    draw(source, glyph, GLYPH_SHARE, LIGHT_TILE)
}

fn draw(source: &RgbaImage, glyph: Area, share: f32, fill: Rgba<u8>) -> RgbaImage {
    let mut tile = RgbaImage::from_pixel(SIZE, SIZE, fill);
    let longest = glyph.width().max(glyph.height()) as f32;
    let fitted = SIZE as f32 * share / longest;
    let pixelated = fitted >= CRISP_SCALE;
    let scale = if pixelated { fitted.floor() } else { fitted };
    let drawn_width = ((glyph.width() as f32 * scale).round() as u32).clamp(1, SIZE);
    let drawn_height = ((glyph.height() as f32 * scale).round() as u32).clamp(1, SIZE);
    let mut part = premultiplied(&imageops::crop_imm(source, glyph.left, glyph.top, glyph.width(), glyph.height()).to_image());
    part = imageops::resize(&part, drawn_width, drawn_height, if pixelated { FilterType::Nearest } else { FilterType::CatmullRom });
    let left = (SIZE - drawn_width) / 2;
    let top = (SIZE - drawn_height) / 2;
    for (x, y, pixel) in part.enumerate_pixels() {
        if left + x >= SIZE || top + y >= SIZE {
            continue;
        }
        let under = tile.get_pixel_mut(left + x, top + y);
        let covered = 255 - u32::from(pixel[3]);
        for channel in 0..3 {
            under[channel] = (u32::from(pixel[channel]) + u32::from(under[channel]) * covered / 255).min(255) as u8;
        }
    }
    tile
}

fn premultiplied(image: &RgbaImage) -> RgbaImage {
    let mut copy = image.clone();
    for pixel in copy.pixels_mut() {
        let alpha = u32::from(pixel[3]);
        for channel in 0..3 {
            pixel[channel] = (u32::from(pixel[channel]) * alpha / 255) as u8;
        }
    }
    copy
}

fn bounds(source: &RgbaImage, area: Area) -> Option<Area> {
    let mut found: Option<Area> = None;
    for y in area.top..area.bottom {
        for x in area.left..area.right {
            if source.get_pixel(x, y)[3] < VISIBLE {
                continue;
            }
            found = Some(match found {
                None => Area { left: x, top: y, right: x + 1, bottom: y + 1 },
                Some(seen) => Area { left: seen.left.min(x), top: seen.top.min(y), right: seen.right.max(x + 1), bottom: seen.bottom.max(y + 1) },
            });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLEAR: Rgba<u8> = Rgba([0, 0, 0, 0]);
    const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);
    const BLACK: Rgba<u8> = Rgba([0, 0, 0, 255]);

    fn rgb(red: u8, green: u8, blue: u8) -> Rgba<u8> {
        Rgba([red, green, blue, 255])
    }

    fn canvas(size: u32, background: Rgba<u8>) -> RgbaImage {
        RgbaImage::from_pixel(size, size, background)
    }

    fn square(image: &mut RgbaImage, left: u32, top: u32, right: u32, bottom: u32, color: Rgba<u8>) {
        for y in top..bottom {
            for x in left..right {
                image.put_pixel(x, y, color);
            }
        }
    }

    #[test]
    fn an_app_picture_is_fitted_and_clipped_without_stretching() {
        let wide = RgbaImage::from_pixel(64, 32, Rgba([88, 204, 2, 255]));
        let tile = app_tile(&wide);
        assert_eq!(tile.dimensions(), (SIZE, SIZE));
        assert_eq!(tile.get_pixel(96, 10)[3], 0, "a wide picture is not stretched to the full height");
        assert_eq!(*tile.get_pixel(96, 96), rgb(88, 204, 2));
        let square = app_tile(&RgbaImage::from_pixel(64, 64, Rgba([88, 204, 2, 255])));
        assert_eq!(square.get_pixel(0, 0)[3], 0, "the corner is clipped");
        assert_eq!(square.get_pixel(SIZE - 1, 0)[3], 0);
        assert_eq!(square.get_pixel(0, SIZE / 2)[3], 255, "the middle of the edge stays");
        assert_eq!(*square.get_pixel(SIZE / 2, SIZE / 2), rgb(88, 204, 2));
    }

    #[test]
    fn an_opaque_square_icon_fills_the_tile_edge_to_edge() {
        let orange = rgb(255, 153, 0);
        let mut icon = canvas(96, WHITE);
        square(&mut icon, 36, 44, 60, 52, BLACK);
        let rendered = tile(&icon);
        assert_eq!(*rendered.get_pixel(4, 4), WHITE, "the opaque icon keeps its own full-bleed background");
        assert_eq!(*rendered.get_pixel(0, 0), WHITE, "there is no margin around an opaque square icon");
        assert_eq!(*rendered.get_pixel(96, 96), BLACK);
        let _ = orange;
        let solid = tile(&canvas(180, rgb(88, 204, 2)));
        assert_eq!(*solid.get_pixel(0, 0), rgb(88, 204, 2));
        assert_eq!(*solid.get_pixel(191, 191), rgb(88, 204, 2));
    }

    #[test]
    fn a_transparent_logo_sits_with_padding_on_the_light_tile() {
        let navy = rgb(23, 26, 33);
        let mut icon = canvas(96, CLEAR);
        square(&mut icon, 24, 24, 72, 72, navy);
        let rendered = tile(&icon);
        assert_eq!(*rendered.get_pixel(0, 0), LIGHT_TILE, "the tile stays light in every theme");
        assert_eq!(*rendered.get_pixel(SIZE / 2, SIZE / 2), navy);
        let visible: Vec<u32> = (0..SIZE).filter(|x| *rendered.get_pixel(*x, SIZE / 2) != LIGHT_TILE).collect();
        assert!(visible.len() <= (SIZE * 7 / 10) as usize, "a transparent logo leaves padding around it");
        assert!(visible.len() >= (SIZE * 4 / 10) as usize);
    }

    #[test]
    fn a_white_logo_is_still_visible_on_the_light_tile() {
        let mut icon = canvas(64, CLEAR);
        square(&mut icon, 16, 16, 48, 48, WHITE);
        let rendered = tile(&icon);
        assert_eq!(*rendered.get_pixel(0, 0), LIGHT_TILE);
        assert_eq!(*rendered.get_pixel(96, 96), WHITE);
    }

    #[test]
    fn a_dark_logo_keeps_its_colour_on_the_light_tile() {
        let mut dark = canvas(64, CLEAR);
        square(&mut dark, 16, 16, 48, 48, BLACK);
        let rendered = tile(&dark);
        assert_eq!(*rendered.get_pixel(4, 4), LIGHT_TILE);
        assert_eq!(*rendered.get_pixel(96, 96), BLACK);
    }

    #[test]
    fn a_tiny_favicon_is_enlarged_in_whole_steps_without_blur() {
        let (red, blue) = (rgb(220, 30, 30), rgb(30, 60, 220));
        let mut icon = canvas(16, red);
        square(&mut icon, 8, 0, 16, 16, blue);
        let rendered = tile(&icon);
        let seen: Vec<Rgba<u8>> = (0..SIZE).map(|x| *rendered.get_pixel(x, 96)).filter(|pixel| *pixel != LIGHT_TILE).collect();
        assert!(seen.iter().all(|pixel| *pixel == red || *pixel == blue), "no blended pixels between the two halves");
        assert_eq!(seen.len() % 16, 0, "the favicon is scaled by a whole number");
        assert!(seen.len() > 16 * 2);
    }
}
