use std::io::Cursor;

use image::codecs::gif::GifEncoder;
use image::{Delay, Frame, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use moderation::{Error, Fit, Picture, PicturePrint};

const PIXELS: u32 = 1_000_000;
/// Made with Pillow.
const MOVING_PNG: &[u8] = include_bytes!("moving.png");
const MOVING_WEBP: &[u8] = include_bytes!("moving.webp");
/// Its picture for programs that show no films is redder by 220 and no part of the film: 0, 40, 80.
const HIDDEN: &[u8] = include_bytes!("hidden.png");

/// A picture of soft spots, different for each `seed` up to 22.
fn drawn(width: u32, height: u32, seed: u32) -> RgbImage {
    RgbImage::from_fn(width, height, |x, y| {
        let (x, y) = (x as f32 / width as f32, y as f32 / height as f32);
        let wave = |n: u32| {
            let n = (seed * 7 + n * 13) as f32;
            (x * (n % 11.0 + 3.0) * 2.0 + n).sin() * (y * (n % 7.0 + 4.0) * 2.0 - n).cos()
        };
        Rgb([0, 1, 2].map(|c| ((wave(c) + wave(c + 3)) * 127.0 + 127.0) as u8))
    })
}

fn file(picture: &RgbImage, format: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    picture.write_to(&mut out, format).unwrap();
    out.into_inner()
}

fn opened(picture: &RgbImage) -> Picture {
    Picture::open(&file(picture, ImageFormat::Png), PIXELS).unwrap()
}

fn print(picture: &RgbImage) -> PicturePrint {
    PicturePrint::of(&opened(picture)).unwrap()
}

#[test]
fn all_formats() {
    let drawn = drawn(300, 200, 1);
    let first = print(&drawn);
    for format in [
        ImageFormat::Jpeg,
        ImageFormat::Png,
        ImageFormat::Gif,
        ImageFormat::WebP,
    ] {
        let picture = Picture::open(&file(&drawn, format), PIXELS).unwrap();
        assert_eq!((picture.width(), picture.height()), (300, 200));
        let apart = first.apart(&PicturePrint::of(&picture).unwrap());
        assert!(apart <= PicturePrint::NEAR, "{format:?} {apart}");
    }
    assert_eq!(format!("{:?}", opened(&drawn)), "Picture(300 x 200)");
}

#[test]
fn a_little_changed() {
    let drawn = drawn(600, 400, 1);
    let first = print(&drawn);
    let small = image::imageops::thumbnail(&drawn, 150, 100);
    let mut light = drawn.clone();
    light
        .pixels_mut()
        .for_each(|p| p.0 = p.0.map(|c| c / 5 * 4 + 40));
    let mut stamped = drawn.clone();
    for (x, y) in (540..590).flat_map(|x| (375..390).map(move |y| (x, y))) {
        stamped.put_pixel(x, y, Rgb([255; 3]));
    }
    for (changed, most) in [
        (&small, PicturePrint::NEAR),
        (&light, PicturePrint::NEAR),
        (&stamped, 60),
    ] {
        let apart = first.apart(&print(changed));
        assert!(apart <= most, "{apart}");
    }
    let mirrored = image::imageops::flip_horizontal(&drawn);
    assert!(first.apart(&print(&mirrored)) > PicturePrint::NEAR);
    let again = PicturePrint::of(&opened(&mirrored).mirrored()).unwrap();
    assert_eq!(first, again);
    for seed in 2..=22 {
        let apart = first.apart(&print(&self::drawn(600, 400, seed)));
        assert!(apart > 60, "{seed} {apart}");
    }
}

#[test]
fn print_never_changes() {
    let print = print(&drawn(300, 200, 1));
    assert_eq!(
        print.to_string(),
        "d713c52142d2b5055f22052d553a3d2d5d22552cead182c7aaddbcfa00fffcd2"
    );
    assert_eq!(print.to_string().parse(), Ok(print));
    for text in ["", "00", &"g".repeat(64), &"é".repeat(32)] {
        assert_eq!(text.parse::<PicturePrint>(), Err(Error::BadField("print")));
    }
}

#[test]
fn nothing_to_see() {
    let plain = RgbImage::from_pixel(100, 100, Rgb([200, 10, 10]));
    assert_eq!(PicturePrint::of(&opened(&plain)), None);
    assert_eq!(PicturePrint::of(&opened(&drawn(4, 100, 1))), None);
}

#[test]
fn seen_through() {
    let clear = RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 0]));
    let mut bytes = Cursor::new(Vec::new());
    clear.write_to(&mut bytes, ImageFormat::Png).unwrap();
    let picture = Picture::open(&bytes.into_inner(), PIXELS).unwrap();
    let white = RgbImage::from_pixel(10, 10, Rgb([255; 3]));
    assert_eq!(picture, opened(&white));
}

/// A JPEG of 40 by 20 with a note of the camera that it must be turned by a quarter.
#[test]
fn turned() {
    let mut bytes = file(&drawn(40, 20, 1), ImageFormat::Jpeg);
    let mut exif =
        b"\xFF\xE1\x00\x22Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0"
            .to_vec();
    exif.truncate(36);
    bytes.splice(2..2, exif);
    let picture = Picture::open(&bytes, PIXELS).unwrap();
    assert_eq!((picture.width(), picture.height()), (20, 40));
}

#[test]
fn made_to_fit() {
    let fit = Fit {
        most: 500,
        least: 100,
        bytes: 100_000,
    };
    let size = |picture: &RgbImage, fit: &Fit| {
        let bytes = opened(picture).jpeg(fit).unwrap();
        assert!(bytes.len() <= fit.bytes);
        let picture = Picture::open(&bytes, PIXELS).unwrap();
        (picture.width(), picture.height())
    };
    assert_eq!(size(&drawn(300, 200, 1), &fit), (300, 200));
    assert_eq!(size(&drawn(1000, 600, 1), &fit), (500, 300));
    assert_eq!(size(&drawn(40, 20, 1), &fit), (200, 100));
    assert_eq!(size(&drawn(1000, 10, 1), &fit), (500, 100));
    assert_eq!(size(&drawn(1, 1, 1), &fit), (100, 100));
    // Noise does not become small: fewer pixels, then.
    let mut n = 1_u32;
    let noise = RgbImage::from_fn(500, 500, |_, _| {
        n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        Rgb([(n >> 24) as u8, (n >> 16) as u8, (n >> 8) as u8])
    });
    let small = Fit {
        bytes: 20_000,
        ..fit
    };
    assert!(size(&noise, &small).0 < 500);
    for bad in [
        Fit { most: 0, ..fit },
        Fit { least: 501, ..fit },
        Fit { bytes: 100, ..fit },
        Fit {
            most: 500,
            least: 400,
            bytes: 2000,
        },
    ] {
        assert_eq!(
            opened(&noise).jpeg(&bad).unwrap_err(),
            Error::BadField("fit")
        );
    }
}

fn moving(count: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = GifEncoder::new(&mut out);
    for n in 0..count {
        let still = RgbaImage::from_pixel(8, 8, Rgba([(n * 2) as u8, 0, 0, 255]));
        let delay = Delay::from_numer_denom_ms(100, 1);
        encoder
            .encode_frame(Frame::from_parts(still, 0, 0, delay))
            .unwrap();
    }
    drop(encoder);
    out
}

#[test]
fn stills() {
    let reds = |bytes: &[u8], wanted: usize| -> Vec<u32> {
        let stills = Picture::stills(bytes, PIXELS, wanted).unwrap();
        let fit = Fit {
            most: 8,
            least: 1,
            bytes: 10_000,
        };
        let first = |p: &Picture| {
            let picture = image::load_from_memory(&p.jpeg(&fit).unwrap()).unwrap();
            u32::from(picture.to_rgb8().get_pixel(4, 4).0[0]).div_ceil(2)
        };
        stills.iter().map(first).collect()
    };
    let red = |count: u32, wanted: usize| reds(&moving(count), wanted);
    let near = |all: Vec<u32>, wanted: &[u32]| {
        let same = all.iter().zip(wanted).all(|(a, b)| a.abs_diff(*b) <= 2);
        assert!(all.len() == wanted.len() && same, "{all:?} {wanted:?}");
    };
    near(red(3, 5), &[0, 1, 2]);
    // Twelve stills, each redder by 20; `reds` gives half of it.
    for bytes in [MOVING_PNG, MOVING_WEBP] {
        near(reds(bytes, 2), &[0, 110]);
        near(
            reds(bytes, 12),
            &[0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110],
        );
    }
    near(reds(HIDDEN, 1), &[110]);
    near(reds(HIDDEN, 2), &[110, 40]);
    near(reds(HIDDEN, 20), &[110, 0, 20, 40]);
    near(red(100, 1), &[0]);
    near(red(100, 2), &[0, 99]);
    let five = red(100, 5);
    assert!(five.len() == 5 && five[0] <= 2 && five[4] >= 97, "{five:?}");
    assert!(
        five.windows(2).all(|w| (10..40).contains(&(w[1] - w[0]))),
        "{five:?}"
    );
    let one = Picture::stills(&file(&drawn(1500, 20, 1), ImageFormat::WebP), PIXELS, 4).unwrap();
    assert_eq!((one.len(), one[0].width()), (1, 1024));
    let one = Picture::stills(&file(&drawn(30, 20, 1), ImageFormat::Png), PIXELS, 4).unwrap();
    assert_eq!((one.len(), one[0].width()), (1, 30));
    for count in [0, 21] {
        let error = Picture::stills(&moving(2), PIXELS, count).unwrap_err();
        assert_eq!(error, Error::BadField("count"));
    }
    // 100 stills of 64 pixels are too much for 20 times 300.
    let error = Picture::stills(&moving(100), 300, 5).unwrap_err();
    assert_eq!(error, Error::BadPicture("pixels"));
}

#[test]
fn bad_files() {
    let open = |bytes: &[u8], pixels| {
        let error = Picture::open(bytes, pixels).unwrap_err();
        assert_eq!(Picture::stills(bytes, pixels, 3).unwrap_err(), error);
        error
    };
    for bytes in [
        &b""[..],
        b"text",
        b"<svg/>",
        b"%PDF-1.7",
        b"BM and more",
        b"II*\0 a tiff",
    ] {
        assert_eq!(open(bytes, PIXELS), Error::BadPicture("format"));
    }
    for format in [
        ImageFormat::Jpeg,
        ImageFormat::Png,
        ImageFormat::Gif,
        ImageFormat::WebP,
    ] {
        let bytes = file(&drawn(300, 200, 1), format);
        assert_eq!(
            open(&bytes, 59_999),
            Error::BadPicture("pixels"),
            "{format:?}"
        );
        assert_eq!(
            open(&bytes[..20], PIXELS),
            Error::BadPicture("damaged"),
            "{format:?}"
        );
    }
    assert_eq!(
        open(&vec![0; 64 * 1024 * 1024 + 1], PIXELS),
        Error::TooMuch("picture")
    );
    // 65,535 by 65,535 pixels in some bytes.
    let mut huge = moving(1);
    huge[6..10].fill(0xFF);
    assert_eq!(open(&huge, PIXELS), Error::BadPicture("pixels"));
}

/// Files with bytes changed or missing are read or refused, and nothing else.
#[test]
fn odd_files() {
    let mut n = 1_u64;
    let mut next = move |most: usize| {
        n = n
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (n >> 33) as usize % most
    };
    let drawn = drawn(40, 30, 1);
    let mut files: Vec<Vec<u8>> = [
        ImageFormat::Jpeg,
        ImageFormat::Png,
        ImageFormat::Gif,
        ImageFormat::WebP,
    ]
    .map(|f| file(&drawn, f))
    .into();
    files.extend([moving(4), MOVING_PNG.to_vec(), MOVING_WEBP.to_vec()]);
    for whole in &files {
        for _ in 0..500 {
            let mut bytes = whole.clone();
            for _ in 0..=next(3) {
                let at = next(bytes.len());
                bytes[at] = next(256) as u8;
            }
            if next(4) == 0 {
                bytes.truncate(next(bytes.len()));
            }
            if let Ok(picture) = Picture::open(&bytes, 10_000) {
                let _ = PicturePrint::of(&picture);
                assert!(picture.width() * picture.height() <= 10_000);
            }
            let _ = Picture::stills(&bytes, 10_000, 2);
        }
    }
}
