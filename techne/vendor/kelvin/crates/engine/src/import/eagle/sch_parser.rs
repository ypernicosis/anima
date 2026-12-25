// Port of KiCad 10.0.8 common/io/eagle/eagle_parser.cpp: the document tree that the schematic importer reads
// (EAGLE_DOC and its children). An attribute that no importer reads is still converted where KiCad converts it, so
// that a malformed value fails the load as it does in KiCad.

use std::collections::BTreeMap;

use super::parser::{
    opt_bool, opt_coord, opt_double, opt_int, opt_rot, opt_string, opt_urn, req_coord, req_double, req_int, req_string,
    Eattr, Ecircle, Ecoord, Edimension, Ehole, Elayer, Epad, Epolygon, Erect, Erot, Esmd, Etext, Eurn, Evertex, Ewire,
    Result,
};
use super::super::common::string_utils::replace_illegal_file_name_chars;
use super::xml::XmlNode;

fn children<'a>(node: &'a XmlNode, name: &'a str) -> impl Iterator<Item = &'a XmlNode> {
    node.children.iter().filter(move |c| c.name == name)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Edescription {
    pub text: String,
}

impl Edescription {
    pub fn parse(node: &XmlNode) -> Edescription {
        Edescription { text: node.node_content() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ejunction {
    pub x: Ecoord,
    pub y: Ecoord,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Elabel {
    pub x: Ecoord,
    pub y: Ecoord,
    pub size: Ecoord,
    pub rot: Option<Erot>,
}

impl Elabel {
    fn parse(node: &XmlNode) -> Result<Elabel> {
        let x = req_coord(node, "x")?;
        let y = req_coord(node, "y")?;
        let size = req_coord(node, "size")?;
        req_int(node, "layer")?;
        opt_int(node, "ratio")?;
        Ok(Elabel { x, y, size, rot: opt_rot(node, "rot") })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Epinref {
    pub part: String,
    pub pin: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Esegment {
    pub pin_refs: Vec<Epinref>,
    pub wires: Vec<Ewire>,
    pub junctions: Vec<Ejunction>,
    pub labels: Vec<Elabel>,
}

impl Esegment {
    fn parse(node: &XmlNode) -> Result<Esegment> {
        let mut segment = Esegment::default();
        for child in &node.children {
            match child.name.as_str() {
                "pinref" => {
                    let part = req_string(child, "part")?;
                    req_string(child, "gate")?;
                    segment.pin_refs.push(Epinref { part, pin: req_string(child, "pin")? });
                }
                "portref" => {
                    req_string(child, "moduleinst")?;
                    req_string(child, "port")?;
                }
                "wire" => segment.wires.push(Ewire::parse(child)?),
                "junction" => segment.junctions.push(Ejunction { x: req_coord(child, "x")?, y: req_coord(child, "y")? }),
                "label" => segment.labels.push(Elabel::parse(child)?),
                "probe" => {
                    req_coord(child, "x")?;
                    req_coord(child, "y")?;
                    req_double(child, "size")?;
                    req_int(child, "layer")?;
                    opt_int(child, "ratio")?;
                    opt_bool(child, "xref")?;
                }
                _ => {}
            }
        }
        Ok(segment)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ebus {
    pub name: String,
    pub segments: Vec<Esegment>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Enet {
    pub netname: String,
    pub netcode: i32,
    pub segments: Vec<Esegment>,
}

impl Enet {
    fn parse(node: &XmlNode) -> Result<Enet> {
        Ok(Enet {
            netname: req_string(node, "name")?,
            netcode: req_int(node, "class")?,
            segments: node.children.iter().map(Esegment::parse).collect::<Result<_>>()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Eframe {
    pub x1: Ecoord,
    pub y1: Ecoord,
    pub x2: Ecoord,
    pub y2: Ecoord,
    pub columns: i32,
    pub rows: i32,
    pub border_left: Option<bool>,
    pub border_top: Option<bool>,
    pub border_right: Option<bool>,
    pub border_bottom: Option<bool>,
}

impl Eframe {
    fn parse(node: &XmlNode) -> Result<Eframe> {
        let x1 = req_coord(node, "x1")?;
        let y1 = req_coord(node, "y1")?;
        let x2 = req_coord(node, "x2")?;
        let y2 = req_coord(node, "y2")?;
        let columns = req_int(node, "columns")?;
        let rows = req_int(node, "rows")?;
        req_int(node, "layer")?;
        Ok(Eframe {
            x1,
            y1,
            x2,
            y2,
            columns,
            rows,
            border_left: opt_bool(node, "border-left")?,
            border_top: opt_bool(node, "border-top")?,
            border_right: opt_bool(node, "border-right")?,
            border_bottom: opt_bool(node, "border-bottom")?,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Epin {
    pub name: String,
    pub x: Ecoord,
    pub y: Ecoord,
    pub visible: Option<String>,
    pub length: Option<String>,
    pub direction: Option<String>,
    pub function: Option<String>,
    pub rot: Option<Erot>,
}

impl Epin {
    fn parse(node: &XmlNode) -> Result<Epin> {
        let name = req_string(node, "name")?;
        let x = req_coord(node, "x")?;
        let y = req_coord(node, "y")?;
        let visible = opt_string(node, "visible");
        let length = opt_string(node, "length");
        let direction = opt_string(node, "direction");
        let function = opt_string(node, "function");
        opt_int(node, "swaplevel")?;
        Ok(Epin { name, x, y, visible, length, direction, function, rot: opt_rot(node, "rot") })
    }
}

fn parse_spline(node: &XmlNode) -> Result<()> {
    req_double(node, "width")?;
    for vertex in children(node, "vertex") {
        Evertex::parse(vertex)?;
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Eplain {
    pub polygons: Vec<Epolygon>,
    pub wires: Vec<Ewire>,
    pub texts: Vec<Etext>,
    pub circles: Vec<Ecircle>,
    pub rectangles: Vec<Erect>,
    pub frames: Vec<Eframe>,
}

impl Eplain {
    fn parse(node: &XmlNode) -> Result<Eplain> {
        let mut plain = Eplain::default();
        for child in &node.children {
            match child.name.as_str() {
                "polygon" => plain.polygons.push(Epolygon::parse(child)?),
                "wire" => plain.wires.push(Ewire::parse(child)?),
                "text" => plain.texts.push(Etext::parse(child)?),
                "dimension" => {
                    Edimension::parse(child)?;
                }
                "circle" => plain.circles.push(Ecircle::parse(child)?),
                "spline" => parse_spline(child)?,
                "rectangle" => plain.rectangles.push(Erect::parse(child)?),
                "frame" => plain.frames.push(Eframe::parse(child)?),
                "hole" => {
                    Ehole::parse(child)?;
                }
                _ => {}
            }
        }
        Ok(plain)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Evariant {
    pub populate: Option<bool>,
    pub value: Option<String>,
    pub technology: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Epart {
    pub attributes: BTreeMap<String, Eattr>,
    pub variants: BTreeMap<String, Evariant>,
    pub library: String,
    pub library_urn: Option<Eurn>,
    pub deviceset: String,
    pub device: String,
    pub technology: Option<String>,
    pub value: Option<String>,
}

impl Epart {
    fn parse(node: &XmlNode) -> Result<(String, Epart)> {
        let name = req_string(node, "name")?;
        let library = req_string(node, "library")?;
        let library_urn = opt_urn(node, "library_urn");
        let deviceset = req_string(node, "deviceset")?;
        let device = req_string(node, "device")?;
        opt_bool(node, "override_locally_modified")?;
        let technology = opt_string(node, "technology");
        let value = opt_string(node, "value");
        let mut attributes = BTreeMap::new();
        let mut variants = BTreeMap::new();
        for child in &node.children {
            match child.name.as_str() {
                "attribute" => {
                    let attr = Eattr::parse(child)?;
                    attributes.insert(attr.name.clone(), attr);
                }
                "variant" => {
                    let name = req_string(child, "name")?;
                    let populate = opt_bool(child, "populate")?;
                    let variant = Evariant { populate, value: opt_string(child, "value"), technology: opt_string(child, "technology") };
                    variants.insert(name, variant);
                }
                _ => {}
            }
        }
        Ok((name, Epart { attributes, variants, library, library_urn, deviceset, device, technology, value }))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Einstance {
    pub part: String,
    pub gate: String,
    pub x: Ecoord,
    pub y: Ecoord,
    pub smashed: Option<bool>,
    pub rot: Option<Erot>,
    pub attributes: BTreeMap<String, Eattr>,
}

impl Einstance {
    fn parse(node: &XmlNode) -> Result<Einstance> {
        let part = req_string(node, "part")?;
        let gate = req_string(node, "gate")?;
        let x = req_coord(node, "x")?;
        let y = req_coord(node, "y")?;
        let smashed = opt_bool(node, "smashed")?;
        let rot = opt_rot(node, "rot");
        let mut attributes = BTreeMap::new();
        for child in children(node, "attribute") {
            let attr = Eattr::parse(child)?;
            attributes.insert(attr.name.clone(), attr);
        }
        Ok(Einstance { part, gate, x, y, smashed, rot, attributes })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Egate {
    pub name: String,
    pub symbol: String,
}

impl Egate {
    fn parse(node: &XmlNode) -> Result<Egate> {
        let name = req_string(node, "name")?;
        let symbol = req_string(node, "symbol")?;
        req_coord(node, "x")?;
        req_coord(node, "y")?;
        opt_int(node, "swaplevel")?;
        Ok(Egate { name, symbol })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Econnect {
    pub gate: String,
    pub pin: String,
    pub pad: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Etechnology {
    pub name: String,
    pub attributes: Vec<Eattr>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Edevice {
    pub name: String,
    pub package: Option<String>,
    pub connects: Vec<Econnect>,
    pub technologies: BTreeMap<String, Etechnology>,
}

impl Edevice {
    fn parse(node: &XmlNode) -> Result<Edevice> {
        let name = req_string(node, "name")?;
        let package = opt_string(node, "package").map(|p| replace_illegal_file_name_chars(&p, '_'));
        let mut connects = Vec::new();
        let mut technologies = BTreeMap::new();
        for child in &node.children {
            match child.name.as_str() {
                "connects" => {
                    for connect in children(child, "connect") {
                        let gate = req_string(connect, "gate")?;
                        let pin = req_string(connect, "pin")?;
                        connects.push(Econnect { gate, pin, pad: req_string(connect, "pad")? });
                    }
                }
                "packages3dinstances" => {
                    for instance in children(child, "package3dinstance") {
                        req_string(instance, "package3d_urn")?;
                    }
                }
                "technologies" => {
                    for technology in children(child, "technology") {
                        let name = req_string(technology, "name")?;
                        let attributes = children(technology, "attribute").map(Eattr::parse).collect::<Result<_>>()?;
                        technologies.insert(name.clone(), Etechnology { name, attributes });
                    }
                }
                _ => {}
            }
        }
        Ok(Edevice { name, package, connects, technologies })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EdeviceSet {
    pub name: String,
    pub prefix: Option<String>,
    pub uservalue: Option<bool>,
    pub description: Option<Edescription>,
    pub gates: BTreeMap<String, Egate>,
    pub devices: BTreeMap<String, Edevice>,
}

impl EdeviceSet {
    fn parse(node: &XmlNode) -> Result<EdeviceSet> {
        let name = req_string(node, "name")?;
        opt_bool(node, "locally_modified")?;
        let prefix = opt_string(node, "prefix");
        let uservalue = opt_bool(node, "uservalue")?;
        opt_int(node, "library_version")?;
        opt_bool(node, "library_locally_modified")?;
        let mut set = EdeviceSet { name, prefix, uservalue, description: None, gates: BTreeMap::new(), devices: BTreeMap::new() };
        for child in &node.children {
            match child.name.as_str() {
                "description" => set.description = Some(Edescription::parse(child)),
                "gates" => {
                    for gate in &child.children {
                        let gate = Egate::parse(gate)?;
                        set.gates.insert(gate.name.clone(), gate);
                    }
                }
                "devices" => {
                    for device in &child.children {
                        let device = Edevice::parse(device)?;
                        set.devices.insert(device.name.clone(), device);
                    }
                }
                _ => {}
            }
        }
        Ok(set)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Eport {
    pub side: String,
    pub coord: Ecoord,
    pub direction: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EvariantDef {
    pub current: Option<bool>,
}

fn parse_variant_defs(node: &XmlNode, into: &mut BTreeMap<String, EvariantDef>) -> Result<()> {
    for def in children(node, "variantdef") {
        let name = req_string(def, "name")?;
        into.insert(name, EvariantDef { current: opt_bool(def, "current")? });
    }
    Ok(())
}

fn parse_groups(node: &XmlNode) -> Result<()> {
    for group in children(node, "schematic_group") {
        req_string(group, "name")?;
        opt_bool(group, "selectable")?;
        opt_coord(group, "width")?;
        opt_coord(group, "titleSize")?;
        opt_bool(group, "showAnnotations")?;
        opt_int(group, "layer")?;
        for attribute in children(group, "attribute") {
            Eattr::parse(attribute)?;
        }
    }
    Ok(())
}

fn parse_parts(node: &XmlNode, into: &mut BTreeMap<String, Epart>) -> Result<()> {
    for part in children(node, "part") {
        let (name, part) = Epart::parse(part)?;
        into.insert(name, part);
    }
    Ok(())
}

fn parse_sheets(node: &XmlNode, into: &mut Vec<Esheet>) -> Result<()> {
    for sheet in children(node, "sheet") {
        into.push(Esheet::parse(sheet)?);
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct EmoduleInst {
    pub name: String,
    pub moduleinst: String,
    pub x: Ecoord,
    pub y: Ecoord,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Esheet {
    pub description: Option<Edescription>,
    pub plain: Option<Eplain>,
    pub moduleinsts: BTreeMap<String, EmoduleInst>,
    pub instances: Vec<Einstance>,
    pub busses: Vec<Ebus>,
    pub nets: Vec<Enet>,
}

impl Esheet {
    fn parse(node: &XmlNode) -> Result<Esheet> {
        let mut sheet = Esheet::default();
        for child in &node.children {
            match child.name.as_str() {
                "description" => sheet.description = Some(Edescription::parse(child)),
                "plain" => sheet.plain = Some(Eplain::parse(child)?),
                "moduleinsts" => {
                    for inst in children(child, "moduleinst") {
                        let name = req_string(inst, "name")?;
                        let moduleinst = req_string(inst, "module")?;
                        let x = req_coord(inst, "x")?;
                        let y = req_coord(inst, "y")?;
                        opt_int(inst, "offset")?;
                        opt_bool(inst, "smashed")?;
                        sheet.moduleinsts.insert(name.clone(), EmoduleInst { name, moduleinst, x, y });
                    }
                }
                "instances" => {
                    for instance in children(child, "instance") {
                        sheet.instances.push(Einstance::parse(instance)?);
                    }
                }
                "busses" => {
                    for bus in children(child, "bus") {
                        let name = req_string(bus, "name")?;
                        let segments = children(bus, "segment").map(Esegment::parse).collect::<Result<_>>()?;
                        sheet.busses.push(Ebus { name, segments });
                    }
                }
                "nets" => {
                    for net in children(child, "net") {
                        sheet.nets.push(Enet::parse(net)?);
                    }
                }
                _ => {}
            }
        }
        Ok(sheet)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Emodule {
    pub dx: Ecoord,
    pub dy: Ecoord,
    pub ports: BTreeMap<String, Eport>,
    pub parts: BTreeMap<String, Epart>,
    pub sheets: Vec<Esheet>,
}

impl Emodule {
    fn parse(node: &XmlNode) -> Result<(String, Emodule)> {
        let name = req_string(node, "name")?;
        let dx = req_coord(node, "dx")?;
        let dy = req_coord(node, "dy")?;
        let mut module = Emodule { dx, dy, ports: BTreeMap::new(), parts: BTreeMap::new(), sheets: Vec::new() };
        let mut variant_defs = BTreeMap::new();
        for child in &node.children {
            match child.name.as_str() {
                "ports" => {
                    for port in children(child, "port") {
                        let name = req_string(port, "name")?;
                        let side = req_string(port, "side")?;
                        let coord = req_coord(port, "coord")?;
                        module.ports.insert(name, Eport { side, coord, direction: opt_string(port, "direction") });
                    }
                }
                "variantdefs" => parse_variant_defs(child, &mut variant_defs)?,
                "groups" => parse_groups(child)?,
                "parts" => parse_parts(child, &mut module.parts)?,
                "sheets" => parse_sheets(child, &mut module.sheets)?,
                _ => {}
            }
        }
        Ok((name, module))
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Esymbol {
    pub polygons: Vec<Epolygon>,
    pub wires: Vec<Ewire>,
    pub texts: Vec<Etext>,
    pub pins: Vec<Epin>,
    pub circles: Vec<Ecircle>,
    pub rectangles: Vec<Erect>,
    pub frames: Vec<Eframe>,
}

impl Esymbol {
    fn parse(node: &XmlNode) -> Result<(String, Esymbol)> {
        let name = req_string(node, "name")?;
        opt_bool(node, "locally_modified")?;
        opt_int(node, "library_version")?;
        opt_bool(node, "library_locally_modified")?;
        let mut symbol = Esymbol::default();
        for child in &node.children {
            match child.name.as_str() {
                "polygon" => symbol.polygons.push(Epolygon::parse(child)?),
                "wire" => symbol.wires.push(Ewire::parse(child)?),
                "text" => symbol.texts.push(Etext::parse(child)?),
                "dimension" => {
                    Edimension::parse(child)?;
                }
                "pin" => symbol.pins.push(Epin::parse(child)?),
                "circle" => symbol.circles.push(Ecircle::parse(child)?),
                "rectangle" => symbol.rectangles.push(Erect::parse(child)?),
                "frame" => symbol.frames.push(Eframe::parse(child)?),
                _ => {}
            }
        }
        Ok((name, symbol))
    }
}

fn parse_package(node: &XmlNode) -> Result<()> {
    req_string(node, "name")?;
    opt_bool(node, "locally_modified")?;
    opt_int(node, "library_version")?;
    opt_bool(node, "library_locally_modified")?;
    for child in &node.children {
        match child.name.as_str() {
            "polygon" => {
                Epolygon::parse(child)?;
            }
            "wire" => {
                Ewire::parse(child)?;
            }
            "text" => {
                Etext::parse(child)?;
            }
            "dimension" => {
                Edimension::parse(child)?;
            }
            "circle" => {
                Ecircle::parse(child)?;
            }
            "rectangle" => {
                Erect::parse(child)?;
            }
            "frame" => {
                Eframe::parse(child)?;
            }
            "hole" => {
                Ehole::parse(child)?;
            }
            "pad" => {
                Epad::parse(child)?;
            }
            "smd" => {
                Esmd::parse(child)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn parse_package3d(node: &XmlNode) -> Result<()> {
    req_string(node, "name")?;
    req_string(node, "urn")?;
    req_string(node, "type")?;
    opt_int(node, "library_version")?;
    opt_bool(node, "library_locally_modified")?;
    for instances in children(node, "packageinstances") {
        for instance in &instances.children {
            req_string(instance, "name")?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Elibrary {
    pub name: String,
    pub urn: Option<Eurn>,
    pub symbols: BTreeMap<String, Esymbol>,
    pub devicesets: BTreeMap<String, EdeviceSet>,
}

impl Elibrary {
    fn parse(node: &XmlNode, in_libraries: bool) -> Result<Elibrary> {
        let mut library = Elibrary::default();
        if in_libraries {
            library.name = req_string(node, "name")?;
            library.urn = opt_urn(node, "urn");
        }
        for child in &node.children {
            match child.name.as_str() {
                "packages" => {
                    for package in children(child, "package") {
                        parse_package(package)?;
                    }
                }
                "packages3d" => {
                    for package in children(child, "package3d") {
                        parse_package3d(package)?;
                    }
                }
                "symbols" => {
                    for symbol in children(child, "symbol") {
                        let (name, symbol) = Esymbol::parse(symbol)?;
                        library.symbols.insert(name, symbol);
                    }
                }
                "devicesets" => {
                    for set in children(child, "deviceset") {
                        let set = EdeviceSet::parse(set)?;
                        library.devicesets.insert(set.name.clone(), set);
                    }
                }
                _ => {}
            }
        }
        Ok(library)
    }

    pub fn get_name(&self) -> String {
        match &self.urn {
            Some(urn) if urn.is_valid() => format!("{}_{}", self.name, urn.asset_id),
            _ => self.name.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Eschematic {
    pub libraries: BTreeMap<String, Elibrary>,
    pub variantdefs: BTreeMap<String, EvariantDef>,
    pub modules: BTreeMap<String, Emodule>,
    pub parts: BTreeMap<String, Epart>,
    pub sheets: Vec<Esheet>,
}

impl Eschematic {
    fn parse(node: &XmlNode) -> Result<Eschematic> {
        let mut schematic = Eschematic::default();
        for child in &node.children {
            match child.name.as_str() {
                "libraries" => {
                    for library in children(child, "library") {
                        let library = Elibrary::parse(library, true)?;
                        let mut name = library.get_name();
                        // Forced by KiCad 10.0.8: it calls the static wxString::Format on an instance, so the unique name it builds
                        // for a duplicate stays empty. A third duplicate makes KiCad loop forever; it replaces here.
                        if schematic.libraries.contains_key(&name) {
                            name = String::new();
                        }
                        schematic.libraries.insert(name, library);
                    }
                }
                "attributes" => {
                    for attribute in children(child, "attribute") {
                        Eattr::parse(attribute)?;
                    }
                }
                "variantdefs" => parse_variant_defs(child, &mut schematic.variantdefs)?,
                "classes" => {
                    for class in children(child, "class") {
                        req_string(class, "number")?;
                        req_string(class, "name")?;
                        opt_coord(class, "width")?;
                        opt_coord(class, "drill")?;
                        for clearance in children(class, "clearance") {
                            req_string(clearance, "class")?;
                            req_coord(clearance, "value")?;
                        }
                    }
                }
                "modules" => {
                    for module in children(child, "module") {
                        let (name, module) = Emodule::parse(module)?;
                        schematic.modules.insert(name, module);
                    }
                }
                "groups" => parse_groups(child)?,
                "parts" => parse_parts(child, &mut schematic.parts)?,
                "sheets" => parse_sheets(child, &mut schematic.sheets)?,
                "errors" => {
                    for approved in children(child, "approved") {
                        req_string(approved, "hash")?;
                    }
                }
                _ => {}
            }
        }
        Ok(schematic)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Edrawing {
    pub layers: Vec<Elayer>,
    pub schematic: Option<Eschematic>,
    pub library: Option<Elibrary>,
}

impl Edrawing {
    fn parse(node: &XmlNode) -> Result<Edrawing> {
        let mut drawing = Edrawing::default();
        for child in &node.children {
            match child.name.as_str() {
                "settings" => {
                    for setting in &child.children {
                        opt_bool(setting, "alwaysvectorfont")?;
                        opt_bool(setting, "keepoldvectorfont")?;
                    }
                }
                "grid" => {
                    opt_double(child, "distance")?;
                    opt_int(child, "multiple")?;
                    opt_bool(child, "display")?;
                    opt_double(child, "altdistance")?;
                }
                "filters" => {
                    for filter in children(child, "filter") {
                        req_string(filter, "name")?;
                        req_string(filter, "expression")?;
                    }
                }
                "layers" => {
                    for layer in children(child, "layer") {
                        drawing.layers.push(Elayer::parse(layer)?);
                    }
                }
                "schematic" => drawing.schematic = Some(Eschematic::parse(child)?),
                "library" => drawing.library = Some(Elibrary::parse(child, false)?),
                _ => {}
            }
        }
        Ok(drawing)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EagleDoc {
    pub version: String,
    pub drawing: Option<Edrawing>,
}

impl EagleDoc {
    pub fn parse(node: &XmlNode) -> Result<EagleDoc> {
        let version = req_string(node, "version")?;
        let mut drawing = None;
        for child in children(node, "drawing") {
            drawing = Some(Edrawing::parse(child)?);
        }
        Ok(EagleDoc { version, drawing })
    }
}
