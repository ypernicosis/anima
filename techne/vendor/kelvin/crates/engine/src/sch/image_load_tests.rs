use std::path::PathBuf;

use super::items::base64_encode;
use super::screen::SchItem;
use super::{SchError, parse_schematic};

const HEAD: &str = "(kicad_sch (version 20250114) (generator \"eeschema\") (uuid \"11111111-1111-4111-8111-111111111111\") (paper \"A4\") (lib_symbols)\n";

fn picture(name: &str) -> Vec<u8> {
    std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/wximage").join(name)).expect("the fixture is read")
}

fn image(data: &[u8]) -> String {
    format!("(image (at 101.6 101.6) (uuid \"22222222-2222-4222-8222-222222222222\") (data \"{}\"))\n", base64_encode(data))
}

fn text(word: &str, digit: char) -> String {
    format!("(text \"{word}\" (at 50.8 25.4 0) (effects (font (size 1.27 1.27))) (uuid \"{}-3333-4333-8333-333333333333\"))\n", digit.to_string().repeat(8))
}

fn refusal(data: &[u8]) -> Option<String> {
    match parse_schematic(&format!("{HEAD}{})", image(data))) {
        Ok(_) => None,
        Err(SchError::Parse { message, .. }) => Some(message),
        Err(error) => Some(error.to_string()),
    }
}

#[test]
fn a_picture_that_wximage_cannot_read_refuses_the_schematic_with_the_text_of_kicad() {
    let png = picture("rgb8.png");
    let gif = picture("p.gif");
    let jpeg = picture("j420.jpg");
    let mut bad_checksum = png.clone();
    let idat = bad_checksum.windows(4).position(|window| window == b"IEND").unwrap();
    bad_checksum[idat - 9] ^= 1;
    let broken: [&[u8]; 8] = [&png[..png.len() / 2], &bad_checksum, &gif[..13], &picture("gbadsecond.gif"), &jpeg[..20], b"not an image", &[0; 64], b""];
    for (at, data) in broken.into_iter().enumerate() {
        assert_eq!(refusal(data).as_deref(), Some("Failed to read image data."), "case {at}");
    }
    for name in ["rgb8.png", "p.gif", "p_trns.gif", "p8.bmp", "j420.jpg"] {
        assert_eq!(refusal(&picture(name)), None, "{name}");
    }
}

#[test]
fn a_picture_that_kicad_reads_and_kelvin_cannot_decode_still_loads() {
    let bmp = picture("rgb24.bmp");
    let mut targa = vec![0u8; 18 + 12];
    (targa[2], targa[12], targa[14], targa[16]) = (2, 2, 2, 24);
    let others: [&[u8]; 8] = [&bmp[..bmp.len() / 2], b"II*\0....", b"MM\0*....", &[0, 0, 1, 0, 1, 0], b"RIFF....WEBPVP8 ", b"P6 1 1 255 abc", b"/* XPM */\n", &targa];
    for (at, data) in others.into_iter().enumerate() {
        assert_eq!(refusal(data), None, "case {at}");
    }
}

#[test]
fn a_sub_sheet_with_a_bad_picture_keeps_what_stands_before_it_and_reports_the_error() {
    let directory = crate::test_ref::scratch("bad-picture");
    let sheet = "(sheet (at 127 76.2) (size 12.7 12.7) (uuid \"55555555-5555-4555-8555-555555555555\") (property \"Sheetname\" \"SUB\" (at 127 75 0)) (property \"Sheetfile\" \"sub.kicad_sch\" (at 127 90 0)))\n";
    let root = directory.join("t.kicad_sch");
    std::fs::write(&root, format!("{HEAD}{}{sheet})", text("ROOT", '4'))).unwrap();
    std::fs::write(directory.join("sub.kicad_sch"), format!("{HEAD}{}{}{})", text("BEFORE", '7'), image(b"not an image"), text("AFTER", '8'))).unwrap();
    let schematic = super::hierarchy::load_schematic(&root, "t").unwrap();
    let words: Vec<Vec<&str>> = schematic
        .screens
        .iter()
        .map(|loaded| loaded.screen.items.iter().filter_map(|item| match item {
            SchItem::Text(text) => Some(text.text.text.as_str()),
            _ => None,
        })
        .collect())
        .collect();
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(words, [vec!["ROOT"], vec!["BEFORE"]]);
    assert!(schematic.errors.len() == 1 && schematic.errors[0].contains("sub.kicad_sch") && schematic.errors[0].contains("Failed to read image data."), "{:?}", schematic.errors);
}
