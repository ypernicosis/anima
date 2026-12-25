// Port of KiCad 10.0.8 thirdparty/nanosvg/nanosvg.cpp (nsvg__colors without NANOSVG_ALL_COLOR_KEYWORDS).

pub(super) const NAMED_COLORS: &[(&str, u32)] = &[
    ("red", 0x0000ff),
    ("green", 0x008000),
    ("blue", 0xff0000),
    ("yellow", 0x00ffff),
    ("cyan", 0xffff00),
    ("magenta", 0xff00ff),
    ("black", 0x000000),
    ("grey", 0x808080),
    ("gray", 0x808080),
    ("white", 0xffffff),
];
