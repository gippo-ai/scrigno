//! Pictures of QR codes, drawn by another implementation than the one that reads them.

use super::*;
use image::{DynamicImage, GrayImage, Luma, RgbaImage};
use qrcodegen::{QrCode, QrCodeEcc};

const ADDRESS: &str =
    "otpauth://totp/Shop:anna%40example.com?secret=JBSWY3DPEHPK3PXP&issuer=Shop&algorithm=SHA256&digits=8";

/// A page with the codes side by side, `scale` pixels to a square, dark on light.
fn page(texts: &[&str], scale: u32) -> GrayImage {
    let codes: Vec<QrCode> = texts
        .iter()
        .map(|t| QrCode::encode_text(t, QrCodeEcc::Medium).unwrap())
        .collect();
    let cell = codes.iter().map(|c| c.size() as u32).max().unwrap() + 8;
    GrayImage::from_fn(cell * scale * codes.len() as u32, cell * scale, |x, y| {
        let (n, x) = (x / (cell * scale), x % (cell * scale));
        let (x, y) = ((x / scale) as i32 - 4, (y / scale) as i32 - 4);
        Luma([if codes[n as usize].get_module(x, y) { 20 } else { 235 }])
    })
}

fn read(page: &GrayImage) -> Result<String, Problem> {
    let rgba = DynamicImage::ImageLuma8(page.clone()).into_rgba8();
    from_rgba(rgba.width() as usize, rgba.height() as usize, rgba.as_raw()).map(|a| a.to_string())
}

fn encoded(page: GrayImage, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    DynamicImage::ImageLuma8(page).write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

#[test]
fn the_code_a_site_shows_is_read_at_any_size() {
    for scale in [2, 3, 4, 7, 12, 40] {
        assert_eq!(read(&page(&[ADDRESS], scale)).as_deref(), Ok(ADDRESS), "at {scale}");
    }
}

#[test]
fn a_dark_page_and_a_see_through_picture() {
    let mut dark = page(&[ADDRESS], 5);
    image::imageops::invert(&mut dark);
    assert_eq!(read(&dark).as_deref(), Ok(ADDRESS));

    // black squares on nothing: what is behind them is not black
    let drawn = page(&[ADDRESS], 5);
    let clear = RgbaImage::from_fn(drawn.width(), drawn.height(), |x, y| {
        image::Rgba([0, 0, 0, if drawn.get_pixel(x, y).0[0] < 128 { 255 } else { 0 }])
    });
    let read = from_rgba(clear.width() as usize, clear.height() as usize, clear.as_raw());
    assert_eq!(read.unwrap().as_str(), ADDRESS);
}

#[test]
fn a_small_code_in_a_picture_of_the_whole_screen() {
    let code = page(&[ADDRESS], 6);
    let mut screen = GrayImage::from_fn(5120, 2880, |x, y| {
        Luma([if (x / 9 + y / 30) % 5 == 0 { 90 } else { 245 }])
    });
    image::imageops::overlay(&mut screen, &code, 3100, 1500);
    assert_eq!(read(&screen).as_deref(), Ok(ADDRESS));
}

#[test]
fn a_photo_turned_a_little_and_blurred() {
    let code = page(&[ADDRESS], 10);
    let (w, h) = (code.width() as f32, code.height() as f32);
    let (sin, cos) = 0.2f32.sin_cos();
    let photo = GrayImage::from_fn(900, 900, |x, y| {
        let (x, y) = (x as f32 - 450.0, y as f32 - 450.0);
        let (u, v) = (x * cos + y * sin + w / 2.0, y * cos - x * sin + h / 2.0);
        let inside = u >= 0.0 && v >= 0.0 && u < w && v < h;
        let light = if inside {
            code.get_pixel(u as u32, v as u32).0[0]
        } else {
            200
        };
        // light from one side
        Luma([(f32::from(light) * (0.6 + (x + 450.0) / 2250.0)) as u8])
    });
    assert_eq!(read(&image::imageops::blur(&photo, 1.5)).as_deref(), Ok(ADDRESS));
}

#[test]
fn files_are_told_apart_by_their_contents() {
    let dir = std::env::temp_dir().join(format!("scrigno-qr-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("code.txt");
    for format in [ImageFormat::Png, ImageFormat::Jpeg] {
        std::fs::write(&file, encoded(page(&[ADDRESS], 6), format)).unwrap();
        assert_eq!(from_file(&file).unwrap().as_str(), ADDRESS, "{format:?}");
    }
    std::fs::write(&file, ADDRESS).unwrap();
    assert_eq!(from_file(&file), Err(Problem::NotAPicture));
    assert_eq!(from_file(&dir), Err(Problem::Unreadable), "a folder");
    assert_eq!(from_file(&dir.join("missing")), Err(Problem::Unreadable));
    std::fs::File::create(&file).unwrap().set_len(MAX_FILE + 1).unwrap();
    assert_eq!(from_file(&file), Err(Problem::TooLarge));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_picture_that_says_it_is_huge_is_refused_before_it_is_decoded() {
    // the size is in the first chunk of a PNG, with a checksum: a true one, of a picture of one colour
    let wide = encoded(GrayImage::new(MAX_SIDE + 1, 1), ImageFormat::Png);
    assert_eq!(from_picture(&wide), Err(Problem::TooLarge));
    assert_eq!(from_rgba(MAX_SIDE as usize + 1, 1, &[]), Err(Problem::TooLarge));
}

#[test]
fn what_is_not_one_account_is_named() {
    let hotp = "otpauth://hotp/Shop:anna?secret=JBSWY3DPEHPK3PXP&counter=1";
    let transfer = "otpauth-migration://offline?data=CgkKBWhlbGxvEgA%3D";
    let other = "otpauth://totp/Bank:anna?secret=JBSWY3DPEHPK3PXP";
    for (texts, problem) in [
        (&["https://example.com/app"][..], Problem::SomethingElse),
        (&["otpauth://totp/Shop:anna?issuer=Shop"], Problem::SomethingElse),
        (&[hotp], Problem::Counter),
        (&[transfer], Problem::Transfer),
        (&[ADDRESS, other], Problem::Several),
    ] {
        assert_eq!(read(&page(texts, 4)), Err(problem), "{texts:?}");
    }
    assert_eq!(read(&GrayImage::new(300, 200)), Err(Problem::NoCode));
}

#[test]
fn another_code_or_the_same_twice_does_not_get_in_the_way() {
    assert_eq!(
        read(&page(&["https://example.com/app", ADDRESS], 4)).as_deref(),
        Ok(ADDRESS)
    );
    assert_eq!(read(&page(&[ADDRESS, ADDRESS], 4)).as_deref(), Ok(ADDRESS));
}

#[test]
fn an_address_in_capitals_is_stored_in_its_usual_form() {
    // capitals make a smaller QR code, so some sites use them
    let read = read(&page(&["OTPAUTH://TOTP/SHOP:ANNA?SECRET=JBSWY3DPEHPK3PXP"], 4)).unwrap();
    assert_eq!(read, "otpauth://totp/SHOP:ANNA?SECRET=JBSWY3DPEHPK3PXP");
    assert!(Totp::parse(&read).is_some());
}

/// Found by the fuzzer: three corners that make the reader stop at one of its own assertions.
#[test]
fn a_picture_the_reader_stops_at_has_no_code() {
    let picture = squares(include_bytes!("../../fuzz/seeds/qr_squares/stops-the-reader")).unwrap();
    assert_eq!(picture.codes(false), []);
    let rgba: Vec<u8> = picture.pixels.iter().flat_map(|p| [*p, *p, *p, 255]).collect();
    assert_eq!(from_rgba(picture.width, picture.height, &rgba), Err(Problem::NoCode));
}

/// Found by the fuzzer: corners that sent the reader searching far outside the picture. It took half a second where a
/// picture of this size takes a few thousandths; the limit leaves room for a slow computer.
#[test]
fn a_search_does_not_leave_the_picture() {
    let picture = squares(include_bytes!("../../fuzz/seeds/qr_squares/slow-to-search")).unwrap();
    let start = std::time::Instant::now();
    assert_eq!(picture.codes(false), []);
    assert!(start.elapsed().as_millis() < 250, "{:?}", start.elapsed());
}

mod hostile_input {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        #[test]
        fn bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..512)) {
            let _ = from_picture(&bytes);
        }

        #[test]
        fn a_damaged_picture_never_panics(at in any::<prop::sample::Index>(), with in any::<u8>()) {
            let mut bytes = encoded(page(&[ADDRESS], 2), ImageFormat::Jpeg);
            let at = at.index(bytes.len());
            bytes[at] = with;
            let _ = from_picture(&bytes);
        }

        #[test]
        fn pixels_never_panic(width in 0usize..60, height in 0usize..60, seed in prop::collection::vec(any::<u8>(), 1..97)) {
            let rgba: Vec<u8> = seed.iter().copied().cycle().take(width * height * 4).collect();
            let _ = from_rgba(width, height, &rgba);
        }

        #[test]
        fn any_account_comes_back_as_it_was(account in "[a-z0-9.@%-]{0,40}", secret in "[A-Z2-7]{16,64}") {
            let address = format!("otpauth://totp/{account}?secret={secret}");
            prop_assume!(Totp::parse(&address).is_some());
            prop_assert_eq!(read(&page(&[&address], 4)), Ok(address));
        }
    }
}
