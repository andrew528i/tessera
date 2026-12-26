use std::path::Path;

use crate::platform;

pub fn scan(interactive: bool) -> Result<Option<String>, String> {
    let Some(capture) = platform::screenshot(interactive)? else {
        return Ok(None);
    };
    let missing = crate::native::tr(if interactive { "No QR code was found in the selected area." } else { "No QR code was found. Put the code where it can be seen on the screen, then scan again." });
    let read = read(&capture, &missing);
    if let Err(error) = std::fs::remove_file(&capture) {
        eprintln!("Cannot remove the screen capture {}: {error}", capture.display());
    }
    read.map(Some)
}

pub fn matrix(text: &str) -> Vec<Vec<bool>> {
    let Ok(code) = qrcode::QrCode::new(text.as_bytes()) else {
        return Vec::new();
    };
    let width = code.width();
    let quiet = 4;
    let side = width + quiet * 2;
    let mut rows = vec![vec![false; side]; side];
    for y in 0..width {
        for x in 0..width {
            rows[y + quiet][x + quiet] = code[(x, y)] == qrcode::Color::Dark;
        }
    }
    rows
}

pub fn rows(text: &str) -> String {
    matrix(text).iter().map(|row| row.iter().map(|cell| if *cell { '1' } else { '0' }).collect::<String>()).collect::<Vec<_>>().join("\n")
}

fn read(capture: &Path, missing: &str) -> Result<String, String> {
    let picture = image::open(capture).map_err(|_| crate::native::tr("The screen capture is empty."))?.to_luma8();
    let mut prepared = rqrr::PreparedImage::prepare(picture);
    let uri = prepared
        .detect_grids()
        .iter()
        .find_map(|grid| grid.decode().ok().map(|(_, content)| content))
        .ok_or_else(|| missing.to_owned())?;
    totp(&uri)
}

pub fn totp(text: &str) -> Result<String, String> {
    let uri = text.trim().to_owned();
    if !uri.to_lowercase().starts_with("otpauth://totp/") {
        return Err(crate::native::tr("The QR code does not contain a TOTP configuration."));
    }
    Ok(uri)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(text: &str, directory: &Path) -> std::path::PathBuf {
        let path = directory.join("code.png");
        let matrix = qrcode::QrCode::new(text.as_bytes()).unwrap();
        let width = matrix.width();
        let scale = 8;
        let side = (width + 8) * scale;
        let picture = image::GrayImage::from_fn(side as u32, side as u32, |x, y| {
            let (column, row) = ((x as usize / scale).wrapping_sub(4), (y as usize / scale).wrapping_sub(4));
            let dark = column < width && row < width && matrix[(column, row)] == qrcode::Color::Dark;
            image::Luma([if dark { 0 } else { 255 }])
        });
        picture.save(&path).unwrap();
        path
    }

    #[test]
    fn a_pairing_link_becomes_a_square_matrix_with_a_quiet_zone() {
        let rows = matrix("tessera pair 'example'");
        assert!(rows.len() >= 29 && rows.iter().all(|row| row.len() == rows.len()));
        for border in [0, 1, 2, 3, rows.len() - 1, rows.len() - 2, rows.len() - 3, rows.len() - 4] {
            assert!(rows[border].iter().all(|cell| !cell), "the quiet zone is clear");
            assert!(rows.iter().all(|row| !row[border]));
        }
        assert!(rows.iter().any(|row| row.iter().any(|cell| *cell)), "the code has dark cells");
    }

    #[test]
    fn a_pairing_link_matrix_decodes_back_to_the_link() {
        let link = "tessera://PAIR?host=10.0.0.2&port=7700&token=example";
        let rows = matrix(link);
        let side = rows.len() as u32;
        let scale = 8;
        let picture = image::GrayImage::from_fn(side * scale, side * scale, |x, y| {
            let dark = rows[(y / scale) as usize][(x / scale) as usize];
            image::Luma([if dark { 0 } else { 255 }])
        });
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("pair.png");
        picture.save(&path).unwrap();
        let open = image::open(&path).unwrap().to_luma8();
        let mut prepared = rqrr::PreparedImage::prepare(open);
        let decoded: Vec<String> = prepared.detect_grids().iter().filter_map(|grid| grid.decode().ok().map(|(_, content)| content)).collect();
        assert!(decoded.contains(&link.to_owned()), "decoded {decoded:?}");
    }

    #[test]
    fn a_totp_qr_code_is_read_from_the_capture() {
        let directory = tempfile::tempdir().unwrap();
        let uri = "otpauth://totp/Mail?secret=JBSWY3DPEHPK3PXP";
        assert_eq!(read(&code(uri, directory.path()), "nothing found").unwrap(), uri);
    }

    #[test]
    fn other_codes_and_empty_captures_are_explained() {
        let directory = tempfile::tempdir().unwrap();
        assert_eq!(
            read(&code("https://example.com", directory.path()), "nothing found").unwrap_err(),
            "The QR code does not contain a TOTP configuration."
        );
        let blank = directory.path().join("blank.png");
        image::GrayImage::from_pixel(64, 64, image::Luma([255])).save(&blank).unwrap();
        assert_eq!(read(&blank, "nothing found").unwrap_err(), "nothing found");
        assert_eq!(read(&directory.path().join("missing.png"), "nothing found").unwrap_err(), "The screen capture is empty.");
    }
}
