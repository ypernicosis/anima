// Port of KiCad 10.0.8 pcbnew/specctra_import_export/specctra.h and specctra.cpp: SHAPE, PIN, IMAGE, PADSTACK, LIBRARY.

use super::model::{format_elem, Keepout, Point, Rule, ShapeDescriptor, UnitRes, Window};
use super::out::{g6, Out};
use super::tokens::T;
use std::cmp::Ordering;

#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub kind: T,
    pub shape: Option<ShapeDescriptor>,
    pub connect: T,
    pub windows: Vec<Window>,
}

impl Shape {
    pub fn new(kind: T) -> Shape {
        Shape { kind, shape: None, connect: T::on, windows: Vec::new() }
    }

    pub fn format(&self, out: &mut Out, nest_level: usize) {
        out.print(nest_level, &format!("({} ", self.kind.text()));

        if let Some(shape) = &self.shape {
            shape.format(out, 0);
        }

        if self.connect == T::off {
            out.print(0, &format!("(connect {})", self.connect.text()));
        }

        if self.windows.is_empty() {
            out.print(0, ")\n");
        } else {
            out.print(0, "\n");
            for window in &self.windows {
                window.format(out, nest_level + 1);
            }
            out.print(nest_level, ")\n");
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pin {
    pub padstack_id: String,
    pub rotation: f64,
    pub is_rotated: bool,
    pub pin_id: String,
    pub vertex: Point,
    pub ki_net_code: i32,
}

impl Pin {
    pub fn set_rotation(&mut self, rotation: f64) {
        self.rotation = rotation;
        self.is_rotated = rotation != 0.0;
    }

    pub fn set_vertex(&mut self, point: Point) {
        self.vertex = point;
        self.vertex.fix_negative_zero();
    }

    pub fn format(&self, out: &mut Out, nest_level: usize) {
        let padstack = out.quote(&self.padstack_id);
        if self.is_rotated {
            out.print(nest_level, &format!("(pin {padstack} (rotate {})", g6(self.rotation)));
        } else {
            out.print(nest_level, &format!("(pin {padstack}"));
        }
        out.print(0, &format!(" {} {} {})\n", out.quote(&self.pin_id), g6(self.vertex.x), g6(self.vertex.y)));
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub image_id: String,
    pub side: T,
    pub unit: Option<UnitRes>,
    pub kids: Vec<Shape>,
    pub pins: Vec<Pin>,
    pub rules: Option<Rule>,
    pub place_rules: Option<Rule>,
    pub keepouts: Vec<Keepout>,
    pub duplicated: i32,
}

impl Default for Image {
    fn default() -> Image {
        Image {
            image_id: String::new(),
            side: T::both,
            unit: None,
            kids: Vec::new(),
            pins: Vec::new(),
            rules: None,
            place_rules: None,
            keepouts: Vec::new(),
            duplicated: 0,
        }
    }
}

impl Image {
    pub fn get_image_id(&self) -> String {
        if self.duplicated != 0 {
            format!("{}::{}", self.image_id, self.duplicated)
        } else {
            self.image_id.clone()
        }
    }

    pub fn format(&self, out: &mut Out, nest_level: usize) {
        let image_id = self.get_image_id();
        out.print(nest_level, &format!("(image {}", out.quote(&image_id)));
        self.format_contents(out, nest_level + 1);
        out.print(nest_level, ")\n");
    }

    pub fn format_contents(&self, out: &mut Out, nest_level: usize) {
        if self.side != T::both {
            out.print(0, &format!(" (side {})", self.side.text()));
        }

        out.print(0, "\n");

        if let Some(unit) = &self.unit {
            unit.format(out, nest_level);
        }

        for kid in &self.kids {
            kid.format(out, nest_level);
        }

        for pin in &self.pins {
            pin.format(out, nest_level);
        }

        if let Some(rules) = &self.rules {
            rules.format(out, nest_level);
        }

        if let Some(place_rules) = &self.place_rules {
            place_rules.format(out, nest_level);
        }

        for keepout in &self.keepouts {
            keepout.format(out, nest_level);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Padstack {
    pub padstack_id: String,
    pub unit: Option<UnitRes>,
    pub kids: Vec<Shape>,
    pub rotate: T,
    pub absolute: T,
    pub attach: T,
    pub via_id: String,
    pub rules: Option<Rule>,
}

impl Default for Padstack {
    fn default() -> Padstack {
        Padstack {
            padstack_id: String::new(),
            unit: None,
            kids: Vec::new(),
            rotate: T::on,
            absolute: T::off,
            attach: T::off,
            via_id: String::new(),
            rules: None,
        }
    }
}

impl Padstack {
    pub fn format(&self, out: &mut Out, nest_level: usize) {
        out.print(nest_level, &format!("(padstack {}\n", out.quote(&self.padstack_id)));
        self.format_contents(out, nest_level + 1);
        out.print(nest_level, ")\n");
    }

    pub fn format_contents(&self, out: &mut Out, nest_level: usize) {
        if let Some(unit) = &self.unit {
            unit.format(out, nest_level);
        }

        for kid in &self.kids {
            kid.format(out, nest_level);
        }

        out.print(nest_level, "");

        if self.attach == T::off {
            out.print(0, "(attach off)");
        } else if self.attach == T::on {
            out.print(0, &format!("(attach on (use_via {}))", out.quote(&self.via_id)));
        }

        if self.rotate == T::off {
            out.print(0, &format!("(rotate {})", self.rotate.text()));
        }

        if self.absolute == T::on {
            out.print(0, &format!("(absolute {})", self.absolute.text()));
        }

        out.print(0, "\n");

        if let Some(rules) = &self.rules {
            rules.format(out, nest_level);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Library {
    pub kind: T,
    pub unit: Option<UnitRes>,
    pub images: Vec<Image>,
    pub padstacks: Vec<Padstack>,
    pub vias: Vec<Padstack>,
}

impl Library {
    pub fn new(kind: T) -> Library {
        Library { kind, unit: None, images: Vec::new(), padstacks: Vec::new(), vias: Vec::new() }
    }

    pub fn format(&self, out: &mut Out, nest_level: usize) {
        format_elem(out, nest_level, self.kind.text(), |out, nest| self.format_contents(out, nest));
    }

    pub fn format_contents(&self, out: &mut Out, nest_level: usize) {
        if let Some(unit) = &self.unit {
            unit.format(out, nest_level);
        }

        for image in &self.images {
            image.format(out, nest_level);
        }

        for padstack in &self.padstacks {
            padstack.format(out, nest_level);
        }

        for via in &self.vias {
            via.format(out, nest_level);
        }
    }

    pub fn find_padstack(&self, padstack_id: &str) -> Option<&Padstack> {
        self.padstacks.iter().find(|padstack| padstack.padstack_id == padstack_id)
    }

    pub fn append_image(&mut self, image: Image) {
        self.images.push(image);
    }

    pub fn append_via(&mut self, via: Padstack) {
        self.vias.push(via);
    }

    pub fn append_padstack(&mut self, padstack: Padstack) {
        self.padstacks.push(padstack);
    }

    pub fn find_image(&self, image: &mut Image) -> Option<usize> {
        let hash = image.hash();
        if let Some(index) = self.images.iter().position(|other| other.hash() == hash) {
            return Some(index);
        }

        let mut dups = 1;
        for other in &self.images {
            if other.image_id == image.image_id {
                image.duplicated = dups;
                dups += 1;
            }
        }
        None
    }

    pub fn lookup_image(&mut self, mut image: Image) -> usize {
        match self.find_image(&mut image) {
            Some(index) => index,
            None => {
                self.images.push(image);
                self.images.len() - 1
            }
        }
    }

    pub fn find_via(&self, via: &Padstack) -> Option<usize> {
        self.vias.iter().position(|other| Padstack::compare(via, other) == Ordering::Equal)
    }

    pub fn lookup_via(&mut self, via: Padstack) -> usize {
        match self.find_via(&via) {
            Some(index) => index,
            None => {
                self.vias.push(via);
                self.vias.len() - 1
            }
        }
    }
}

fn make_hash(write: impl FnOnce(&mut Out)) -> String {
    let mut out = Out::new('"');
    write(&mut out);
    out.finish().chars().filter(|c| !c.is_ascii_whitespace() && *c != '\x0b' && !matches!(c, '(' | ')' | '"')).collect()
}

impl Image {
    pub fn hash(&self) -> String {
        make_hash(|out| self.format_contents(out, 0))
    }

    pub fn compare(lhs: &Image, rhs: &Image) -> Ordering {
        lhs.hash().cmp(&rhs.hash())
    }
}

impl Padstack {
    pub fn hash(&self) -> String {
        make_hash(|out| self.format_contents(out, 0))
    }

    pub fn compare(lhs: &Padstack, rhs: &Padstack) -> Ordering {
        lhs.hash().cmp(&rhs.hash()).then_with(|| lhs.padstack_id.cmp(&rhs.padstack_id))
    }
}
