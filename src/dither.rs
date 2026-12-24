use gtk4::{gdk, gdk_pixbuf::Pixbuf, gio, glib, prelude::*};

/// Width and height from the header of a PNG, JPEG, GIF or WebP. A JPEG gives every size written in it, thumbnails too,
/// because one made to deceive shows each reader a different one.
fn sizes(data: &[u8]) -> Vec<(u32, u32)> {
    let number = |at: usize, len: usize| data.get(at..at + len).map(|bytes| bytes.iter().fold(0, |n, byte| n << 8 | u32::from(*byte)));
    let backwards = |at: usize, len: usize| data.get(at..at + len).map(|bytes| bytes.iter().rev().fold(0, |n, byte| n << 8 | u32::from(*byte)));
    let both = |width: Option<u32>, height: Option<u32>| width.zip(height).into_iter().collect();
    match data {
        [0x89, b'P', b'N', b'G', ..] => both(number(16, 4), number(20, 4)),
        [b'G', b'I', b'F', b'8', ..] => both(backwards(6, 2), backwards(8, 2)),
        [b'R', b'I', b'F', b'F', ..] => match data.get(12..16) {
            Some(b"VP8 ") => both(backwards(26, 2).map(|n| n & 0x3fff), backwards(28, 2).map(|n| n & 0x3fff)),
            Some(b"VP8L") => both(backwards(21, 4).map(|n| (n & 0x3fff) + 1), backwards(21, 4).map(|n| (n >> 14 & 0x3fff) + 1)),
            Some(b"VP8X") => both(backwards(24, 3).map(|n| n + 1), backwards(27, 3).map(|n| n + 1)),
            _ => vec![],
        },
        // The start of a frame, of any kind, then its length, which depends on how many colors it has, and the size.
        [0xff, 0xd8, ..] => data
            .windows(10)
            .filter(|part| part[0] == 0xff && matches!(part[1], 0xc0..=0xcf) && !matches!(part[1], 0xc4 | 0xc8 | 0xcc))
            .filter(|part| part[2] == 0 && matches!(part[9], 1..=4) && part[3] == 8 + 3 * part[9])
            .map(|part| (u32::from(part[7]) << 8 | u32::from(part[8]), u32::from(part[5]) << 8 | u32::from(part[6])))
            .collect(),
        _ => vec![],
    }
}

/// Opens an image as big as fits; any width goes if it is -1. Refuses what no cover is and would fill the memory: a huge
/// one, or one so stretched that the scaled width is. The size comes from the header because GDK may only tell it once
/// the whole image is in memory, and that also leaves out SVG, which can be of any size inside.
pub fn open(data: Vec<u8>, width: i32, height: i32) -> Option<Pixbuf> {
    let fair = |&(w, h): &(u32, u32)| {
        let (w, h) = (u64::from(w), u64::from(h));
        w > 0 && h > 0 && w * h <= 50_000_000 && w <= h * 8 && h <= w * 8
    };
    let sizes = sizes(&data);
    if sizes.is_empty() || !sizes.iter().all(fair) {
        return None;
    }
    let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(data));
    Pixbuf::from_stream_at_scale(&stream, width, height, true, gio::Cancellable::NONE).ok()
}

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
    fn refuses_covers_that_fill_the_memory() {
        let png = |wide, tall| Pixbuf::new(gtk4::gdk_pixbuf::Colorspace::Rgb, false, 8, wide, tall).unwrap().save_to_bufferv("png", &[]).unwrap();
        assert!(open(png(2500, 1), -1, 400).is_none());
        assert!(open(png(1, 2500), 100, 100).is_none());
        let cover = open(png(600, 900), -1, 300).unwrap();
        assert_eq!((cover.width(), cover.height()), (200, 300));
        let cover = open(png(600, 900), 100, 300).unwrap();
        assert_eq!((cover.width(), cover.height()), (100, 150));
        assert!(open(b"not an image".to_vec(), -1, 300).is_none());
        // The same pixels under a header that asks for 30000 on each side.
        let vast = b"GIF89a\x30\x75\x30\x75\x80\0\0\0\0\0\xff\xff\xff,\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0;".to_vec();
        assert_eq!(sizes(&vast), [(30000, 30000)]);
        assert!(open(vast, -1, 300).is_none());
    }

    #[test]
    fn reads_the_size_from_the_header() {
        let image = Pixbuf::new(gtk4::gdk_pixbuf::Colorspace::Rgb, false, 8, 300, 200).unwrap();
        for kind in ["png", "jpeg"] {
            assert_eq!(sizes(&image.save_to_bufferv(kind, &[]).unwrap()), [(300, 200)], "{kind}");
        }
        assert_eq!(sizes(b"GIF89a\x2c\x01\xc8\0"), [(300, 200)]);
        assert_eq!(sizes(b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0\x2b\x01\0\xc7\0\0"), [(300, 200)]);
        // Cut short.
        assert!(sizes(b"\xff\xd8\xff\xe0\0\0").is_empty() && sizes(b"\x89PNG").is_empty());
        // A real JPEG with another size in front, where a thumbnail goes.
        let jpeg = Pixbuf::new(gtk4::gdk_pixbuf::Colorspace::Rgb, false, 8, 3000, 100).unwrap().save_to_bufferv("jpeg", &[]).unwrap();
        let lie = [&jpeg[..2], b"\xff\xe9\0\x0c\xff\xc0\0\x0b\x08\0\xc8\x01\x2c\x01", &jpeg[2..]].concat();
        assert_eq!(sizes(&lie), [(300, 200), (3000, 100)]);
        assert!(open(lie, -1, 300).is_none());
    }

    #[test]
    fn keeps_solid_areas_and_mixes_dots_for_gray() {
        let lit = |gray: f32| atkinson(vec![gray; 40 * 40], 40).into_iter().filter(|lit| *lit).count();
        assert_eq!((lit(0.0), lit(255.0)), (0, 1600));
        assert!((600..1000).contains(&lit(128.0)), "{}", lit(128.0));
    }
}
