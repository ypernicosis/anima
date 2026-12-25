use std::path::PathBuf;

use kelvin_engine::font::add_font_files;
use kelvin_engine::pcb::{parse_board, parse_footprint, write_board, write_footprint};

fn plex() {
    add_font_files(&[PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../app/assets/fonts/IBMPlexMono-Regular.ttf")]);
}

const TEXT: &str = "(at 1 1) (layer \"F.SilkS\") (effects (font (face \"IBM Plex Mono\") (size 1 1)))";

fn embeds_plex(saved: &str) -> bool {
    saved.contains("(name \"IBMPlexMono-Regular.ttf\")") && saved.contains("(type font)")
}

#[test]
fn a_board_that_embeds_fonts_is_saved_with_the_font_files_of_its_own_texts() {
    plex();
    let source = |flag: &str| format!("(kicad_pcb (version 20260206) (generator \"pcbnew\") (gr_text \"a\" {TEXT}) (embedded_fonts {flag}))");
    let saved = write_board(&parse_board(&source("yes")).unwrap());
    assert!(embeds_plex(&saved));
    assert!(!embeds_plex(&write_board(&parse_board(&source("no")).unwrap())));
}

#[test]
fn a_library_footprint_that_embeds_fonts_is_saved_with_them() {
    plex();
    let source = format!("(footprint \"f\" (layer \"F.Cu\") (fp_text user \"a\" {TEXT}) (embedded_fonts yes))");
    assert!(embeds_plex(&write_footprint(&parse_footprint(&source).unwrap())));
}
