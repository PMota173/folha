use gtk4::{gdk, gdk_pixbuf::Pixbuf, glib, prelude::*};

/// Draws the image with dots of only two colors, like old Macintosh and newspaper pictures.
pub fn dither(image: &Pixbuf, dark: [u8; 3], light: [u8; 3]) -> gdk::Texture {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let (stride, channels) = (image.rowstride() as usize, image.n_channels() as usize);
    let bytes = image.read_pixel_bytes();
    let mut grays = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let pixel = &bytes[y * stride + x * channels..][..channels];
            let gray = 0.299 * f32::from(pixel[0]) + 0.587 * f32::from(pixel[1]) + 0.114 * f32::from(pixel[2]);
            // What is see-through lies on white paper.
            let alpha = pixel.get(3).map_or(1.0, |a| f32::from(*a) / 255.0);
            grays.push(gray * alpha + 255.0 * (1.0 - alpha));
        }
    }
    let dots = atkinson(grays, width);
    let pixels: Vec<u8> = dots.into_iter().flat_map(|lit| if lit { light } else { dark }).collect();
    gdk::MemoryTexture::new(
        width as i32,
        height as i32,
        gdk::MemoryFormat::R8g8b8,
        &glib::Bytes::from_owned(pixels),
        width * 3,
    )
    .upcast()
}

/// Atkinson's dithering: each dot passes part of its error on to the ones around it.
fn atkinson(mut grays: Vec<f32>, width: usize) -> Vec<bool> {
    let mut dots = Vec::with_capacity(grays.len());
    for i in 0..grays.len() {
        let lit = grays[i] >= 128.0;
        dots.push(lit);
        let error = (grays[i] - if lit { 255.0 } else { 0.0 }) / 8.0;
        for (dx, dy) in [(1, 0), (2, 0), (-1, 1), (0, 1), (1, 1), (0, 2)] {
            let x = (i % width) as isize + dx;
            if x < 0 || x >= width as isize {
                continue;
            }
            if let Some(gray) = grays.get_mut((i / width + dy) * width + x as usize) {
                *gray += error;
            }
        }
    }
    dots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_solid_areas_and_mixes_dots_for_gray() {
        let lit = |gray: f32| atkinson(vec![gray; 40 * 40], 40).into_iter().filter(|lit| *lit).count();
        assert_eq!((lit(0.0), lit(255.0)), (0, 1600));
        assert!((600..1000).contains(&lit(128.0)), "{}", lit(128.0));
    }
}
