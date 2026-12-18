use image::imageops::{self, FilterType};
use image::{Rgba, RgbaImage};

pub const SIZE: u32 = 192;
pub const CORNER: f32 = 0.28;
const GLYPH_SHARE: f32 = 0.62;
const SAME_COLOR: i32 = 60;
const OPAQUE: u8 = 200;
const VISIBLE: u8 = 32;
const INSET_SHARE: f32 = 0.06;
const SIDE_INSET_SHARE: f32 = 0.1;
const BLOCK_SHARE: f32 = 0.6;
const DARK_LUMINANCE: i64 = 110;
const SATURATED: f32 = 0.25;
const ONE_HUE: f32 = 60.0;
const HUE_BINS: usize = 36;
const HUE_SHARE: usize = 5;
const SAMPLES: u32 = 48;
const PLATE_SHADE: i32 = 90;
const CRISP_SCALE: f32 = 2.0;
const FILLED: f32 = 0.72;
const LIGHT_TILE: Rgba<u8> = Rgba([255, 255, 255, 255]);
const DARK_TILE: Rgba<u8> = Rgba([0x1c, 0x1f, 0x23, 255]);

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

pub fn tile(source: &RgbaImage) -> RgbaImage {
    let (width, height) = source.dimensions();
    let whole = Area { left: 0, top: 0, right: width, bottom: height };
    let clear_corners = source.get_pixel(0, 0)[3] < VISIBLE;
    let mut background = edge(source, whole, false).or_else(|| if clear_corners { edge(source, whole, true) } else { None });
    let plate = clear_corners && background.is_some_and(grey);
    let mut glyph = bounds(source, whole, background, plate).unwrap_or(whole);
    let large = glyph.width() as f32 >= width as f32 * BLOCK_SHARE && glyph.height() as f32 >= height as f32 * BLOCK_SHARE;
    let sides = sides(source, glyph);
    let opaque_sides = sides.iter().all(|side| side[3] >= OPAQUE);
    let mut share = GLYPH_SHARE;
    if background.is_none() && large && opaque_sides && hue_spread(&sides) <= ONE_HUE && filled(source, glyph) >= FILLED {
        background = Some(average(&sides));
        share = 1.0;
    } else if large && opaque_sides && sides.iter().all(|side| near(*side, sides[0])) && background.is_none_or(|plain| near(plain, LIGHT_TILE)) {
        let block = average(&sides);
        if background.is_none_or(|plain| !near(block, plain)) {
            background = Some(block);
            glyph = bounds(source, glyph, Some(block), false).unwrap_or(glyph);
        }
    }
    let fill =
        background.unwrap_or_else(|| if dark(source, glyph) || hue_spread(&visible(source, glyph)) > ONE_HUE { LIGHT_TILE } else { DARK_TILE });
    draw(source, glyph, share, Rgba([fill[0], fill[1], fill[2], 255]))
}

fn draw(source: &RgbaImage, glyph: Area, share: f32, fill: Rgba<u8>) -> RgbaImage {
    let mut tile = RgbaImage::from_pixel(SIZE, SIZE, fill);
    let longest = glyph.width().max(glyph.height()) as f32;
    let fitted = SIZE as f32 * share / longest;
    let pixelated = share < 1.0 && fitted >= CRISP_SCALE;
    let scale = if pixelated { fitted.floor() } else { fitted };
    let drawn_width = ((glyph.width() as f32 * scale).round() as u32).clamp(1, SIZE);
    let drawn_height = ((glyph.height() as f32 * scale).round() as u32).clamp(1, SIZE);
    let mut part = premultiplied(&imageops::crop_imm(source, glyph.left, glyph.top, glyph.width(), glyph.height()).to_image());
    part = imageops::resize(&part, drawn_width, drawn_height, if pixelated { FilterType::Nearest } else { FilterType::CatmullRom });
    let left = (SIZE - drawn_width) / 2;
    let top = (SIZE - drawn_height) / 2;
    for (x, y, pixel) in part.enumerate_pixels() {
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

fn edge(source: &RgbaImage, area: Area, shaded: bool) -> Option<Rgba<u8>> {
    let inset_x = ((area.width() as f32 * INSET_SHARE).round() as u32).max(1);
    let inset_y = ((area.height() as f32 * INSET_SHARE).round() as u32).max(1);
    if area.width() <= 2 * inset_x + 1 || area.height() <= 2 * inset_y + 1 {
        return None;
    }
    let (left, right) = (area.left + inset_x, area.right - 1 - inset_x);
    let (top, bottom) = (area.top + inset_y, area.bottom - 1 - inset_y);
    let samples: Vec<Rgba<u8>> = [0.25f32, 0.5, 0.75]
        .iter()
        .flat_map(|share| {
            let x = area.left + (area.width() as f32 * share) as u32;
            let y = area.top + (area.height() as f32 * share) as u32;
            [*source.get_pixel(x, top), *source.get_pixel(x, bottom), *source.get_pixel(left, y), *source.get_pixel(right, y)]
        })
        .collect();
    if samples.iter().any(|sample| sample[3] < OPAQUE) {
        return None;
    }
    if shaded {
        let lightest = samples.iter().map(|sample| luminance(*sample)).max()?;
        let darkest = samples.iter().map(|sample| luminance(*sample)).min()?;
        if !samples.iter().all(|sample| grey(*sample)) || lightest - darkest > PLATE_SHADE {
            return None;
        }
        return samples.into_iter().max_by_key(|sample| luminance(*sample));
    }
    samples.iter().all(|sample| near(*sample, samples[0])).then(|| average(&samples))
}

fn sides(source: &RgbaImage, area: Area) -> [Rgba<u8>; 4] {
    let inset_x = ((area.width() as f32 * SIDE_INSET_SHARE).round() as u32).max(1).min(area.width() - 1);
    let inset_y = ((area.height() as f32 * SIDE_INSET_SHARE).round() as u32).max(1).min(area.height() - 1);
    let middle_x = area.left + area.width() / 2;
    let middle_y = area.top + area.height() / 2;
    [
        *source.get_pixel(middle_x, area.top + inset_y),
        *source.get_pixel(middle_x, area.bottom - 1 - inset_y),
        *source.get_pixel(area.left + inset_x, middle_y),
        *source.get_pixel(area.right - 1 - inset_x, middle_y),
    ]
}

fn hue_spread(colors: &[Rgba<u8>]) -> f32 {
    let mut bins = [0usize; HUE_BINS];
    for color in colors {
        let (hue, saturation, value) = hsv(*color);
        if saturation >= SATURATED && value >= SATURATED {
            bins[((hue / 360.0 * HUE_BINS as f32) as usize).min(HUE_BINS - 1)] += 1;
        }
    }
    let enough = (bins.iter().sum::<usize>() * HUE_SHARE / 100).max(1);
    let used: Vec<usize> = (0..HUE_BINS).filter(|bin| bins[*bin] >= enough).collect();
    if used.len() < 2 {
        return 0.0;
    }
    let widest = used.windows(2).map(|pair| pair[1] - pair[0]).chain([used[0] + HUE_BINS - used[used.len() - 1]]).max().unwrap_or(HUE_BINS);
    (HUE_BINS - widest) as f32 * 360.0 / HUE_BINS as f32
}

fn visible(source: &RgbaImage, area: Area) -> Vec<Rgba<u8>> {
    let step = (area.width().max(area.height()) / SAMPLES).max(1) as usize;
    (area.top..area.bottom)
        .step_by(step)
        .flat_map(|y| (area.left..area.right).step_by(step).map(move |x| *source.get_pixel(x, y)))
        .filter(|pixel| pixel[3] >= OPAQUE)
        .collect()
}

fn average(samples: &[Rgba<u8>]) -> Rgba<u8> {
    let count = samples.len().max(1) as u32;
    let channel = |index: usize| (samples.iter().map(|sample| u32::from(sample[index])).sum::<u32>() / count) as u8;
    Rgba([channel(0), channel(1), channel(2), 255])
}

fn bounds(source: &RgbaImage, area: Area, background: Option<Rgba<u8>>, shaded: bool) -> Option<Area> {
    let mut found: Option<Area> = None;
    for y in area.top..area.bottom {
        for x in area.left..area.right {
            let pixel = *source.get_pixel(x, y);
            let plain = background.is_some_and(|plain| near(pixel, plain) || (shaded && shade(pixel, plain)));
            if pixel[3] < VISIBLE || plain {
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

fn filled(source: &RgbaImage, area: Area) -> f32 {
    let solid = (area.top..area.bottom)
        .flat_map(|y| (area.left..area.right).map(move |x| (x, y)))
        .filter(|(x, y)| source.get_pixel(*x, *y)[3] >= OPAQUE)
        .count();
    solid as f32 / (area.width() * area.height()) as f32
}

fn dark(source: &RgbaImage, area: Area) -> bool {
    let mut total = 0i64;
    let mut count = 0i64;
    for y in area.top..area.bottom {
        for x in area.left..area.right {
            let pixel = *source.get_pixel(x, y);
            if pixel[3] < VISIBLE {
                continue;
            }
            total += i64::from(luminance(pixel));
            count += 1;
        }
    }
    count == 0 || total / count < DARK_LUMINANCE
}

fn hsv(color: Rgba<u8>) -> (f32, f32, f32) {
    let [red, green, blue] = [color[0], color[1], color[2]].map(|channel| f32::from(channel) / 255.0);
    let most = red.max(green).max(blue);
    let least = red.min(green).min(blue);
    let delta = most - least;
    let hue = if delta == 0.0 {
        0.0
    } else if most == red {
        60.0 * ((green - blue) / delta).rem_euclid(6.0)
    } else if most == green {
        60.0 * ((blue - red) / delta + 2.0)
    } else {
        60.0 * ((red - green) / delta + 4.0)
    };
    let saturation = if most == 0.0 { 0.0 } else { delta / most };
    (hue, saturation, most)
}

fn grey(color: Rgba<u8>) -> bool {
    hsv(color).1 < SATURATED
}

fn shade(pixel: Rgba<u8>, plate: Rgba<u8>) -> bool {
    grey(pixel) && (luminance(pixel) - luminance(plate)).abs() <= PLATE_SHADE
}

fn luminance(color: Rgba<u8>) -> i32 {
    (i32::from(color[0]) * 299 + i32::from(color[1]) * 587 + i32::from(color[2]) * 114) / 1000
}

fn near(first: Rgba<u8>, second: Rgba<u8>) -> bool {
    (0..3).map(|channel| (i32::from(first[channel]) - i32::from(second[channel])).abs()).sum::<i32>() <= SAME_COLOR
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

    fn disc(image: &mut RgbaImage, color: impl Fn(f32) -> Option<Rgba<u8>>) {
        let middle = image.width() as f32 / 2.0;
        let radius = middle - 2.0;
        for y in 0..image.height() {
            for x in 0..image.width() {
                let (dx, dy) = (x as f32 + 0.5 - middle, y as f32 + 0.5 - middle);
                if dx * dx + dy * dy <= radius * radius
                    && let Some(found) = color(dy.atan2(dx).to_degrees().rem_euclid(360.0))
                {
                    image.put_pixel(x, y, found);
                }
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
    fn a_full_bleed_icon_keeps_its_colour_and_gets_the_same_margin_as_every_other() {
        let green = rgb(88, 204, 2);
        let mut icon = canvas(64, green);
        square(&mut icon, 8, 8, 56, 56, WHITE);
        let tile = tile(&icon);
        assert_eq!(tile.dimensions(), (SIZE, SIZE));
        assert_eq!(*tile.get_pixel(4, 4), green);
        assert_eq!(*tile.get_pixel(96, 96), WHITE);
        assert_eq!(*tile.get_pixel(30, 96), green, "the glyph is scaled to the shared margin");
    }

    #[test]
    fn a_coloured_square_on_white_padding_becomes_the_tile_colour() {
        let orange = rgb(255, 153, 0);
        let mut icon = canvas(96, WHITE);
        square(&mut icon, 12, 12, 84, 84, orange);
        square(&mut icon, 36, 44, 60, 52, BLACK);
        let tile = tile(&icon);
        assert_eq!(*tile.get_pixel(4, 4), orange, "no white padding is left around the brand colour");
        assert_eq!(*tile.get_pixel(96, 96), BLACK);
    }

    #[test]
    fn a_round_logo_fills_the_tile_with_its_colour() {
        let navy = rgb(23, 26, 33);
        let mut icon = canvas(96, CLEAR);
        disc(&mut icon, |_| Some(navy));
        square(&mut icon, 40, 40, 56, 56, WHITE);
        let tile = tile(&icon);
        assert_eq!(*tile.get_pixel(4, 4), navy);
        assert_eq!(*tile.get_pixel(96, 96), WHITE);
    }

    #[test]
    fn a_letter_is_not_stretched_over_the_whole_tile() {
        let navy = rgb(0, 48, 135);
        let mut icon = canvas(64, CLEAR);
        square(&mut icon, 8, 8, 24, 56, navy);
        square(&mut icon, 24, 8, 56, 24, navy);
        let tile = tile(&icon);
        assert_eq!(*tile.get_pixel(4, 4), WHITE, "a letter keeps its margin on a plain tile");
        assert_eq!(*tile.get_pixel(SIZE / 2 - 30, SIZE / 2), navy);
    }

    #[test]
    fn a_multicolour_logo_sits_on_white_instead_of_a_mix_of_its_colours() {
        let quarters = [rgb(234, 67, 53), rgb(251, 188, 5), rgb(52, 168, 83), rgb(66, 133, 244)];
        let mut icon = canvas(96, CLEAR);
        disc(&mut icon, |angle| Some(quarters[(angle / 90.0) as usize % 4]));
        assert_eq!(*tile(&icon).get_pixel(4, 4), WHITE);
    }

    #[test]
    fn an_app_icon_plate_is_not_drawn_inside_the_tile() {
        let pink = rgb(228, 0, 126);
        let mut icon = canvas(96, CLEAR);
        square(&mut icon, 6, 2, 90, 94, WHITE);
        square(&mut icon, 2, 6, 94, 90, WHITE);
        square(&mut icon, 2, 60, 94, 90, rgb(230, 230, 230));
        square(&mut icon, 6, 90, 90, 94, rgb(175, 175, 175));
        square(&mut icon, 30, 36, 66, 54, pink);
        let tile = tile(&icon);
        assert_eq!(*tile.get_pixel(4, 4), WHITE, "the plate becomes the tile");
        assert_eq!(*tile.get_pixel(96, 20), WHITE, "only the logo is scaled into the tile, the plate shading is not");
        assert_eq!(*tile.get_pixel(96, 96), pink);
    }

    #[test]
    fn a_transparent_logo_gets_a_tile_it_stands_out_on() {
        let mut dark = canvas(64, CLEAR);
        square(&mut dark, 16, 16, 48, 48, BLACK);
        assert_eq!(*tile(&dark).get_pixel(4, 4), WHITE, "a dark logo sits on white");
        let mut light = canvas(64, CLEAR);
        square(&mut light, 16, 16, 48, 48, WHITE);
        let tile = tile(&light);
        assert_eq!(*tile.get_pixel(4, 4), DARK_TILE, "a light logo sits on a dark tile");
        assert_eq!(*tile.get_pixel(96, 96), WHITE);
    }

    #[test]
    fn a_tiny_favicon_is_enlarged_in_whole_steps_without_blur() {
        let (red, blue) = (rgb(220, 30, 30), rgb(30, 60, 220));
        let mut icon = canvas(16, red);
        square(&mut icon, 8, 0, 16, 16, blue);
        let tile = tile(&icon);
        let seen: Vec<Rgba<u8>> = (0..SIZE).map(|x| *tile.get_pixel(x, 96)).filter(|pixel| *pixel != WHITE).collect();
        assert!(seen.iter().all(|pixel| *pixel == red || *pixel == blue), "no blended pixels between the two halves");
        assert_eq!(seen.len() % 16, 0, "the favicon is scaled by a whole number");
        assert!(seen.len() > 16 * 2);
    }
}
