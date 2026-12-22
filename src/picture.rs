//! Pictures: opened within limits, their fingerprints, smaller ones for the services.

use std::fmt;
use std::io::Cursor;
use std::str::FromStr;

use image::codecs::gif::GifDecoder;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::imageops::{FilterType, resize, thumbnail};
use image::{
    AnimationDecoder, DynamicImage, Frame, ImageDecoder, ImageError, ImageFormat, ImageReader,
    Limits, Rgb, RgbImage, RgbaImage,
};

use crate::error::Error;
use crate::fit::Fit;

/// How large a file may be.
const BYTES: usize = 64 * 1024 * 1024;
/// The longest side a picture may have.
const SIDE: u32 = 65_535;
/// The longest side of a still that is kept.
const STILL: u32 = 1024;
/// How many stills at most.
const STILLS: usize = 20;

/// A picture that has been read: JPEG, PNG, GIF or WebP.
#[derive(Clone, PartialEq)]
pub struct Picture(RgbImage);

impl fmt::Debug for Picture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Picture({} x {})", self.0.width(), self.0.height())
    }
}

impl Picture {
    /// Reads a picture from anybody; of a moving one the first still. `pixels` is how many it may have: 50,000,000 are what good cameras make, and each needs up to 12 bytes of memory while it is read.
    ///
    /// It is turned as its camera says, and what can be seen through is white.
    pub fn open(bytes: &[u8], pixels: u32) -> Result<Self, Error> {
        let mut reader = ImageReader::with_format(Cursor::new(bytes), format(bytes)?);
        reader.limits(limits(pixels));
        let mut decoder = reader.into_decoder().map_err(wrong)?;
        size(&decoder, pixels)?;
        let turned = decoder.orientation().map_err(wrong)?;
        let mut picture = DynamicImage::from_decoder(decoder).map_err(wrong)?;
        picture.apply_orientation(turned);
        Ok(Self(match picture {
            DynamicImage::ImageRgb8(picture) => picture,
            other if !other.color().has_alpha() => other.into_rgb8(),
            other => on_white(&other.into_rgba8()),
        }))
    }

    /// `count` stills, 1 to 20, of a moving GIF, PNG or WebP, from its beginning to its end, no side longer than 1024; one if it does not move. The first is what [`Picture::open`] reads, also where a moving PNG has a picture of its own for programs that show no films. All stills together may have 20 times `pixels`: it must read them all.
    pub fn stills(bytes: &[u8], pixels: u32, count: usize) -> Result<Vec<Self>, Error> {
        if !(1..=STILLS).contains(&count) {
            return Err(Error::BadField("count"));
        }
        let input = Cursor::new(bytes);
        let mut hidden = None;
        let frames = match format(bytes)? {
            ImageFormat::Gif => {
                let mut decoder = GifDecoder::new(input).map_err(wrong)?;
                decoder.set_limits(limits(pixels)).map_err(wrong)?;
                size(&decoder, pixels)?;
                Some(decoder.into_frames())
            }
            ImageFormat::Png => {
                let decoder = PngDecoder::with_limits(input, limits(pixels)).map_err(wrong)?;
                size(&decoder, pixels)?;
                let moves = decoder.is_apng().map_err(wrong)?;
                if moves && !begins_film(bytes) {
                    let decoder = PngDecoder::with_limits(Cursor::new(bytes), limits(pixels));
                    let picture = decoder
                        .and_then(DynamicImage::from_decoder)
                        .map_err(wrong)?;
                    hidden = Some(Ok(Frame::new(picture.into_rgba8())));
                }
                let moving = moves.then(|| decoder.apng().map(AnimationDecoder::into_frames));
                moving.transpose().map_err(wrong)?
            }
            ImageFormat::WebP => {
                let mut decoder = WebPDecoder::new(input).map_err(wrong)?;
                decoder.set_limits(limits(pixels)).map_err(wrong)?;
                size(&decoder, pixels)?;
                decoder.has_animation().then(|| decoder.into_frames())
            }
            _ => None,
        };
        let Some(frames) = frames else {
            return Ok(vec![Self::open(bytes, pixels)?.within(STILL)]);
        };
        // Nobody knows beforehand how many there are: keep every one, then every second, every fourth.
        let (mut kept, mut step, mut last, mut read) = (Vec::new(), 1, None, 0_u64);
        for (i, frame) in hidden.into_iter().chain(frames).enumerate() {
            let frame = frame.map_err(wrong)?.into_buffer();
            read += u64::from(frame.width()) * u64::from(frame.height());
            if read > u64::from(pixels) * 20 {
                return Err(Error::BadPicture("pixels"));
            }
            if !i.is_multiple_of(step) {
                last = Some(frame);
                continue;
            }
            if kept.len() == count * 2 {
                kept = kept.into_iter().step_by(2).collect();
                step *= 2;
            }
            kept.push(Self(on_white(&frame)).within(STILL));
            last = None;
        }
        kept.extend(last.map(|frame| Self(on_white(&frame)).within(STILL)));
        let all = kept.len();
        if all == 0 {
            return Err(Error::BadPicture("damaged"));
        }
        if all > count {
            // Spread evenly, the first and the last among them.
            let place = |n: usize| n * (all - 1) / (count - 1).max(1);
            let mut wanted = (0..count).map(place).peekable();
            let mut i = 0..;
            kept.retain(|_| wanted.next_if_eq(&i.next().unwrap_or(0)).is_some());
        }
        Ok(kept)
    }

    /// How wide it is, in pixels.
    pub fn width(&self) -> u32 {
        self.0.width()
    }

    /// How high it is, in pixels.
    pub fn height(&self) -> u32 {
        self.0.height()
    }

    /// As in a mirror: people turn a picture round so that it is not known again.
    pub fn mirrored(&self) -> Self {
        Self(image::imageops::flip_horizontal(&self.0))
    }

    /// A JPEG that a service takes: made smaller or larger if need be, with grey at the sides if it is too narrow. It holds no name, place or camera.
    pub fn jpeg(&self, fit: &Fit) -> Result<Vec<u8>, Error> {
        if fit.most == 0 || fit.least > fit.most || fit.bytes < 1024 {
            return Err(Error::BadField("fit"));
        }
        let mut most = fit.most.min(SIDE);
        loop {
            let picture = self.fitted(most, fit.least);
            for quality in [85, 70, 50] {
                let mut out = Vec::new();
                let done = JpegEncoder::new_with_quality(&mut out, quality).encode_image(&picture);
                done.map_err(|_| Error::BadField("fit"))?;
                if out.len() <= fit.bytes {
                    return Ok(out);
                }
            }
            let long = picture.width().max(picture.height());
            most = long / 2;
            if most < fit.least.max(1) {
                return Err(Error::BadField("fit"));
            }
        }
    }

    fn fitted(&self, most: u32, least: u32) -> RgbImage {
        let small = shrunk(&self.0, most);
        let small = small.as_ref().unwrap_or(&self.0);
        let (width, height) = small.dimensions();
        let (short, long) = (width.min(height), width.max(height));
        if short >= least {
            return small.clone();
        }
        // Larger, but not beyond the longest side; the rest is filled up.
        let factor = (f64::from(least) / f64::from(short)).min(f64::from(most) / f64::from(long));
        let grown = |side: u32| ((f64::from(side) * factor).round() as u32).clamp(1, most);
        let large = resize(small, grown(width), grown(height), FilterType::Triangle);
        let (wide, high) = (large.width().max(least), large.height().max(least));
        let mut out = RgbImage::from_pixel(wide, high, Rgb([128; 3]));
        let (left, top) = ((wide - large.width()) / 2, (high - large.height()) / 2);
        image::imageops::replace(&mut out, &large, left.into(), top.into());
        out
    }

    /// The same picture with no side longer than that.
    fn within(self, most: u32) -> Self {
        shrunk(&self.0, most).map_or(self, Self)
    }
}

/// A smaller one, if a side is longer than that.
fn shrunk(picture: &RgbImage, most: u32) -> Option<RgbImage> {
    let (width, height) = picture.dimensions();
    let long = width.max(height);
    let small = |side: u32| {
        let side = u64::from(side) * u64::from(most) / u64::from(long);
        u32::try_from(side).unwrap_or(most).max(1)
    };
    (long > most).then(|| thumbnail(picture, small(width), small(height)))
}

fn format(bytes: &[u8]) -> Result<ImageFormat, Error> {
    if bytes.len() > BYTES {
        return Err(Error::TooMuch("picture"));
    }
    match image::guess_format(bytes) {
        Ok(format)
            if matches!(
                format,
                ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::Gif | ImageFormat::WebP
            ) =>
        {
            Ok(format)
        }
        _ => Err(Error::BadPicture("format")),
    }
}

/// Whether the picture of a moving PNG is the first of its film: then a part `fcTL` stands before it.
fn begins_film(bytes: &[u8]) -> bool {
    let mut rest = bytes.get(8..).unwrap_or_default();
    while let Some((head, after)) = rest.split_first_chunk::<8>() {
        let [a, b, c, d, name @ ..] = *head;
        match &name {
            b"fcTL" => return true,
            b"IDAT" => return false,
            _ => {}
        }
        // Its bytes, and four to check them.
        let size = u32::from_be_bytes([a, b, c, d]) as usize;
        rest = after.get(size.saturating_add(4)..).unwrap_or_default();
    }
    true
}

fn limits(pixels: u32) -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(SIDE);
    limits.max_image_height = Some(SIDE);
    limits.max_alloc = Some(u64::from(pixels) * 8 + 1024 * 1024);
    limits
}

fn size(decoder: &impl ImageDecoder, pixels: u32) -> Result<(), Error> {
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 {
        return Err(Error::BadPicture("damaged"));
    }
    if u64::from(width) * u64::from(height) > u64::from(pixels) || width.max(height) > SIDE {
        return Err(Error::BadPicture("pixels"));
    }
    Ok(())
}

fn wrong(error: ImageError) -> Error {
    match error {
        ImageError::Limits(_) => Error::BadPicture("pixels"),
        ImageError::Unsupported(_) => Error::BadPicture("format"),
        _ => Error::BadPicture("damaged"),
    }
}

fn on_white(picture: &RgbaImage) -> RgbImage {
    let mut out = RgbImage::new(picture.width(), picture.height());
    for (to, from) in out.pixels_mut().zip(picture.pixels()) {
        let [r, g, b, a] = from.0.map(u32::from);
        *to = Rgb([r, g, b].map(|c| ((c * a + 255 * (255 - a) + 127) / 255) as u8));
    }
    out
}

/// The fingerprint of a picture: PDQ by Meta, 256 bits. Two pictures that look nearly the same have nearly the same one.
///
/// Written and read as 64 hexadecimal digits, as lists of such fingerprints are exchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PicturePrint(pub [u8; 32]);

/// The side of the picture of which the fingerprint is made, and of the part of its waves that is kept.
const GRID: usize = 64;
const WAVES: usize = 16;

impl PicturePrint {
    /// Up to so many of the 256 bits apart two pictures are nearly the same.
    pub const NEAR: u32 = 31;

    /// Of a picture. None if there is too little to see on it, such as one colour only: all these look the same.
    pub fn of(picture: &Picture) -> Option<Self> {
        let (print, quality) = pdq(&picture.0)?;
        (quality >= 50).then_some(print)
    }

    /// How many bits are different, 0 to 256.
    pub fn apart(&self, other: &Self) -> u32 {
        let pairs = self.0.iter().zip(other.0);
        pairs.map(|(a, b)| (a ^ b).count_ones()).sum()
    }
}

impl fmt::Display for PicturePrint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

impl FromStr for PicturePrint {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Error> {
        let bad = || Error::BadField("print");
        let mut out = [0; 32];
        if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(bad());
        }
        for (i, byte) in out.iter_mut().enumerate() {
            let digits = text.get(i * 2..i * 2 + 2).ok_or_else(bad)?;
            *byte = u8::from_str_radix(digits, 16).map_err(|_| bad())?;
        }
        Ok(Self(out))
    }
}

/// The fingerprint and how much there is to see, 0 to 100, as the paper of PDQ says: in grey, blurred, 64 by 64 points, of which the longest waves; each longer or shorter than half of them.
fn pdq(picture: &RgbImage) -> Option<(PicturePrint, u32)> {
    let small;
    let picture = if picture.width().max(picture.height()) > 512 {
        small = thumbnail(picture, 512, 512);
        &small
    } else {
        picture
    };
    let (width, height) = (picture.width() as usize, picture.height() as usize);
    if width < 5 || height < 5 {
        return None;
    }
    let grey = picture.pixels().map(|Rgb([r, g, b])| {
        0.299 * f32::from(*r) + 0.587 * f32::from(*g) + 0.114 * f32::from(*b)
    });
    let grey: Vec<f32> = grey.collect();
    // Along the rows, then along the columns: each time turned.
    let points = blurred(&blurred(&grey, width), height);
    let step = |a: &f32, b: &f32| (((a - b) * 100.0 / 255.0) as i32).unsigned_abs();
    let down: u32 = (points.iter().zip(points.iter().skip(GRID)))
        .map(|(a, b)| step(a, b))
        .sum();
    let along: u32 = (points.chunks(GRID))
        .flat_map(|row| row.iter().zip(row.iter().skip(1)))
        .map(|(a, b)| step(a, b))
        .sum();
    let quality = ((down + along) / 90).min(100);
    // The same step twice, with rows and columns changed: 64 x 64, 16 x 64, 16 x 16.
    let waves = waves(&waves(&points));
    let mut sorted = waves.clone();
    sorted.sort_by(f32::total_cmp);
    let median = sorted.get(sorted.len() / 2 - 1).copied()?;
    let mut print = [0; 32];
    for (i, _) in waves.iter().enumerate().filter(|(_, wave)| **wave > median) {
        if let Some(byte) = print.get_mut(31 - i / 8) {
            *byte |= 1 << (i % 8);
        }
    }
    Some((PicturePrint(print), quality))
}

/// 64 points of every row, evenly spread, and written as columns. Each is what is left of it after the row was blurred twice.
fn blurred(points: &[f32], width: usize) -> Vec<f32> {
    let window = width.div_ceil(2 * GRID);
    let right = window / 2 + 1;
    let near = |x: usize| (x + right).saturating_sub(window)..(x + right).min(width);
    let mut out = Vec::with_capacity(GRID * points.len() / width);
    for i in 0..GRID {
        let outer = near((2 * i + 1) * width / (2 * GRID));
        let (from, to) = (near(outer.start).start, near(outer.end - 1).end);
        // How much of each point around it is in it.
        let mut parts = vec![0.0_f32; to - from];
        for x in outer.clone() {
            let inner = near(x);
            let part = 1.0 / (outer.len() * inner.len()) as f32;
            let inner = parts.get_mut(inner.start - from..inner.end - from);
            inner
                .unwrap_or_default()
                .iter_mut()
                .for_each(|p| *p += part);
        }
        for row in points.chunks_exact(width) {
            let row = row.get(from..to).unwrap_or_default();
            out.push(
                row.iter()
                    .zip(&parts)
                    .map(|(point, part)| point * part)
                    .sum(),
            );
        }
    }
    out
}

/// The first 16 waves of the cosine transform along the columns of 64 points, written as rows.
fn waves(points: &[f32]) -> Vec<f32> {
    let width = points.len() / GRID;
    let turn = std::f64::consts::PI / (2 * GRID) as f64;
    let scale = (2.0 / GRID as f64).sqrt();
    let table: Vec<f64> = (0..WAVES * GRID)
        .map(|i| scale * (turn * ((i / GRID + 1) * (2 * (i % GRID) + 1)) as f64).cos())
        .collect();
    let mut out = Vec::with_capacity(width * WAVES);
    for x in 0..width {
        let column = || points.iter().skip(x).step_by(width);
        for wave in table.as_chunks::<GRID>().0 {
            let parts = column().zip(wave).map(|(p, w)| f64::from(*p) * w);
            out.push(parts.sum::<f64>() as f32);
        }
    }
    out
}
