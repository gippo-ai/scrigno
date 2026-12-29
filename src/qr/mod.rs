//! Reads the one-time code address (`otpauth://totp/…`) out of a picture of a QR code: the one a site shows when
//! two-step verification is turned on.
//!
//! The picture is untrusted: only PNG and JPEG are read, its size is bounded before it is decoded, and the reader runs
//! where a panic of its own becomes "nothing found" (`rqrr` guards its internal rules with assertions).

use crate::totp::Totp;
use image::{ImageFormat, ImageReader, Limits};
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::Path;
use zeroize::Zeroizing;

/// The largest file read: a photo of a phone is well below it.
const MAX_FILE: u64 = 32 * 1024 * 1024;
/// The longest side of a picture, and the memory it may take once decoded.
const MAX_SIDE: u32 = 12_000;
const MAX_DECODED: u64 = 256 * 1024 * 1024;
/// A larger picture is made smaller before the search, so that the search takes a moment.
const SEARCH_SIDE: usize = 3_000;

const SCHEME: &str = "otpauth://totp/";

/// Why a picture gave no one-time code.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Problem {
    /// The file cannot be read.
    Unreadable,
    /// Not a PNG or JPEG, or damaged.
    NotAPicture,
    TooLarge,
    /// No QR code was found, or none that can be read.
    NoCode,
    /// There is a QR code, but it is about something else.
    SomethingElse,
    /// Codes that go by a counter instead of the time (RFC 4226).
    Counter,
    /// The code with which an authenticator app hands over many accounts at once.
    Transfer,
    /// More than one account: which one is meant is not ours to guess.
    Several,
}

/// The one-time code address in a picture file.
pub fn from_file(path: &Path) -> Result<Zeroizing<String>, Problem> {
    // asked before opening it: a named pipe would keep the window waiting for ever
    if !std::fs::metadata(path).is_ok_and(|m| m.is_file()) {
        return Err(Problem::Unreadable);
    }
    let file = File::open(path).map_err(|_| Problem::Unreadable)?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Problem::Unreadable)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(Problem::TooLarge);
    }
    from_picture(&bytes)
}

/// The one-time code address in the bytes of a PNG or JPEG.
pub fn from_picture(bytes: &[u8]) -> Result<Zeroizing<String>, Problem> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| Problem::NotAPicture)?;
    if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg)) {
        return Err(Problem::NotAPicture);
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_DECODED);
    reader.limits(limits);
    let picture = reader.decode().map_err(|e| match e {
        image::ImageError::Limits(_) => Problem::TooLarge,
        _ => Problem::NotAPicture,
    })?;
    let rgba = picture.into_rgba8();
    from_rgba(rgba.width() as usize, rgba.height() as usize, rgba.as_raw())
}

/// The one-time code address in a picture given as rows of red, green, blue and opacity.
pub fn from_rgba(width: usize, height: usize, rgba: &[u8]) -> Result<Zeroizing<String>, Problem> {
    if width.max(height) > MAX_SIDE as usize {
        return Err(Problem::TooLarge);
    }
    if width == 0 || height == 0 || rgba.len() != width * height * 4 {
        return Err(Problem::NotAPicture);
    }
    let grey = Grey {
        width,
        height,
        pixels: rgba.as_chunks::<4>().0.iter().map(|p| lightness(*p)).collect(),
    };
    let whole = grey.smaller(width.max(height).div_ceil(SEARCH_SIDE));
    // at half the size the grain of a photo and the rows of a screen even out
    let half = whole.smaller(2);
    let mut texts = Vec::new();
    for (picture, inverted) in [(&whole, false), (&whole, true), (&half, false), (&half, true)] {
        texts.extend(picture.codes(inverted));
        match pick(&texts) {
            Err(Problem::NoCode | Problem::SomethingElse) => {}
            settled => return settled,
        }
    }
    pick(&texts)
}

/// How light a pixel is, on the white page a see-through picture is meant for (the weights of ITU-R BT.601).
fn lightness([r, g, b, opacity]: [u8; 4]) -> u8 {
    let grey = (u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114) / 1000;
    let opacity = u32::from(opacity);
    ((grey * opacity + 255 * (255 - opacity)) / 255) as u8
}

/// A picture in shades of grey. Freed memory is wiped (`zeroizing_alloc.rs`), so it needs no care of its own.
struct Grey {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

impl Grey {
    /// The picture with every square of `by` pixels made one, their average.
    fn smaller(&self, by: usize) -> Grey {
        let (width, height) = (self.width.div_ceil(by), self.height.div_ceil(by));
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let (mut sum, mut count) = (0, 0);
                for row in y * by..(y * by + by).min(self.height) {
                    let start = row * self.width;
                    for pixel in &self.pixels[start + x * by..start + (x * by + by).min(self.width)] {
                        sum += u32::from(*pixel);
                        count += 1;
                    }
                }
                pixels.push((sum / count) as u8);
            }
        }
        Grey { width, height, pixels }
    }

    /// The text of every QR code in the picture; `inverted` looks for light codes on a dark page.
    fn codes(&self, inverted: bool) -> Vec<Zeroizing<String>> {
        let flip = if inverted { 0xff } else { 0 };
        let read = caught(|| {
            let at = |x, y| self.pixels[y * self.width + x] ^ flip;
            let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(self.width, self.height, at);
            let grids = prepared.detect_grids();
            let texts = grids.iter().filter_map(|grid| grid.decode().ok());
            texts.map(|(_, text)| Zeroizing::new(text)).collect()
        });
        read.unwrap_or_default()
    }
}

/// What the reader answers, or nothing where it stops at one of its assertions.
fn caught<T>(read: impl FnOnce() -> T + std::panic::UnwindSafe) -> Option<T> {
    // the fuzzer ends the program at any panic, caught or not: these are expected, all the others are still found
    #[cfg(fuzzing)]
    let hook = {
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        hook
    };
    let answer = std::panic::catch_unwind(read).ok();
    #[cfg(fuzzing)]
    std::panic::set_hook(hook);
    answer
}

/// The one-time code address among what the QR codes of a picture say, if there is exactly one.
fn pick(texts: &[Zeroizing<String>]) -> Result<Zeroizing<String>, Problem> {
    let mut found: Option<Zeroizing<String>> = None;
    let mut problem = if texts.is_empty() {
        Problem::NoCode
    } else {
        Problem::SomethingElse
    };
    for text in texts {
        let text = text.trim();
        // the scheme and the kind are the same in capitals (RFC 3986), but what is stored has one form
        let starts = |with: &str| text.get(..with.len()).is_some_and(|s| s.eq_ignore_ascii_case(with));
        if starts(SCHEME) {
            let address = Zeroizing::new(format!("{SCHEME}{}", &text[SCHEME.len()..]));
            if Totp::parse(&address).is_none() {
                continue;
            }
            if found.as_ref().is_some_and(|f| *f != address) {
                return Err(Problem::Several);
            }
            found = Some(address);
        } else if starts("otpauth://hotp/") {
            problem = Problem::Counter;
        } else if starts("otpauth-migration://") {
            problem = Problem::Transfer;
        }
    }
    found.ok_or(problem)
}

/// The search in a code given as its own squares, dark or light: the shortest way for the fuzzer to the reader's
/// inner parts, which a picture seldom reaches.
#[cfg(any(fuzzing, test))]
fn squares(data: &[u8]) -> Option<Grey> {
    let (side, bits) = data.split_first()?;
    let side = usize::from(*side % 64) + 11;
    let (margin, scale) = (4, 3);
    let width = (side + 2 * margin) * scale;
    let dark = |x: usize, y: usize| {
        let (Some(x), Some(y)) = ((x / scale).checked_sub(margin), (y / scale).checked_sub(margin)) else {
            return false;
        };
        let n = y * side + x;
        x < side && y < side && bits.get(n / 8).is_some_and(|b| b >> (n % 8) & 1 == 1)
    };
    let pixels: Vec<u8> = (0..width * width)
        .map(|n| if dark(n % width, n / width) { 0 } else { 255 })
        .collect();
    Some(Grey {
        width,
        height: width,
        pixels,
    })
}

#[cfg(fuzzing)]
pub fn fuzz_squares(data: &[u8]) {
    if let Some(picture) = squares(data) {
        let _ = pick(&picture.codes(false));
    }
}

#[cfg(test)]
mod tests;
