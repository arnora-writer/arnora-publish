//! Small images for tests.

/// An opaque RGB PNG of `w` × `h` pixels filled with one colour, so import
/// keeps its bytes as they are.
pub fn png(w: u32, h: u32, rgb: (u8, u8, u8)) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(w, h, image::Rgb([rgb.0, rgb.1, rgb.2]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}
