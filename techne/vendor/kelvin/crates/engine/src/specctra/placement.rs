// Port of KiCad 10.0.8 pcbnew/specctra_import_export/specctra.h and specctra.cpp: PLACE, COMPONENT, PLACEMENT.

use super::model::{format_elem, format_properties, Point, Property, Region, Rule, UnitRes};
use super::out::{format_double_2_str, Out};
use super::tokens::T;

#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub component_id: String,
    pub side: T,
    pub rotation: f64,
    pub has_vertex: bool,
    pub vertex: Point,
    pub mirror: T,
    pub status: T,
    pub logical_part: String,
    pub place_rules: Option<Rule>,
    pub properties: Vec<Property>,
    pub lock_type: T,
    pub rules: Option<Rule>,
    pub region: Option<Region>,
    pub part_number: String,
}

impl Default for Place {
    fn default() -> Place {
        Place {
            component_id: String::new(),
            side: T::front,
            rotation: 0.0,
            has_vertex: false,
            vertex: Point::default(),
            mirror: T::NONE,
            status: T::NONE,
            logical_part: String::new(),
            place_rules: None,
            properties: Vec::new(),
            lock_type: T::NONE,
            rules: None,
            region: None,
            part_number: String::new(),
        }
    }
}

impl Place {
    pub fn set_vertex(&mut self, vertex: Point) {
        self.vertex = vertex;
        self.vertex.fix_negative_zero();
        self.has_vertex = true;
    }

    pub fn set_rotation(&mut self, rotation: f64) {
        self.rotation = rotation;
    }

    pub fn format(&self, out: &mut Out, nest_level: usize) {
        let use_multi_line = self.place_rules.is_some() || !self.properties.is_empty() || self.rules.is_some() || self.region.is_some();
        let component = out.quote(&self.component_id);

        if use_multi_line {
            out.print(nest_level, &format!("(place {component}\n"));
            out.print(nest_level + 1, "");
        } else {
            out.print(nest_level, &format!("(place {component}"));
        }

        if self.has_vertex {
            out.print(0, &format!(" {} {}", format_double_2_str(self.vertex.x), format_double_2_str(self.vertex.y)));
            out.print(0, &format!(" {}", self.side.text()));
            out.print(0, &format!(" {}", format_double_2_str(self.rotation)));
        }

        let mut space = " ";

        if self.mirror != T::NONE {
            out.print(0, &format!("{space}(mirror {})", self.mirror.text()));
            space = "";
        }

        if self.status != T::NONE {
            out.print(0, &format!("{space}(status {})", self.status.text()));
            space = "";
        }

        if !self.logical_part.is_empty() {
            out.print(0, &format!("{space}(logical_part {})", out.quote(&self.logical_part)));
            space = "";
        }

        if use_multi_line {
            out.print(0, "\n");

            if let Some(place_rules) = &self.place_rules {
                place_rules.format(out, nest_level + 1);
            }

            if !self.properties.is_empty() {
                out.print(nest_level + 1, "(property \n");
                format_properties(&self.properties, out, nest_level + 2);
                out.print(nest_level + 1, ")\n");
            }

            if self.lock_type != T::NONE {
                out.print(nest_level + 1, &format!("(lock_type {})\n", self.lock_type.text()));
            }

            if let Some(rules) = &self.rules {
                rules.format(out, nest_level + 1);
            }

            if let Some(region) = &self.region {
                region.format(out, nest_level + 1);
            }

            if !self.part_number.is_empty() {
                out.print(nest_level + 1, &format!("(PN {})\n", out.quote(&self.part_number)));
            }
        } else {
            if self.lock_type != T::NONE {
                out.print(0, &format!("{space}(lock_type {})", self.lock_type.text()));
                space = "";
            }

            if !self.part_number.is_empty() {
                out.print(0, &format!("{space}(PN {})", out.quote(&self.part_number)));
            }
        }

        out.print(0, ")\n");
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Component {
    pub image_id: String,
    pub places: Vec<Place>,
}

impl Component {
    pub fn format(&self, out: &mut Out, nest_level: usize) {
        out.print(nest_level, &format!("(component {}\n", out.quote(&self.image_id)));
        self.format_contents(out, nest_level + 1);
        out.print(nest_level, ")\n");
    }

    pub fn format_contents(&self, out: &mut Out, nest_level: usize) {
        for place in &self.places {
            place.format(out, nest_level);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub unit: Option<UnitRes>,
    pub flip_style: T,
    pub components: Vec<Component>,
}

impl Default for Placement {
    fn default() -> Placement {
        Placement { unit: None, flip_style: T::NONE, components: Vec::new() }
    }
}

impl Placement {
    pub fn lookup_component(&mut self, image_name: &str) -> &mut Component {
        let index = match self.components.iter().position(|component| component.image_id == image_name) {
            Some(index) => index,
            None => {
                self.components.push(Component { image_id: image_name.to_string(), places: Vec::new() });
                self.components.len() - 1
            }
        };
        &mut self.components[index]
    }

    pub fn format(&self, out: &mut Out, nest_level: usize) {
        format_elem(out, nest_level, "placement", |out, nest| self.format_contents(out, nest));
    }

    pub fn format_contents(&self, out: &mut Out, nest_level: usize) {
        if let Some(unit) = &self.unit {
            unit.format(out, nest_level);
        }

        if self.flip_style != T::NONE {
            out.print(nest_level, &format!("(place_control (flip_style {}))\n", self.flip_style.text()));
        }

        for component in &self.components {
            component.format(out, nest_level);
        }
    }
}
