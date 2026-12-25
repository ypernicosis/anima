const CHECKED_FILES: [&str; 4] = [".kicad_pcb", ".kicad_sch", ".kicad_pro", ".kicad_dru"];

pub fn only_the_board_is_unsaved(unsaved: &[String]) -> bool {
    !unsaved.is_empty() && unsaved.iter().all(|file| file.ends_with(".kicad_pcb") || file.ends_with(".kicad_dru"))
}

pub(super) fn unchecked_files(unsaved: &[String]) -> Vec<&str> {
    unsaved.iter().map(String::as_str).filter(|file| !CHECKED_FILES.iter().any(|kind| file.ends_with(kind))).collect()
}
