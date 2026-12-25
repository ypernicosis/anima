use kelvin_engine::pcb::model3d::s3d_model::SMaterial;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Finish {
    pub name: &'static str,
    pub rgb: [u8; 3],
    pub metallic: u8,
    pub roughness: u8,
    pub alpha: u8,
}

const fn finish(name: &'static str, rgb: [u8; 3], metallic: u8, roughness: u8, alpha: u8) -> Finish {
    Finish { name, rgb, metallic, roughness, alpha }
}

pub const EPOXY: Finish = finish("Epoxy black", [30, 30, 32], 0, 55, 100);
pub const EPOXY_DIMPLE: Finish = finish("Epoxy dimple", [72, 72, 76], 0, 40, 100);
pub const MARKING: Finish = finish("Marking ink", [188, 188, 184], 0, 70, 100);
pub const TIN: Finish = finish("Tin plated", [206, 206, 200], 100, 38, 100);
pub const GOLD: Finish = finish("Gold plated", [224, 190, 112], 100, 30, 100);
pub const COPPER: Finish = finish("Copper", [198, 128, 88], 100, 35, 100);
pub const STEEL: Finish = finish("Stainless steel", [172, 172, 174], 100, 32, 100);
pub const ALUMINIUM: Finish = finish("Aluminium", [214, 216, 220], 100, 28, 100);
pub const BRASS: Finish = finish("Brass", [204, 172, 102], 100, 35, 100);
pub const CERAMIC_TAN: Finish = finish("MLCC ceramic", [158, 122, 90], 0, 50, 100);
pub const CERAMIC_GREY: Finish = finish("Ferrite ceramic", [96, 92, 88], 0, 62, 100);
pub const ALUMINA: Finish = finish("Alumina", [224, 221, 212], 0, 65, 100);
pub const GLASS_BLACK: Finish = finish("Resistor overcoat", [20, 20, 23], 0, 30, 100);
pub const FERRITE: Finish = finish("Ferrite", [62, 62, 66], 0, 70, 100);
pub const INDUCTOR: Finish = finish("Moulded inductor", [52, 54, 58], 0, 58, 100);
pub const TANTALUM: Finish = finish("Tantalum resin", [224, 152, 36], 0, 48, 100);
pub const TANTALUM_BAND: Finish = finish("Tantalum band", [112, 66, 20], 0, 50, 100);
pub const SLEEVE_BLUE: Finish = finish("Sleeve blue", [30, 46, 112], 0, 34, 100);
pub const SLEEVE_BLACK: Finish = finish("Sleeve black", [24, 25, 30], 0, 32, 100);
pub const SLEEVE_STRIPE: Finish = finish("Sleeve stripe", [208, 210, 214], 0, 40, 100);
pub const RUBBER: Finish = finish("Rubber seal", [36, 34, 34], 0, 90, 100);
pub const PLASTIC_BLACK: Finish = finish("Plastic black", [26, 26, 28], 0, 45, 100);
pub const PLASTIC_CREAM: Finish = finish("Plastic natural", [226, 220, 200], 0, 48, 100);
pub const PLASTIC_GREEN: Finish = finish("Plastic green", [36, 112, 62], 0, 45, 100);
pub const PLASTIC_BLUE: Finish = finish("Plastic blue", [28, 72, 158], 0, 45, 100);
pub const PLASTIC_DARK: Finish = finish("Plastic dark grey", [54, 56, 60], 0, 50, 100);
pub const ZIF_GREEN: Finish = finish("ZIF socket green", [44, 140, 108], 0, 42, 100);
pub const ZIF_GROOVE: Finish = finish("ZIF socket channel", [30, 100, 78], 0, 55, 100);
pub const CAVITY: Finish = finish("Cavity shadow", [8, 8, 9], 0, 85, 100);
pub const CARBON_BODY: Finish = finish("Resistor beige", [208, 174, 126], 0, 42, 100);
pub const CARBON_BODY_BLUE: Finish = finish("Resistor blue", [96, 156, 190], 0, 42, 100);
pub const FILM_YELLOW: Finish = finish("Film yellow", [222, 180, 44], 0, 40, 100);
pub const DISC_ORANGE: Finish = finish("Ceramic orange", [204, 112, 40], 0, 45, 100);
pub const DIODE_BLACK: Finish = finish("Diode body", [28, 28, 30], 0, 42, 100);
pub const GLASS_DIODE: Finish = finish("Diode glass", [214, 96, 42], 0, 12, 70);
pub const LED_BASE: Finish = finish("LED substrate", [230, 226, 212], 0, 55, 100);
pub const LENS_RED: Finish = finish("Lens red", [208, 32, 24], 0, 10, 80);
pub const LENS_GREEN: Finish = finish("Lens green", [40, 168, 72], 0, 10, 80);
pub const LENS_YELLOW: Finish = finish("Lens yellow", [232, 190, 28], 0, 10, 80);
pub const LENS_BLUE: Finish = finish("Lens blue", [36, 88, 214], 0, 10, 80);
pub const LENS_ORANGE: Finish = finish("Lens orange", [236, 112, 20], 0, 10, 80);
pub const LENS_CLEAR: Finish = finish("Lens clear", [238, 238, 230], 0, 8, 55);
pub const SUBSTRATE: Finish = finish("Package substrate", [34, 62, 46], 0, 48, 100);
pub const MODULE_BOARD: Finish = finish("Module board", [18, 34, 28], 0, 40, 100);

pub const BAND_BLACK: Finish = finish("Band black", [18, 18, 18], 0, 45, 100);
pub const BAND_BROWN: Finish = finish("Band brown", [112, 64, 28], 0, 45, 100);
pub const BAND_RED: Finish = finish("Band red", [200, 36, 30], 0, 45, 100);
pub const BAND_ORANGE: Finish = finish("Band orange", [240, 120, 20], 0, 45, 100);
pub const BAND_YELLOW: Finish = finish("Band yellow", [240, 210, 30], 0, 45, 100);
pub const BAND_GREEN: Finish = finish("Band green", [40, 140, 64], 0, 45, 100);
pub const BAND_BLUE: Finish = finish("Band blue", [36, 84, 190], 0, 45, 100);
pub const BAND_VIOLET: Finish = finish("Band violet", [130, 56, 166], 0, 45, 100);
pub const BAND_GREY: Finish = finish("Band grey", [124, 124, 124], 0, 45, 100);
pub const BAND_WHITE: Finish = finish("Band white", [236, 236, 232], 0, 45, 100);
pub const BAND_GOLD: Finish = finish("Band gold", [196, 158, 76], 100, 40, 100);
pub const BAND_SILVER: Finish = finish("Band silver", [196, 196, 200], 100, 40, 100);

pub const ALL: &[Finish] = &[
    EPOXY, EPOXY_DIMPLE, MARKING, TIN, GOLD, COPPER, STEEL, ALUMINIUM, BRASS, CERAMIC_TAN, CERAMIC_GREY, ALUMINA, GLASS_BLACK, FERRITE, INDUCTOR, TANTALUM,
    TANTALUM_BAND, SLEEVE_BLUE, SLEEVE_BLACK, SLEEVE_STRIPE, RUBBER, PLASTIC_BLACK, PLASTIC_CREAM, PLASTIC_GREEN, PLASTIC_BLUE, PLASTIC_DARK, CAVITY,
    CARBON_BODY, CARBON_BODY_BLUE, FILM_YELLOW, DISC_ORANGE, DIODE_BLACK, GLASS_DIODE, LED_BASE, LENS_RED, LENS_GREEN, LENS_YELLOW, LENS_BLUE, LENS_ORANGE, LENS_CLEAR,
    SUBSTRATE, MODULE_BOARD, BAND_BLACK, BAND_BROWN, BAND_RED, BAND_ORANGE, BAND_YELLOW, BAND_GREEN, BAND_BLUE, BAND_VIOLET, BAND_GREY, BAND_WHITE,
    BAND_GOLD, BAND_SILVER,
];

impl Finish {
    pub fn srgb(&self) -> [f32; 3] {
        self.rgb.map(|v| f32::from(v) / 255.0)
    }

    pub fn material(&self) -> SMaterial {
        let diffuse = self.srgb();
        let metallic = self.metallic > 0;
        let gloss = 1.0 - f32::from(self.roughness) / 100.0;
        let specular = if metallic { diffuse.map(|v| (v * 0.8 + 0.2).min(1.0)) } else { [0.08 + gloss * 0.18; 3] };
        SMaterial {
            ambient: diffuse.map(|v| v * 0.35),
            diffuse,
            emissive: [0.0; 3],
            specular,
            shininess: if metallic { 0.12 + gloss * 0.3 } else { 0.02 + gloss * 0.2 },
            transparency: 1.0 - f32::from(self.alpha) / 100.0,
        }
    }

    pub fn of(material: &SMaterial) -> Option<Finish> {
        ALL.iter().find(|finish| finish.material() == *material).copied()
    }
}
