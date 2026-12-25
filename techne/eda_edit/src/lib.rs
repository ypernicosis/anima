//! Operações de edição tipadas e transacionais sobre placas do engine Kelvin.
//!
//! O contrato é simples: o board é carregado pelo parser do engine, as
//! operações mutam a estrutura `Board` em memória e a escrita devolve o texto
//! `.kicad_pcb` canônico gerado pelo próprio engine (`write_board`). Se
//! qualquer operação da lista falhar, o board original fica intacto.

use std::path::Path;

use kelvin_engine::core::pcb_item::{move_item, BoardItem};
use kelvin_engine::geom::V2;
use kelvin_engine::kiid::Kiid;
use kelvin_engine::pcb::board::Board;
use kelvin_engine::pcb::export::Reporter;
use kelvin_engine::pcb::footprint::Footprint;
use kelvin_engine::pcb::footprint_flip::flip_footprint;
use kelvin_engine::pcb::footprint_rotate::set_footprint_orientation;
use kelvin_engine::pcb::item::Drawing;
use kelvin_engine::pcb::layer::{PcbLayerId, B_CU, F_CU};
use kelvin_engine::pcb::plot::jobs::get_board;
use kelvin_engine::pcb::text::FieldId;
use kelvin_engine::pcb::track::{BoardTrack, Track, Via, ViaType};
use kelvin_engine::pcb::trigo::EdaAngle;
use kelvin_engine::pcb::{parse_board, write_board};
use serde::{Deserialize, Serialize};

pub mod teda;

/// Schema do relatório devolvido por `apply_board_edits`.
pub const EDIT_REPORT_SCHEMA: &str = "techne.eda.edit/1";

/// Operações de edição tipadas sobre um `Board` (coordenadas em nanômetros).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum BoardEdit {
    /// Posiciona a pegada (coordenadas absolutas em nm) e, se presente,
    /// define a orientação em graus preservando a geometria dos pads.
    MoveFootprint {
        reference: String,
        x_nm: i32,
        y_nm: i32,
        rotation_deg: Option<f64>,
    },
    /// Altera o campo `Value` da pegada.
    SetFootprintValue { reference: String, value: String },
    /// Adiciona uma rede nomeada (código novo no vetor `Board::nets`).
    AddNet { name: String },
    /// Adiciona uma trilha reta (`BoardTrack::Track` com `mid = None`).
    AddTrack {
        layer: String,
        start_nm: [i32; 2],
        end_nm: [i32; 2],
        width_nm: i32,
        net: Option<String>,
    },
    /// Adiciona uma via passante F.Cu–B.Cu (`BoardTrack::Via`).
    AddVia {
        at_nm: [i32; 2],
        diameter_nm: i32,
        drill_nm: i32,
        net: Option<String>,
    },
    /// Remove um item da placa pelo UUID KiCad (aceita com ou sem hífens):
    /// trilha/via, desenho da placa, zona, ponto ou pegada inteira (comparando
    /// `footprint.uuid`; itens internos da pegada não são removidos sozinhos).
    RemoveItem { uuid: String },
    /// Remove uma pegada pela referência exata; se houver referências
    /// duplicadas, remove a primeira (mesma regra de `footprint_index`).
    RemoveFootprint { reference: String },
    /// Altera o campo `Reference` da pegada. A nova referência não pode ser
    /// vazia e deve ser única ignorando maiúsculas/minúsculas (como o KiCad
    /// trata referências na prática).
    SetFootprintReference {
        reference: String,
        new_reference: String,
    },
    /// Vira a pegada entre F.Cu e B.Cu usando o flip nativo do engine
    /// (espelha pads, campos, desenhos, zonas e pontos). Se a pegada já
    /// estiver na camada pedida, a operação é um no-op bem-sucedido.
    SetFootprintLayer { reference: String, layer: String },
    /// Altera a largura de uma trilha (`BoardTrack::Track`) pelo UUID.
    SetTrackWidth { uuid: String, width_nm: i32 },
    /// Define a rede de uma trilha ou via pelo UUID (`None` limpa para a
    /// rede 0, sem rede).
    SetTrackNet { uuid: String, net: Option<String> },
    /// Altera diâmetro e drill de uma via existente pelo UUID, mantendo a
    /// mesma convenção de `AddVia` (padstack normal do engine em F.Cu).
    SetViaSize {
        uuid: String,
        diameter_nm: i32,
        drill_nm: i32,
    },
    /// Remove uma rede nomeada apenas se nenhum pad/trilha/via/zona/desenho
    /// de cobre a estiver usando; os códigos das redes seguintes são
    /// remapeados para manter os índices contíguos.
    RemoveNet { name: String },
}

impl BoardEdit {
    /// Nome canônico da operação (o mesmo usado no campo `op` do relatório).
    pub fn op_name(&self) -> &'static str {
        match self {
            BoardEdit::MoveFootprint { .. } => "move_footprint",
            BoardEdit::SetFootprintValue { .. } => "set_footprint_value",
            BoardEdit::AddNet { .. } => "add_net",
            BoardEdit::AddTrack { .. } => "add_track",
            BoardEdit::AddVia { .. } => "add_via",
            BoardEdit::RemoveItem { .. } => "remove_item",
            BoardEdit::RemoveFootprint { .. } => "remove_footprint",
            BoardEdit::SetFootprintReference { .. } => "set_footprint_reference",
            BoardEdit::SetFootprintLayer { .. } => "set_footprint_layer",
            BoardEdit::SetTrackWidth { .. } => "set_track_width",
            BoardEdit::SetTrackNet { .. } => "set_track_net",
            BoardEdit::SetViaSize { .. } => "set_via_size",
            BoardEdit::RemoveNet { .. } => "remove_net",
        }
    }
}

/// Registro de uma edição efetivamente aplicada.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppliedEdit {
    pub index: usize,
    pub op: String,
    pub detail: String,
}

/// Relatório com as edições aplicadas e as contagens atuais do board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EditReport {
    pub schema: String,
    pub applied: Vec<AppliedEdit>,
    pub footprints: usize,
    pub tracks: usize,
    pub vias: usize,
    pub nets: usize,
}

/// Falhas de leitura, validação, aplicação ou escrita do board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    Io(String),
    Parse(String),
    UnknownReference(String),
    UnknownLayer(String),
    UnknownNet(String),
    UnknownItem(String),
    InvalidArgument(String),
    Write(String),
}

impl std::fmt::Display for EditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EditError::Io(message) => write!(f, "erro de I/O: {message}"),
            EditError::Parse(message) => write!(f, "erro de parse do board: {message}"),
            EditError::UnknownReference(reference) => {
                write!(f, "referência de footprint desconhecida: {reference}")
            }
            EditError::UnknownLayer(layer) => {
                write!(f, "camada de cobre desconhecida ou indisponível: {layer}")
            }
            EditError::UnknownNet(net) => write!(f, "rede desconhecida: {net}"),
            EditError::UnknownItem(item) => {
                write!(f, "item desconhecido ou de tipo não suportado: {item}")
            }
            EditError::InvalidArgument(message) => write!(f, "argumento inválido: {message}"),
            EditError::Write(message) => write!(f, "erro de escrita: {message}"),
        }
    }
}

impl std::error::Error for EditError {}

/// Aplica edições de forma transacional: recebe o board, clona antes, e se
/// qualquer edição falhar o board original permanece intacto.
pub fn apply_board_edits(board: &mut Board, edits: &[BoardEdit]) -> Result<EditReport, EditError> {
    let mut working = board.clone();
    let mut applied = Vec::with_capacity(edits.len());
    for (index, edit) in edits.iter().enumerate() {
        let detail = apply_edit(&mut working, edit)?;
        applied.push(AppliedEdit {
            index,
            op: edit.op_name().to_string(),
            detail,
        });
    }
    let report = build_report(&working, applied);
    *board = working;
    Ok(report)
}

/// Lê o arquivo, aplica edições e devolve o texto `.kicad_pcb` reescrito pelo
/// engine (validado com um novo parse antes de retornar).
pub fn apply_edits_to_pcb(
    path: &Path,
    edits: &[BoardEdit],
) -> Result<(String, EditReport), EditError> {
    let mut board = load_board_file(path)?;
    let report = apply_board_edits(&mut board, edits)?;
    let text = render_board(&board)?;
    Ok((text, report))
}

/// Lê, aplica e grava atomicamente (arquivo temporário no mesmo diretório +
/// rename) em `output`; o arquivo de entrada não é modificado.
pub fn edit_pcb_file(
    input: &Path,
    output: &Path,
    edits: &[BoardEdit],
) -> Result<EditReport, EditError> {
    let (text, report) = apply_edits_to_pcb(input, edits)?;
    write_atomic(output, text.as_bytes())?;
    Ok(report)
}

fn apply_edit(board: &mut Board, edit: &BoardEdit) -> Result<String, EditError> {
    match edit {
        BoardEdit::MoveFootprint {
            reference,
            x_nm,
            y_nm,
            rotation_deg,
        } => {
            if let Some(angle) = rotation_deg {
                if !angle.is_finite() {
                    return Err(EditError::InvalidArgument(format!(
                        "rotação inválida para '{reference}': {angle}"
                    )));
                }
            }
            let index = footprint_index(board, reference)?;
            let max_error = board.design.max_error;
            let fp: &mut Footprint = &mut board.footprints[index];
            let delta = V2 {
                x: *x_nm - fp.pos.x,
                y: *y_nm - fp.pos.y,
            };
            let mut item = BoardItem::Footprint(fp.clone());
            move_item(&mut item, delta);
            if let BoardItem::Footprint(moved) = item {
                *fp = moved;
            }
            if let Some(angle) = rotation_deg {
                if !set_footprint_orientation(fp, EdaAngle(*angle), max_error) {
                    return Err(EditError::InvalidArgument(format!(
                        "a pegada '{reference}' contém desenhos que o engine não sabe rotacionar sem perder dados"
                    )));
                }
            }
            Ok(format!(
                "{reference} em ({}, {}) nm, rotação {:.3}°",
                fp.pos.x,
                fp.pos.y,
                fp.orient.degrees()
            ))
        }
        BoardEdit::SetFootprintValue { reference, value } => {
            let index = footprint_index(board, reference)?;
            let fp: &mut Footprint = &mut board.footprints[index];
            let field = fp
                .fields
                .iter_mut()
                .find(|field| field.id == FieldId::Value)
                .ok_or_else(|| {
                    EditError::InvalidArgument(format!(
                        "a pegada '{reference}' não tem campo Value"
                    ))
                })?;
            field.text.base.text = value.clone();
            field.text.base.render_cache = None;
            Ok(format!("{reference}: Value = {value:?}"))
        }
        BoardEdit::AddNet { name } => {
            if name.trim().is_empty() {
                return Err(EditError::InvalidArgument(
                    "o nome da rede não pode ser vazio".to_string(),
                ));
            }
            if board.nets.iter().any(|existing| existing == name) {
                return Err(EditError::InvalidArgument(format!(
                    "a rede '{name}' já existe"
                )));
            }
            let code = board.nets.len() as i32;
            board.nets.push(name.clone());
            Ok(format!("rede {name:?} adicionada com código {code}"))
        }
        BoardEdit::AddTrack {
            layer,
            start_nm,
            end_nm,
            width_nm,
            net,
        } => {
            let layer_id = resolve_copper_layer(board, layer)?;
            if *width_nm <= 0 {
                return Err(EditError::InvalidArgument(format!(
                    "a largura da trilha deve ser > 0 nm (recebido {width_nm})"
                )));
            }
            if start_nm == end_nm {
                return Err(EditError::InvalidArgument(
                    "a trilha tem início igual ao fim".to_string(),
                ));
            }
            let net_code = resolve_net(board, net.as_deref())?;
            let key = format!(
                "add_track|{layer}|{}|{}|{}|{}|{width_nm}|{net_code}",
                start_nm[0], start_nm[1], end_nm[0], end_nm[1]
            );
            let uuid = deterministic_uuid(board, &key);
            let track = Track {
                start: V2 {
                    x: start_nm[0],
                    y: start_nm[1],
                },
                mid: None,
                end: V2 {
                    x: end_nm[0],
                    y: end_nm[1],
                },
                width: *width_nm,
                layer: layer_id,
                has_solder_mask: false,
                local_solder_mask_margin: None,
                net: net_code,
                locked: false,
                uuid,
            };
            board.tracks.push(BoardTrack::Track(track));
            let net_detail = if net_code == 0 {
                "sem rede".to_string()
            } else {
                format!("rede {:?}", board.net_name(net_code))
            };
            Ok(format!(
                "trilha em {layer} de ({}, {}) a ({}, {}) nm, largura {width_nm} nm, {net_detail}, uuid {uuid}",
                start_nm[0], start_nm[1], end_nm[0], end_nm[1]
            ))
        }
        BoardEdit::AddVia {
            at_nm,
            diameter_nm,
            drill_nm,
            net,
        } => {
            if *drill_nm <= 0 || *diameter_nm <= *drill_nm {
                return Err(EditError::InvalidArgument(format!(
                    "via inválida: diâmetro {diameter_nm} nm deve ser > drill {drill_nm} nm > 0"
                )));
            }
            let net_code = resolve_net(board, net.as_deref())?;
            let key = format!(
                "add_via|{}|{}|{diameter_nm}|{drill_nm}|{net_code}",
                at_nm[0], at_nm[1]
            );
            let uuid = deterministic_uuid(board, &key);
            let mut via = Via::new();
            via.pos = V2 {
                x: at_nm[0],
                y: at_nm[1],
            };
            via.via_type = ViaType::Through;
            via.net = net_code;
            via.uuid = uuid;
            via.padstack.drill.size = V2 {
                x: *drill_nm,
                y: *drill_nm,
            };
            via.padstack.drill.start = F_CU;
            via.padstack.drill.end = B_CU;
            via.padstack.copper_layer_mut(F_CU).shape.size = V2 {
                x: *diameter_nm,
                y: *diameter_nm,
            };
            via.sanitize_layers(board.copper_layer_count);
            board.tracks.push(BoardTrack::Via(via));
            let net_detail = if net_code == 0 {
                "sem rede".to_string()
            } else {
                format!("rede {:?}", board.net_name(net_code))
            };
            Ok(format!(
                "via em ({}, {}) nm, diâmetro {diameter_nm} nm, drill {drill_nm} nm, F.Cu–B.Cu, {net_detail}, uuid {uuid}",
                at_nm[0], at_nm[1]
            ))
        }
        BoardEdit::RemoveItem { uuid } => {
            let kiid = parse_item_uuid(uuid, "remove_item")?;
            let detail = if let Some(index) = board.tracks.iter().position(|t| t.uuid() == kiid) {
                let kind = match &board.tracks[index] {
                    BoardTrack::Track(_) => "trilha",
                    BoardTrack::Via(_) => "via",
                };
                board.tracks.remove(index);
                format!("{kind} {kiid} removida")
            } else if let Some(index) = board.drawings.iter().position(|d| d.uuid() == kiid) {
                board.drawings.remove(index);
                format!("desenho {kiid} removido")
            } else if let Some(index) = board.zones.iter().position(|zone| zone.uuid == kiid) {
                board.zones.remove(index);
                format!("zona {kiid} removida")
            } else if let Some(index) = board.footprints.iter().position(|fp| fp.uuid == kiid) {
                let reference = board.footprints[index].reference().to_string();
                board.footprints.remove(index);
                format!("pegada '{reference}' ({kiid}) removida")
            } else if let Some(index) = board.points.iter().position(|point| point.uuid == kiid) {
                board.points.remove(index);
                format!("ponto {kiid} removido")
            } else {
                return Err(EditError::UnknownItem(uuid.clone()));
            };
            render_board(board)?;
            Ok(detail)
        }
        BoardEdit::RemoveFootprint { reference } => {
            let index = footprint_index(board, reference)?;
            let removed = board.footprints.remove(index);
            render_board(board)?;
            Ok(format!(
                "pegada '{reference}' removida (uuid {})",
                removed.uuid
            ))
        }
        BoardEdit::SetFootprintReference {
            reference,
            new_reference,
        } => {
            if new_reference.trim().is_empty() {
                return Err(EditError::InvalidArgument(
                    "a nova referência da pegada não pode ser vazia".to_string(),
                ));
            }
            let index = footprint_index(board, reference)?;
            let wanted = new_reference.to_lowercase();
            if board
                .footprints
                .iter()
                .enumerate()
                .any(|(other, fp)| other != index && fp.reference().to_lowercase() == wanted)
            {
                return Err(EditError::InvalidArgument(format!(
                    "a referência '{new_reference}' já está em uso por outra pegada"
                )));
            }
            let fp = &mut board.footprints[index];
            let field = fp
                .fields
                .iter_mut()
                .find(|field| field.id == FieldId::Reference)
                .ok_or_else(|| {
                    EditError::InvalidArgument(format!(
                        "a pegada '{reference}' não tem campo Reference"
                    ))
                })?;
            field.text.base.text = new_reference.clone();
            field.text.base.render_cache = None;
            Ok(format!("{reference}: Reference = {new_reference:?}"))
        }
        BoardEdit::SetFootprintLayer { reference, layer } => {
            let target = PcbLayerId::name_to_layer(layer)
                .filter(|id| *id == F_CU || *id == B_CU)
                .ok_or_else(|| EditError::UnknownLayer(layer.clone()))?;
            let index = footprint_index(board, reference)?;
            let current = board.footprints[index].layer;
            if current == target {
                return Ok(format!("{reference} já está em {layer}"));
            }
            if current != F_CU && current != B_CU {
                return Err(EditError::InvalidArgument(format!(
                    "a pegada '{reference}' está na camada {} e não pode ser virada para {layer}",
                    current.name()
                )));
            }
            let mut flipped = (*board.footprints[index]).clone();
            flip_footprint(board, &mut flipped);
            if flipped.layer != target {
                return Err(EditError::InvalidArgument(format!(
                    "o flip da pegada '{reference}' não chegou à camada {layer}"
                )));
            }
            board.footprints[index] = flipped.into();
            Ok(format!("{reference}: camada {layer}"))
        }
        BoardEdit::SetTrackWidth { uuid, width_nm } => {
            let kiid = parse_item_uuid(uuid, "set_track_width")?;
            if *width_nm <= 0 {
                return Err(EditError::InvalidArgument(format!(
                    "a largura da trilha deve ser > 0 nm (recebido {width_nm})"
                )));
            }
            for item in &mut board.tracks {
                if let BoardTrack::Track(track) = item {
                    if track.uuid == kiid {
                        track.width = *width_nm;
                        return Ok(format!("trilha {kiid}: largura = {width_nm} nm"));
                    }
                }
            }
            Err(EditError::UnknownItem(uuid.clone()))
        }
        BoardEdit::SetTrackNet { uuid, net } => {
            let kiid = parse_item_uuid(uuid, "set_track_net")?;
            let position = board
                .tracks
                .iter()
                .position(|item| item.uuid() == kiid)
                .ok_or_else(|| EditError::UnknownItem(uuid.clone()))?;
            let net_code = resolve_net(board, net.as_deref())?;
            let kind = match &board.tracks[position] {
                BoardTrack::Track(_) => "trilha",
                BoardTrack::Via(_) => "via",
            };
            let net_detail = if net_code == 0 {
                "sem rede".to_string()
            } else {
                format!("rede {:?}", board.net_name(net_code))
            };
            match &mut board.tracks[position] {
                BoardTrack::Track(track) => track.net = net_code,
                BoardTrack::Via(via) => via.net = net_code,
            }
            Ok(format!("{kind} {kiid}: {net_detail}"))
        }
        BoardEdit::SetViaSize {
            uuid,
            diameter_nm,
            drill_nm,
        } => {
            let kiid = parse_item_uuid(uuid, "set_via_size")?;
            if *drill_nm <= 0 || *diameter_nm <= *drill_nm {
                return Err(EditError::InvalidArgument(format!(
                    "via inválida: diâmetro {diameter_nm} nm deve ser > drill {drill_nm} nm > 0"
                )));
            }
            let position = board
                .tracks
                .iter()
                .position(|item| match item {
                    BoardTrack::Via(via) => via.uuid == kiid,
                    BoardTrack::Track(_) => false,
                })
                .ok_or_else(|| EditError::UnknownItem(uuid.clone()))?;
            let copper_count = board.copper_layer_count;
            if let BoardTrack::Via(via) = &mut board.tracks[position] {
                via.padstack.copper_layer_mut(F_CU).shape.size = V2 {
                    x: *diameter_nm,
                    y: *diameter_nm,
                };
                via.padstack.drill.size = V2 {
                    x: *drill_nm,
                    y: *drill_nm,
                };
                via.sanitize_layers(copper_count);
            }
            Ok(format!(
                "via {kiid}: diâmetro {diameter_nm} nm, drill {drill_nm} nm"
            ))
        }
        BoardEdit::RemoveNet { name } => {
            let code = board
                .nets
                .iter()
                .enumerate()
                .skip(1)
                .find(|(_, existing)| existing.as_str() == name)
                .map(|(index, _)| index as i32)
                .ok_or_else(|| EditError::UnknownNet(name.clone()))?;
            if board_net_codes(board).contains(&code) {
                return Err(EditError::InvalidArgument(format!(
                    "a rede '{name}' está em uso e não pode ser removida"
                )));
            }
            board.nets.remove(code as usize);
            remap_nets_after_removal(board, code);
            render_board(board)?;
            Ok(format!("rede {name:?} (código {code}) removida"))
        }
    }
}

fn parse_item_uuid(raw: &str, operation: &str) -> Result<Kiid, EditError> {
    Kiid::parse(raw).ok_or_else(|| {
        EditError::InvalidArgument(format!("UUID inválido para {operation}: {raw:?}"))
    })
}

fn push_drawing_net_codes(drawing: &Drawing, out: &mut Vec<i32>) {
    match drawing {
        Drawing::Shape(shape) => out.push(shape.net),
        Drawing::TextBox(textbox) => out.push(textbox.net),
        Drawing::Table(table) => {
            out.extend(table.cells.iter().map(|cell| cell.textbox.net));
        }
        _ => {}
    }
}

fn board_net_codes(board: &Board) -> Vec<i32> {
    let mut codes = Vec::new();
    for fp in &board.footprints {
        for pad in &fp.pads {
            codes.push(pad.net);
            for props in pad.padstack.copper_props.values() {
                codes.extend(
                    props
                        .custom_shapes
                        .iter()
                        .map(|primitive| primitive.shape.net),
                );
            }
        }
        for drawing in &fp.drawings {
            push_drawing_net_codes(drawing, &mut codes);
        }
        codes.extend(fp.zones.iter().map(|zone| zone.net));
    }
    for item in &board.tracks {
        match item {
            BoardTrack::Track(track) => codes.push(track.net),
            BoardTrack::Via(via) => codes.push(via.net),
        }
    }
    for drawing in &board.drawings {
        push_drawing_net_codes(drawing, &mut codes);
    }
    codes.extend(board.zones.iter().map(|zone| zone.net));
    codes
}

fn remap_net_code(net: &mut i32, removed: i32) {
    if *net == removed {
        *net = 0;
    } else if *net > removed {
        *net -= 1;
    }
}

fn remap_drawing_nets(drawing: &mut Drawing, removed: i32) {
    match drawing {
        Drawing::Shape(shape) => remap_net_code(&mut shape.net, removed),
        Drawing::TextBox(textbox) => remap_net_code(&mut textbox.net, removed),
        Drawing::Table(table) => {
            for cell in &mut table.cells {
                remap_net_code(&mut cell.textbox.net, removed);
            }
        }
        _ => {}
    }
}

fn remap_nets_after_removal(board: &mut Board, removed: i32) {
    for fp in &mut board.footprints {
        for pad in &mut fp.pads {
            remap_net_code(&mut pad.net, removed);
            for props in pad.padstack.copper_props.values_mut() {
                for primitive in &mut props.custom_shapes {
                    remap_net_code(&mut primitive.shape.net, removed);
                }
            }
        }
        for drawing in &mut fp.drawings {
            remap_drawing_nets(drawing, removed);
        }
        for zone in &mut fp.zones {
            remap_net_code(&mut zone.net, removed);
        }
    }
    for item in &mut board.tracks {
        match item {
            BoardTrack::Track(track) => remap_net_code(&mut track.net, removed),
            BoardTrack::Via(via) => remap_net_code(&mut via.net, removed),
        }
    }
    for drawing in &mut board.drawings {
        remap_drawing_nets(drawing, removed);
    }
    for zone in &mut board.zones {
        remap_net_code(&mut zone.net, removed);
    }
}

fn footprint_index(board: &Board, reference: &str) -> Result<usize, EditError> {
    board
        .footprints
        .iter()
        .position(|fp| fp.reference() == reference)
        .ok_or_else(|| EditError::UnknownReference(reference.to_string()))
}

fn resolve_copper_layer(board: &Board, layer: &str) -> Result<PcbLayerId, EditError> {
    let id = PcbLayerId::name_to_layer(layer)
        .ok_or_else(|| EditError::UnknownLayer(layer.to_string()))?;
    if !id.is_copper() || !board.enabled_layers.contains(id) {
        return Err(EditError::UnknownLayer(layer.to_string()));
    }
    Ok(id)
}

fn resolve_net(board: &Board, net: Option<&str>) -> Result<i32, EditError> {
    match net {
        None => Ok(0),
        Some(name) => {
            if name.is_empty() {
                return Err(EditError::UnknownNet(name.to_string()));
            }
            board
                .nets
                .iter()
                .enumerate()
                .skip(1)
                .find(|(_, existing)| existing.as_str() == name)
                .map(|(index, _)| index as i32)
                .ok_or_else(|| EditError::UnknownNet(name.to_string()))
        }
    }
}

fn footprint_uses_uuid(fp: &Footprint, uuid: Kiid) -> bool {
    fp.uuid == uuid
        || fp
            .generated_field_ids
            .iter()
            .any(|(a, b)| *a == uuid || *b == uuid)
        || fp.fields.iter().any(|field| field.text.uuid == uuid)
        || fp.pads.iter().any(|pad| pad.uuid == uuid)
        || fp.drawings.iter().any(|drawing| drawing.uuid() == uuid)
        || fp.zones.iter().any(|zone| zone.uuid == uuid)
        || fp.points.iter().any(|point| point.uuid == uuid)
        || fp.groups.iter().any(|group| group.uuid == uuid)
}

fn uuid_in_use(board: &Board, uuid: Kiid) -> bool {
    board.tracks.iter().any(|track| track.uuid() == uuid)
        || board.drawings.iter().any(|drawing| drawing.uuid() == uuid)
        || board.zones.iter().any(|zone| zone.uuid == uuid)
        || board.points.iter().any(|point| point.uuid == uuid)
        || board.groups.iter().any(|group| group.uuid == uuid)
        || board
            .generators
            .iter()
            .any(|generator| generator.uuid == uuid)
        || board.markers.iter().any(|marker| marker.uuid == uuid)
        || board
            .footprints
            .iter()
            .any(|fp| footprint_uses_uuid(fp, uuid))
}

/// UUID determinístico (UUIDv5 do nome) para uma edição: reaplicar a mesma
/// lista de edições à mesma placa produz exatamente o mesmo texto KiCad,
/// permitindo cache, DRC reprodutível e diff estável. Colisões ganham sufixo.
fn deterministic_uuid(board: &Board, key: &str) -> Kiid {
    for n in 0u32.. {
        let seed = if n == 0 {
            format!("techne.eda.edit/1:{key}")
        } else {
            format!("techne.eda.edit/1:{key}#{n}")
        };
        let uuid = Kiid::from_name(&seed);
        if uuid != Kiid::NIL && !uuid_in_use(board, uuid) {
            return uuid;
        }
    }
    unreachable!("espaço de UUIDs esgotado")
}

fn build_report(board: &Board, applied: Vec<AppliedEdit>) -> EditReport {
    let mut tracks = 0usize;
    let mut vias = 0usize;
    for item in board.tracks.iter() {
        match item {
            BoardTrack::Track(_) => tracks += 1,
            BoardTrack::Via(_) => vias += 1,
        }
    }
    let nets = board.nets.iter().filter(|name| !name.is_empty()).count();
    EditReport {
        schema: EDIT_REPORT_SCHEMA.to_string(),
        applied,
        footprints: board.footprints.len(),
        tracks,
        vias,
        nets,
    }
}

fn load_board_file(path: &Path) -> Result<Board, EditError> {
    let bytes =
        std::fs::read(path).map_err(|e| EditError::Io(format!("{}: {e}", path.display())))?;
    let text = String::from_utf8(bytes).map_err(|e| {
        EditError::Parse(format!(
            "{}: conteúdo não é UTF-8 válido: {e}",
            path.display()
        ))
    })?;
    // `with_scene_ids` torna determinísticos os UUIDs que o parser gera para
    // itens sem uuid (campos, etc.); sem isso o texto reescrito mudaria a cada
    // carga e quebraria reprodutibilidade do modelo/.teda.
    if let Some(utf8_path) = path.to_str() {
        let loaded = kelvin_engine::kiid::with_scene_ids(|| {
            let mut reporter = Reporter::default();
            get_board(utf8_path, &mut reporter).map(|loaded| loaded.board)
        });
        if let Some(board) = loaded {
            return Ok(board);
        }
    }
    kelvin_engine::kiid::with_scene_ids(|| parse_board(&text))
        .map_err(|e| EditError::Parse(format!("{}: {e}", path.display())))
}

fn render_board(board: &Board) -> Result<String, EditError> {
    let text = write_board(board);
    parse_board(&text)
        .map_err(|e| EditError::Write(format!("o board reescrito não reparseia: {e}")))?;
    Ok(text)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), EditError> {
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    std::fs::create_dir_all(parent)
        .map_err(|e| EditError::Write(format!("{}: {e}", parent.display())))?;
    if path.file_name().is_none() {
        return Err(EditError::Write(format!(
            "{}: destino sem nome de arquivo",
            path.display()
        )));
    }
    let pid = std::process::id();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let mut temp = None;
    let mut file = None;
    for attempt in 0..1024u32 {
        let candidate = parent.join(format!(".eda_edit-{pid}-{stamp}-{attempt}.tmp"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(opened) => {
                temp = Some(candidate);
                file = Some(opened);
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(EditError::Write(format!(
                    "{}: {error}",
                    candidate.display()
                )));
            }
        }
    }
    let Some(temp_path) = temp else {
        return Err(EditError::Write(format!(
            "{}: não foi possível criar arquivo temporário",
            path.display()
        )));
    };
    let Some(mut temp_file) = file else {
        let _ = std::fs::remove_file(&temp_path);
        return Err(EditError::Write(format!(
            "{}: arquivo temporário sem descritor",
            temp_path.display()
        )));
    };
    let write_result = (|| -> std::io::Result<()> {
        use std::io::Write;
        temp_file.write_all(bytes)?;
        temp_file.sync_all()?;
        Ok(())
    })();
    drop(temp_file);
    if let Err(error) = write_result {
        let _ = std::fs::remove_file(&temp_path);
        return Err(EditError::Write(format!(
            "{}: {error}",
            temp_path.display()
        )));
    }
    if let Err(error) = std::fs::rename(&temp_path, path) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(EditError::Write(format!("{}: {error}", path.display())));
    }
    Ok(())
}
