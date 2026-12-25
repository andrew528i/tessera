use image::imageops::{self, FilterType};
use image::{Rgba, RgbaImage};

pub const SIZE: u32 = 192;
pub const CORNER: f32 = 0.28;
const GLYPH_SHARE: f32 = 0.62;
const VISIBLE: u8 = 32;
const BORDER_OPAQUE: u8 = 240;
const CRISP_SCALE: f32 = 2.0;
const SAME: u8 = 10;
const BAND_SAME: u8 = 48;
const LIGHT: u8 = 224;
const PLATE_COVERAGE: f32 = 0.8;
const FULL_BLEED_PIXELS: u32 = 96;
const FLAT_EXTENT: f32 = 0.5;
const FLAT_COVERAGE: f32 = 0.7;
const FLAT_DETAIL: usize = 20;
const PLATE_ASPECT: f32 = 0.9;
const BAND_FROM: f32 = 0.02;
const BAND_TO: f32 = 0.06;
const BAND_SPAN: f32 = 0.4;
const BAND_STRAY: usize = 20;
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

    fn longest(&self) -> u32 {
        self.width().max(self.height())
    }

    fn contains(&self, x: u32, y: u32) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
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
    ring(Area { left: 0, top: 0, right: width, bottom: height }).all(|(x, y)| source.get_pixel(x, y)[3] >= BORDER_OPAQUE)
}

pub fn tile(source: &RgbaImage) -> RgbaImage {
    let whole = Area { left: 0, top: 0, right: source.width(), bottom: source.height() };
    if opaque(source) {
        return paper(source, whole).unwrap_or_else(|| draw(source, whole, 1.0, LIGHT_TILE));
    }
    let glyph = bounds(source, whole).unwrap_or(whole);
    if let Some(fill) = plate(source, glyph, |pixel| pixel[3] >= VISIBLE) {
        return draw(source, glyph, plate_share(glyph), fill);
    }
    draw(source, glyph, GLYPH_SHARE, LIGHT_TILE)
}

fn paper(source: &RgbaImage, whole: Area) -> Option<RgbaImage> {
    let margin = *source.get_pixel(0, 0);
    if margin.0[..3].iter().any(|channel| *channel < LIGHT) || !ring(whole).all(|(x, y)| close(*source.get_pixel(x, y), margin, SAME)) {
        return None;
    }
    let content = |pixel: &Rgba<u8>| !close(*pixel, margin, SAME);
    let found = area_of(source, whole, content)?;
    if let Some(fill) = plate(source, found, content) {
        return Some(draw(&outside_cleared(source, found, content), found, plate_share(found), fill));
    }
    ((found.longest() as f32) < whole.longest() as f32 * GLYPH_SHARE).then(|| draw(source, found, GLYPH_SHARE, margin))
}

pub fn blank(source: &RgbaImage) -> bool {
    source.pixels().all(|pixel| pixel[3] < VISIBLE) || source.pixels().all(|pixel| *pixel == LIGHT_TILE)
}

pub fn flat(source: &RgbaImage) -> bool {
    if blank(source) {
        return true;
    }
    let whole = Area { left: 0, top: 0, right: source.width(), bottom: source.height() };
    if whole.width() == 0 || whole.height() == 0 {
        return false;
    }
    let margin = *source.get_pixel(0, 0);
    let papered = opaque(source) && ring(whole).all(|(x, y)| close(*source.get_pixel(x, y), margin, SAME));
    let content = |pixel: &Rgba<u8>| if papered { !close(*pixel, margin, SAME) } else { pixel[3] >= VISIBLE };
    let Some(shape) = area_of(source, whole, content) else {
        return false;
    };
    if (shape.longest() as f32) < whole.longest() as f32 * FLAT_EXTENT {
        return false;
    }
    let mut pixels = Vec::new();
    for y in shape.top..shape.bottom {
        for x in shape.left..shape.right {
            let pixel = source.get_pixel(x, y);
            if content(pixel) && pixel[3] >= BORDER_OPAQUE {
                pixels.push(*pixel);
            }
        }
    }
    let area = u64::from(shape.width()) * u64::from(shape.height());
    if (pixels.len() as f32) < area as f32 * FLAT_COVERAGE {
        return false;
    }
    let middle = average(pixels.iter());
    pixels.iter().filter(|pixel| !close(**pixel, middle, SAME)).count() * FLAT_DETAIL <= pixels.len()
}

fn plate_share(plate: Area) -> f32 {
    if plate.longest() >= FULL_BLEED_PIXELS { 1.0 } else { GLYPH_SHARE }
}

fn outside_cleared(source: &RgbaImage, area: Area, content: impl Fn(&Rgba<u8>) -> bool) -> RgbaImage {
    let mut cleared = source.clone();
    let mut pending: Vec<(u32, u32)> = ring(area).collect();
    while let Some((x, y)) = pending.pop() {
        let pixel = cleared.get_pixel_mut(x, y);
        if pixel[3] == 0 || content(pixel) {
            continue;
        }
        pixel[3] = 0;
        pending.extend(neighbours(x, y).filter(|(nx, ny)| area.contains(*nx, *ny)));
    }
    let flooded = cleared.clone();
    for y in area.top..area.bottom {
        for x in area.left..area.right {
            if neighbours(x, y).any(|(nx, ny)| !area.contains(nx, ny) || flooded.get_pixel(nx, ny)[3] == 0) {
                cleared.get_pixel_mut(x, y)[3] = 0;
            }
        }
    }
    cleared
}

fn neighbours(x: u32, y: u32) -> impl Iterator<Item = (u32, u32)> {
    [(x.wrapping_sub(1), y), (x.saturating_add(1), y), (x, y.wrapping_sub(1)), (x, y.saturating_add(1))].into_iter()
}

fn plate(source: &RgbaImage, area: Area, content: impl Fn(&Rgba<u8>) -> bool) -> Option<Rgba<u8>> {
    let (width, height) = (area.width(), area.height());
    if width.min(height) < 8 || (width.min(height) as f32) < width.max(height) as f32 * PLATE_ASPECT {
        return None;
    }
    let mut covered = 0u64;
    for y in area.top..area.bottom {
        for x in area.left..area.right {
            if content(source.get_pixel(x, y)) {
                covered += 1;
            }
        }
    }
    if (covered as f32) < (u64::from(width) * u64::from(height)) as f32 * PLATE_COVERAGE {
        return None;
    }
    let side = width.min(height) as f32;
    let from = ((side * BAND_FROM).round() as u32).max(1);
    let to = ((side * BAND_TO).round() as u32).max(from + 1);
    let (along_width, along_height) = (band_span(width), band_span(height));
    let mut sides: [Vec<Rgba<u8>>; 4] = Default::default();
    for depth in from..to {
        for x in along_width.clone() {
            sides[0].push(*source.get_pixel(area.left + x, area.top + depth));
            sides[1].push(*source.get_pixel(area.left + x, area.bottom - 1 - depth));
        }
        for y in along_height.clone() {
            sides[2].push(*source.get_pixel(area.left + depth, area.top + y));
            sides[3].push(*source.get_pixel(area.right - 1 - depth, area.top + y));
        }
    }
    let uniform = sides.iter().all(|band| {
        let middle = average(band.iter());
        let stray = band.iter().filter(|pixel| pixel[3] < BORDER_OPAQUE || !content(pixel) || !close(**pixel, middle, BAND_SAME)).count();
        stray * BAND_STRAY <= band.len()
    });
    uniform.then(|| average(sides.iter().flatten()))
}

fn average<'a>(pixels: impl Iterator<Item = &'a Rgba<u8>> + Clone) -> Rgba<u8> {
    let count = pixels.clone().count().max(1) as u64;
    let channel = |index: usize| (pixels.clone().map(|pixel| u64::from(pixel[index])).sum::<u64>() / count) as u8;
    Rgba([channel(0), channel(1), channel(2), 255])
}

fn band_span(length: u32) -> std::ops::Range<u32> {
    let span = ((length as f32 * BAND_SPAN).round() as u32).max(1);
    let start = (length - span) / 2;
    start..start + span
}

fn ring(area: Area) -> impl Iterator<Item = (u32, u32)> {
    let (right, bottom) = (area.right - 1, area.bottom - 1);
    (area.left..area.right)
        .flat_map(move |x| [(x, area.top), (x, bottom)])
        .chain((area.top..area.bottom).flat_map(move |y| [(area.left, y), (right, y)]))
}

fn close(pixel: Rgba<u8>, other: Rgba<u8>, tolerance: u8) -> bool {
    pixel.0[..3].iter().zip(&other.0[..3]).all(|(left, right)| left.abs_diff(*right) <= tolerance)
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
    area_of(source, area, |pixel| pixel[3] >= VISIBLE)
}

fn area_of(source: &RgbaImage, area: Area, content: impl Fn(&Rgba<u8>) -> bool) -> Option<Area> {
    let mut found: Option<Area> = None;
    for y in area.top..area.bottom {
        for x in area.left..area.right {
            if !content(source.get_pixel(x, y)) {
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

    fn plus(image: &mut RgbaImage, left: u32, top: u32, side: u32, color: Rgba<u8>) {
        let third = side / 3;
        square(image, left, top + third, left + side, top + side - third, color);
        square(image, left + third, top, left + side - third, top + side, color);
    }

    fn rounded_square(image: &mut RgbaImage, left: u32, top: u32, side: u32, radius: u32, color: Rgba<u8>) {
        let (near, far) = (radius as f32, (side - radius) as f32);
        for y in 0..side {
            for x in 0..side {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let (dx, dy) = ((near - px).max(px - far).max(0.0), (near - py).max(py - far).max(0.0));
                if dx * dx + dy * dy <= near * near {
                    image.put_pixel(left + x, top + y, color);
                }
            }
        }
    }

    fn circle(image: &mut RgbaImage, left: u32, top: u32, side: u32, color: Rgba<u8>) {
        rounded_square(image, left, top, side, side / 2, color);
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
        plus(&mut icon, 24, 24, 48, navy);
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
        plus(&mut icon, 16, 16, 32, WHITE);
        let rendered = tile(&icon);
        assert_eq!(*rendered.get_pixel(0, 0), LIGHT_TILE);
        assert_eq!(*rendered.get_pixel(96, 96), WHITE);
    }

    #[test]
    fn a_dark_logo_keeps_its_colour_on_the_light_tile() {
        let mut dark = canvas(64, CLEAR);
        plus(&mut dark, 16, 16, 32, BLACK);
        let rendered = tile(&dark);
        assert_eq!(*rendered.get_pixel(4, 4), LIGHT_TILE);
        assert_eq!(*rendered.get_pixel(96, 96), BLACK);
    }

    #[test]
    fn a_rounded_square_app_icon_with_transparent_corners_fills_the_tile() {
        let blue = rgb(23, 93, 220);
        let mut icon = canvas(128, CLEAR);
        rounded_square(&mut icon, 16, 16, 96, 22, blue);
        plus(&mut icon, 40, 40, 48, WHITE);
        let rendered = tile(&icon);
        assert_eq!(*rendered.get_pixel(0, 0), blue, "the corners take the icon's own colour, not the light tile");
        assert_eq!(*rendered.get_pixel(4, SIZE / 2), blue, "the icon reaches the edge of the tile");
        assert_eq!(*rendered.get_pixel(SIZE / 2, SIZE / 2), WHITE);
    }

    #[test]
    fn a_rounded_square_on_a_white_margin_is_cut_out_and_fills_the_tile() {
        let blue = rgb(11, 92, 254);
        let mut icon = canvas(72, WHITE);
        rounded_square(&mut icon, 6, 6, 60, 20, blue);
        plus(&mut icon, 24, 24, 24, WHITE);
        let rendered = tile(&icon);
        for (x, y) in [(0, 0), (SIZE - 1, 0), (4, SIZE / 2), (SIZE / 2, SIZE - 4)] {
            assert_eq!(*rendered.get_pixel(x, y), blue, "no white margin or corner at {x},{y}");
        }
        assert_eq!(*rendered.get_pixel(SIZE / 2, SIZE / 2), WHITE, "white inside the icon stays white");
    }

    #[test]
    fn a_small_logo_on_white_paper_is_enlarged_and_keeps_the_paper() {
        let navy = rgb(23, 26, 33);
        let mut icon = canvas(160, WHITE);
        plus(&mut icon, 48, 48, 63, navy);
        let rendered = tile(&icon);
        assert_eq!(*rendered.get_pixel(0, 0), WHITE, "the paper colour stays the background");
        let drawn = (0..SIZE).filter(|x| *rendered.get_pixel(*x, SIZE / 2) == navy).count() as f32;
        assert!(drawn >= SIZE as f32 * GLYPH_SHARE * 0.95, "the logo grows to the usual glyph size, drawn {drawn}");
        let mut large = canvas(96, WHITE);
        plus(&mut large, 8, 8, 80, navy);
        assert_eq!(tile(&large), draw(&large, Area { left: 0, top: 0, right: 96, bottom: 96 }, 1.0, LIGHT_TILE), "a logo that is already large is drawn as before");
    }

    #[test]
    fn round_and_split_marks_and_coloured_backgrounds_are_not_taken_for_a_plate() {
        let purple = rgb(100, 65, 165);
        let mut round = canvas(96, CLEAR);
        circle(&mut round, 8, 8, 80, purple);
        let rendered = tile(&round);
        assert_eq!(*rendered.get_pixel(0, 0), LIGHT_TILE, "a round mark sits on the light tile");
        assert_eq!(*rendered.get_pixel(4, SIZE / 2), LIGHT_TILE);
        let mut split = canvas(96, CLEAR);
        for (left, top) in [(8, 8), (50, 8), (8, 50), (50, 50)] {
            square(&mut split, left, top, left + 38, top + 38, purple);
        }
        assert_eq!(*tile(&split).get_pixel(4, SIZE / 2), LIGHT_TILE, "four separate squares keep their padding");
        let mut designed = canvas(96, purple);
        rounded_square(&mut designed, 30, 30, 36, 8, WHITE);
        let rendered = tile(&designed);
        assert_eq!(*rendered.get_pixel(0, 0), purple, "a coloured full-bleed icon is drawn whole");
        assert_eq!(*rendered.get_pixel(SIZE / 2, SIZE / 2), WHITE);
    }

    #[test]
    fn a_small_app_icon_keeps_the_glyph_size_on_its_own_colour_instead_of_showing_pixels() {
        let blue = rgb(0, 97, 254);
        let mut icon = canvas(32, CLEAR);
        rounded_square(&mut icon, 1, 1, 30, 6, blue);
        plus(&mut icon, 10, 10, 12, WHITE);
        let rendered = tile(&icon);
        assert_eq!(*rendered.get_pixel(0, 0), blue, "the tile takes the icon's own colour");
        assert_eq!(*rendered.get_pixel(4, SIZE / 2), blue);
        let white = (0..SIZE).filter(|x| *rendered.get_pixel(*x, SIZE / 2) == WHITE).count() as u32;
        assert!(white <= 12 * 4, "the 32 px picture is not blown up to the whole tile: {white} px of white across");
        let mut large = canvas(128, CLEAR);
        rounded_square(&mut large, 4, 4, 120, 24, blue);
        plus(&mut large, 40, 40, 48, WHITE);
        let white = (0..SIZE).filter(|x| *tile(&large).get_pixel(*x, SIZE / 2) == WHITE).count() as u32;
        assert!(white >= 48 * 3 / 2, "a sharp app icon still fills the tile: {white}");
    }

    #[test]
    fn one_flat_blob_without_detail_is_recognised_but_real_marks_are_not() {
        let mut disc = canvas(180, CLEAR);
        circle(&mut disc, 0, 0, 180, BLACK);
        assert!(flat(&disc), "a plain disc carries no logo");
        assert!(flat(&tile(&disc)), "also once it sits on a tile from another device");
        let mut logo = disc.clone();
        plus(&mut logo, 50, 50, 80, WHITE);
        assert!(!flat(&logo), "a disc with a mark in it is a logo");
        let mut cutout = canvas(180, CLEAR);
        circle(&mut cutout, 0, 0, 180, BLACK);
        circle(&mut cutout, 45, 45, 90, CLEAR);
        assert!(!flat(&cutout), "a one-colour mark with a cut-out shape is a logo");
        let mut small = canvas(180, CLEAR);
        circle(&mut small, 70, 70, 40, BLACK);
        assert!(!flat(&small), "a small dot is a glyph, not a blank picture");
        assert!(!flat(&canvas(64, rgb(0, 97, 254))), "a solid square has nothing to judge");
    }

    #[test]
    fn a_full_bleed_tile_is_drawn_unchanged_when_it_comes_back() {
        let mut icon = canvas(128, CLEAR);
        rounded_square(&mut icon, 16, 16, 96, 22, rgb(23, 93, 220));
        plus(&mut icon, 40, 40, 48, WHITE);
        let once = tile(&icon);
        assert_eq!(tile(&once), once, "a tile shared by another device is not shrunk again");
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
