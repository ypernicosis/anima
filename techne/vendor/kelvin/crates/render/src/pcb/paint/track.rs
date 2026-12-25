// Port of KiCad 10.0.8 pcbnew/pcb_painter.cpp (draw PCB_TRACK, PCB_ARC, PCB_VIA, renderNetNameForSegment, drawBackdrillIndicator)
// and pcbnew/pcb_track.cpp (ViewGetLayers, ViewGetLOD).

use std::collections::{HashMap, HashSet};

use kelvin_engine::core::sch_label_orientation::normalize90;
use kelvin_engine::geom::V2;
use kelvin_engine::kiid::Kiid;
use kelvin_engine::pcb::board::Board;
use kelvin_engine::pcb::layer::{PcbLayerId, B_CU, F_CU};
use kelvin_engine::pcb::track::{BoardTrack, Track, Via, ViaType};
use kelvin_engine::pcb::trigo::calc_arc_center;
use kelvin_engine::settings::layer_ids::*;

use super::geometry::*;
use super::{deps, lod_scale_for_threshold, Painter, TrackClearanceMode, LOD_HIDE, LOD_SHOW};
use crate::pcb::color::ItemClass;
use crate::pcb::layers::*;

pub(crate) fn net_label_tracks(board: &Board) -> HashSet<Kiid> {
    let tracks: Vec<&Track> = board.tracks.iter().filter_map(|t| match t { BoardTrack::Track(t) if t.net > 0 => Some(t), _ => None }).collect();
    let mut by_point: HashMap<(i32, i32, i32), Vec<usize>> = HashMap::new();
    for (i, t) in tracks.iter().enumerate() {
        by_point.entry((t.net, t.start.x, t.start.y)).or_default().push(i);
        by_point.entry((t.net, t.end.x, t.end.y)).or_default().push(i);
    }
    let length = |t: &Track| -> f64 {
        let seg = |a: V2, b: V2| { let d = b - a; (f64::from(d.x).powi(2) + f64::from(d.y).powi(2)).sqrt() };
        match t.mid {
            Some(mid) => seg(t.start, mid) + seg(mid, t.end),
            None => seg(t.start, t.end),
        }
    };
    let mut seen = vec![false; tracks.len()];
    let mut out = HashSet::new();
    for i in 0..tracks.len() {
        if seen[i] {
            continue;
        }
        let mut comp = Vec::new();
        let mut stack = vec![i];
        seen[i] = true;
        while let Some(k) = stack.pop() {
            comp.push(k);
            let t = tracks[k];
            for p in [t.start, t.end] {
                if let Some(ns) = by_point.get(&(t.net, p.x, p.y)) {
                    for &n in ns {
                        if !seen[n] && tracks[n].layer == t.layer {
                            seen[n] = true;
                            stack.push(n);
                        }
                    }
                }
            }
        }
        if let Some(&best) = comp.iter().max_by(|&&a, &&b| length(tracks[a]).partial_cmp(&length(tracks[b])).unwrap_or(std::cmp::Ordering::Equal)) {
            out.insert(tracks[best].uuid);
        }
    }
    out
}

fn track_mask_expansion(track: &Track, solder_mask_expansion: i32) -> i32 {
    let margin = track.local_solder_mask_margin.unwrap_or(solder_mask_expansion);
    if margin < 0 { margin.max(-track.width / 2) } else { margin }
}

impl Painter<'_> {
    pub fn paint_track(&mut self, track: &Track) {
        self.class = ItemClass::Track;
        self.deps |= deps::VISIBILITY | deps::ACTIVE_LAYER | deps::TRACK_OPACITY;
        let layer = track.layer.0;
        let mut layers = vec![layer, netname_layer(layer), clearance_layer_for(layer)];
        if self.draws_track_borders() {
            layers.push(track_border_layer_for(layer));
        }
        if track.has_solder_mask {
            if track.layer == F_CU {
                layers.push(F_MASK);
            } else if track.layer == B_CU {
                layers.push(B_MASK);
            }
        }
        if track.locked {
            layers.push(LAYER_LOCKED_ITEM_SHADOW);
        }
        if !self.is_layer_visible(LAYER_TRACKS) {
            return;
        }
        for view_layer in layers {
            let lod = self.track_lod(track, view_layer);
            if lod == LOD_HIDE {
                continue;
            }
            self.on(view_layer, view_layer, lod);
            match track.mid {
                Some(mid) => self.draw_arc_track(track, mid, view_layer),
                None => self.draw_straight_track(track, view_layer),
            }
        }
    }

    fn draws_track_borders(&self) -> bool {
        self.st.translucent_tracks && self.st.display.track_fill && !self.st.display.printing && !self.st.display.plotting
    }

    fn track_lod(&mut self, track: &Track, view_layer: i32) -> f64 {
        let primary = self.st.active_layer;
        if is_track_border_layer(view_layer) {
            return lod_scale_for_threshold(i64::from(track.width), i64::from(mm(1.0)));
        }
        if is_netname_layer(view_layer) {
            if track.net <= 0 || (self.high_contrast() && track.layer.0 != primary) {
                return LOD_HIDE;
            }
            if !self.st.net_color_index.is_empty() && !self.st.net_labels.contains(&track.uuid) {
                return LOD_HIDE;
            }
            if track.mid.is_none() {
                let name_size = kelvin_engine::font::strings::unescape_string(&self.net_name(track.net)).chars().count() as i64 * i64::from(track.width);
                let d = track.end - track.start;
                if i64::from(d.x).pow(2) + i64::from(d.y).pow(2) < name_size * name_size {
                    return LOD_HIDE;
                }
            }
            return lod_scale_for_threshold(i64::from(track.width), i64::from(mm(4.0)));
        }
        if view_layer == LAYER_LOCKED_ITEM_SHADOW
            && (!self.is_layer_visible(track.layer.0) || (self.high_contrast() && track.layer.0 != primary))
        {
            return LOD_HIDE;
        }
        LOD_SHOW
    }

    fn draw_straight_track(&mut self, track: &Track, layer: i32) {
        let mut width = track.width;
        if is_netname_layer(layer) {
            if self.st.display.net_names < 2 || track.net <= 0 {
                return;
            }
            let name = kelvin_engine::font::strings::unescape_string(&self.net_name(track.net));
            self.render_net_name_for_segment(track.start, track.end, track.width, &name);
            return;
        }
        if is_copper_layer(layer) || is_solder_mask_layer(layer) || layer == LAYER_LOCKED_ITEM_SHADOW {
            let outline = !self.st.display.track_fill && layer != LAYER_LOCKED_ITEM_SHADOW;
            self.set_fill(!outline, outline);
            self.gal.line_width = gal_outline();
            if is_solder_mask_layer(layer) {
                width += track_mask_expansion(track, self.st.board.design.solder_mask_expansion) * 2;
            }
            if layer == LAYER_LOCKED_ITEM_SHADOW {
                width += self.locked_shadow_margin;
            }
            self.gal.draw_segment(track.start, track.end, f64::from(width));
        }
        if is_track_border_layer(layer) {
            self.set_fill(false, true);
            self.gal.line_width = gal_outline();
            self.gal.draw_segment(track.start, track.end, f64::from(width));
        }
        if is_clearance_layer(layer) && self.show_track_clearance() {
            let clearance = self.track_clearance(track, PcbLayerId(layer - LAYER_CLEARANCE_START));
            self.gal.line_width = gal_outline();
            self.set_fill(false, true);
            self.gal.draw_segment(track.start, track.end, f64::from(width + clearance * 2));
        }
    }

    fn show_track_clearance(&self) -> bool {
        self.st.display.track_clearance == TrackClearanceMode::ShowWithViaAlways && !self.st.display.printing
    }

    fn track_clearance(&self, track: &Track, layer: PcbLayerId) -> i32 {
        self.st.inputs.clearance.get(&(track.uuid, layer)).copied().unwrap_or(0)
    }

    fn draw_arc_track(&mut self, track: &Track, mid: V2, layer: i32) {
        let center = calc_arc_center(track.start, mid, track.end);
        let radius = (f64::from(track.start.x) - f64::from(center.x)).hypot(f64::from(track.start.y) - f64::from(center.y)).min(f64::from(i32::MAX) / 2.0);
        let (start, sweep) = arc_sweep(center, track.start, mid, track.end);
        let mut width = track.width;
        if is_netname_layer(layer) {
            if self.st.display.net_names < 2 || track.net <= 0 {
                return;
            }
            let name = kelvin_engine::font::strings::unescape_string(&self.net_name(track.net));
            if name.is_empty() {
                return;
            }
            if (radius * sweep).abs() < f64::from(width) * name.chars().count() as f64 {
                return;
            }
            let radial = mid - center;
            let orientation = normalize90(-f64::from(radial.x).atan2(-f64::from(radial.y)).to_degrees());
            let size = f64::from(width);
            let mut at = mid;
            if !self.st.net_color_index.is_empty() {
                let rl = (f64::from(radial.x).powi(2) + f64::from(radial.y).powi(2)).sqrt();
                if rl > 0.0 {
                    let dist = 0.95 * size;
                    at = V2::new((f64::from(mid.x) + f64::from(radial.x) / rl * dist).round() as i32, (f64::from(mid.y) + f64::from(radial.y) / rl * dist).round() as i32);
                }
            }
            self.track_label(&name, at, orientation, size);
            return;
        }
        if is_copper_layer(layer) || is_solder_mask_layer(layer) || layer == LAYER_LOCKED_ITEM_SHADOW {
            let outline = !self.st.display.track_fill && layer != LAYER_LOCKED_ITEM_SHADOW;
            self.set_fill(!outline, outline);
            self.gal.line_width = gal_outline();
            if is_solder_mask_layer(layer) {
                width += track_mask_expansion(track, self.st.board.design.solder_mask_expansion) * 2;
            }
            if layer == LAYER_LOCKED_ITEM_SHADOW {
                width += self.locked_shadow_margin;
            }
            self.gal.draw_arc_segment(center, radius, start, sweep, f64::from(width));
        }
        if is_track_border_layer(layer) {
            self.set_fill(false, true);
            self.gal.line_width = gal_outline();
            self.gal.draw_arc_segment(center, radius, start, sweep, f64::from(width));
        }
        if is_clearance_layer(layer) && self.show_track_clearance() {
            let active = self.st.active_layer;
            if is_copper_layer(active) && self.is_layer_visible(active) {
                let clearance = self.track_clearance(track, PcbLayerId(active));
                self.gal.line_width = gal_outline();
                self.set_fill(false, true);
                self.gal.draw_arc_segment(center, radius, start, sweep, f64::from(width + clearance * 2));
            }
        }
    }

    fn netname_pill(&mut self, center: V2, orientation_deg: f64, text_height: f64, chars: usize) {
        let text_w = chars as f64 * text_height * 0.62;
        let (pw, ph) = (text_w + text_height * 1.4, text_height * 2.0);
        let keep = self.gal.paint;
        self.gal.paint.layer = LAYER_PCB_BACKGROUND;
        self.gal.emit(crate::scene::Shape::RoundRect { center, size: V2::new(pw.round() as i32, ph.round() as i32), radius: (ph / 2.0).round() as i32, rotation: -orientation_deg.to_radians() });
        self.gal.paint = keep;
    }

    pub fn render_net_name_for_segment(&mut self, a: V2, b: V2, width: i32, name: &str) {
        let num_char = name.chars().count() as i64;
        let min_len = i64::from(width) * num_char;
        let d = b - a;
        if i64::from(d.x).pow(2) + i64::from(d.y).pow(2) < min_len * min_len {
            return;
        }
        let size = f64::from(width);
        let orientation = if b.y == a.y {
            0.0
        } else if b.x == a.x {
            90.0
        } else {
            normalize90(-f64::from(d.y).atan2(f64::from(d.x)).to_degrees())
        };
        let mut pos = V2::new(a.x.wrapping_add(d.x / 2), a.y.wrapping_add(d.y / 2));
        if !self.st.net_color_index.is_empty() {
            let len = (f64::from(d.x).powi(2) + f64::from(d.y).powi(2)).sqrt();
            if len > 0.0 {
                let (mut px, mut py) = (-f64::from(d.y) / len, f64::from(d.x) / len);
                if py > 0.0 || (py == 0.0 && px > 0.0) {
                    px = -px;
                    py = -py;
                }
                let dist = 0.95 * size;
                pos = V2::new((f64::from(pos.x) + px * dist).round() as i32, (f64::from(pos.y) + py * dist).round() as i32);
            }
        }
        self.track_label(name, pos, orientation, size);
    }

    fn track_label(&mut self, name: &str, at: V2, orientation: f64, width: f64) {
        let keep = self.gal.paint;
        if !self.st.net_color_index.is_empty() {
            let names = self.gal.layer;
            self.gal.layer = names - NETNAMES_LAYER_ID_START;
            self.netname_pill(at, orientation, width * 0.55, name.chars().count());
            self.gal.layer = names;
            self.gal.paint.layer = F_SILKS;
        }
        self.bitmap_text(name, at, orientation, width * 0.55, width / 12.0, false, None);
        self.gal.paint = keep;
    }

    pub fn paint_via(&mut self, via: &Via) {
        self.class = ItemClass::Via;
        self.deps |= deps::VISIBILITY | deps::ACTIVE_LAYER;
        let board = self.st.board;
        let mut layers = vec![LAYER_VIA_HOLES, LAYER_VIA_HOLEWALLS, LAYER_VIA_NETNAMES];
        let cu_mask = board.enabled_layers.copper_only();
        for l in layer_range(via.padstack.drill.start, via.padstack.drill.end, 32) {
            if cu_mask.contains(l) {
                layers.push(via_copper_layer_for(l.0));
                layers.push(clearance_layer_for(l.0));
            }
        }
        if via.locked {
            layers.push(LAYER_LOCKED_ITEM_SHADOW);
        }
        let set = via_layer_set(via, board);
        for mask in [kelvin_engine::pcb::layer::F_MASK, kelvin_engine::pcb::layer::B_MASK] {
            if set.contains(mask) {
                layers.push(mask.0);
            }
        }
        for view_layer in layers {
            let lod = self.via_lod(via, view_layer);
            if lod == LOD_HIDE {
                continue;
            }
            let legacy = self.st.display.use_via_color_for_normal_th_padstacks
                && !self.st.display.plotting && !self.st.display.printing
                && via.via_type == ViaType::Through && is_via_copper_layer(view_layer);
            self.on(view_layer, if legacy { LAYER_VIA_HOLES } else { view_layer }, lod);
            self.draw_via(via, view_layer);
        }
    }

    fn via_lod(&self, via: &Via, layer: i32) -> f64 {
        if !self.is_layer_visible(LAYER_VIAS) {
            return LOD_HIDE;
        }
        let board = self.st.board;
        if self.high_contrast() {
            let mut hc = self.st.active_layer;
            if FRONT_TECH.contains(&hc) {
                hc = F_CU.0;
            } else if BACK_TECH.contains(&hc) {
                hc = B_CU.0;
            }
            if is_copper_layer(hc) && via.via_type != ViaType::Through {
                let hc = PcbLayerId(hc);
                if is_copper_layer_lower_than(via.padstack.drill.start, hc) || is_copper_layer_lower_than(hc, via.padstack.drill.end) {
                    return LOD_HIDE;
                }
            }
        }
        if is_hole_layer(layer) {
            if via.via_type == ViaType::Through {
                if !self.any_physical_visible() {
                    return LOD_HIDE;
                }
            } else if !self.any_visible(via_layer_set(via, board)) {
                return LOD_HIDE;
            }
            return lod_scale_for_threshold(i64::from(via_drill(via)), i64::from(mm(0.25)));
        }
        if is_netname_layer(layer) {
            let flashed = if self.high_contrast() {
                via_flash_layer(via, board, self.st.inputs, PcbLayerId(self.st.active_layer))
            } else {
                self.any_flash_visible(via_layer_set(via, board), |l| via_flash_layer(via, board, self.st.inputs, l))
            };
            if !flashed {
                return LOD_HIDE;
            }
            return lod_scale_for_threshold(i64::from(via_width(via, F_CU)), i64::from(mm(10.0)));
        }
        if !is_copper_layer(layer) {
            return lod_scale_for_threshold(i64::from(via_width(via, F_CU)), i64::from(mm(0.6)));
        }
        LOD_SHOW
    }

    fn draw_via(&mut self, via: &Via, layer: i32) {
        let board = self.st.board;
        let center = via.pos;
        let copper_layer = if is_via_copper_layer(layer) { layer - LAYER_VIA_COPPER_START } else { layer };
        let current = PcbLayerId(copper_layer);
        let (top, bottom) = via_layer_pair(via);
        let blind_buried = matches!(via.via_type, ViaType::Blind | ViaType::Buried)
            || (via.via_type == ViaType::Micro && (top != F_CU || bottom != B_CU));
        if is_netname_layer(layer) {
            self.draw_via_netname(via, current);
            return;
        }
        let outline = !self.st.display.via_fill;
        self.set_fill(false, true);
        if outline {
            self.gal.line_width = gal_outline();
        }
        let drill = via_drill(via);
        if layer == LAYER_VIA_HOLEWALLS {
            let mut thickness = f64::from(self.hole_plating_thickness) * 1.5;
            let drill_radius = f64::from(drill) / 2.0;
            let max_radius = f64::from(via_width(via, top)) / 2.0;
            let mut radius = drill_radius + thickness;
            if radius > max_radius {
                radius = max_radius;
                thickness = radius - drill_radius;
            }
            if thickness <= 0.0 {
                return;
            }
            if !outline {
                self.gal.line_width = thickness;
                radius -= thickness / 2.0;
            }
            self.gal.fill = true;
            self.gal.draw_circle(center, radius);
            for d in [&via.padstack.secondary_drill, &via.padstack.tertiary_drill] {
                if d.size.x > 0 && !self.st.display.printing {
                    self.draw_backdrill_indicator(center, d.size.x, d.start.0, d.end.0);
                }
            }
        } else if layer == LAYER_VIA_HOLES {
            let radius = f64::from(drill) / 2.0;
            self.set_fill(true, false);
            if blind_buried && !self.st.display.printing {
                let keep = self.gal.paint;
                self.gal.paint.layer = top.0;
                self.gal.draw_arc(center, radius, std::f64::consts::PI, std::f64::consts::PI);
                self.gal.paint.layer = bottom.0;
                self.gal.draw_arc(center, radius, 0.0, std::f64::consts::PI);
                self.gal.paint = keep;
            } else {
                self.gal.draw_circle(center, radius);
            }
        } else if (layer == F_MASK || layer == B_MASK) && via_layer_set(via, board).contains(PcbLayerId(layer)) {
            let margin = board.design.solder_mask_expansion;
            self.set_fill(true, false);
            self.gal.draw_circle(center, f64::from(via_width(via, current)) / 2.0 + f64::from(margin));
        } else if is_copper_layer(copper_layer) {
            let width = via_width(via, current);
            let annular = (width - drill) / 2;
            let mut radius = f64::from(width) / 2.0;
            let draw = self.any_flash_visible(via_layer_set(via, board), |l| via_flash_layer(via, board, self.st.inputs, l))
                && via_flash_layer(via, board, self.st.inputs, current);
            if !outline {
                self.gal.line_width = f64::from(annular);
                radius -= f64::from(annular) / 2.0;
            }
            if draw {
                self.gal.draw_circle(center, radius);
                if !self.st.display.printing {
                    let ps = &via.padstack;
                    let ko = kelvin_engine::pcb::post_machining::post_machining_knockout(board, ps, current);
                    self.draw_post_machining_indicator(center, ko, current.0);
                }
            }
        } else if layer == LAYER_LOCKED_ITEM_SHADOW {
            self.gal.line_width = f64::from(self.locked_shadow_margin);
            self.gal.draw_circle(center, f64::from(via_width(via, current) + self.locked_shadow_margin) / 2.0);
        }
        if is_clearance_layer(layer) && self.show_track_clearance() {
            let cu = PcbLayerId(layer - LAYER_CLEARANCE_START);
            let radius = if via_flash_layer(via, board, self.st.inputs, cu) {
                f64::from(via_width(via, cu)) / 2.0
            } else {
                f64::from(drill) / 2.0 + f64::from(self.hole_plating_thickness)
            };
            let clearance = self.st.inputs.clearance.get(&(via.uuid, cu)).copied().unwrap_or(0);
            self.gal.line_width = gal_outline();
            self.set_fill(false, true);
            self.gal.draw_circle(center, radius + f64::from(clearance));
        }
    }

    fn draw_via_netname(&mut self, via: &Via, current: PcbLayerId) {
        let board = self.st.board;
        let net = kelvin_engine::font::strings::unescape_string(&self.net_name(via.net));
        let show_nets = self.st.display.net_names != 0 && !net.is_empty();
        let show_layers = via.via_type != ViaType::Through;
        if !show_nets && !show_layers {
            return;
        }
        let size = f64::from(via_width(via, current)).min(f64::from(mm(10.0)));
        let (top_id, bottom_id) = via_layer_pair(via);
        let number = |l: PcbLayerId| match l {
            F_CU => 1,
            B_CU => board.copper_layer_count,
            l => (l.0 - B_CU.0) / 2 + 1,
        };
        let layer_ids = format!("{}-{}", number(top_id), number(bottom_id));
        let min_chars = if show_layers { 6 } else { 3 };
        let mut tsize = 1.5 * size / (printable_char_count(&net) as f64).max(f64::from(min_chars));
        tsize = tsize.min(size) * 0.75;
        let mut y = 0.0;
        if show_layers && show_nets {
            y += tsize * 1.3 / 2.0;
        }
        let at = |y: f64| V2::new(via.pos.x, via.pos.y + y.round() as i32);
        if show_nets {
            self.bitmap_text(&net, at(y), 0.0, tsize, tsize / 10.0, false, None);
        }
        if show_layers {
            if show_nets {
                y -= tsize * 1.3;
            }
            self.bitmap_text(&layer_ids, at(y), 0.0, tsize, tsize / 10.0, false, None);
        }
    }

    pub fn draw_backdrill_indicator(&mut self, center: V2, drill: i32, start: i32, end: i32) {
        let radius = f64::from(drill) / 2.0;
        let keep = (self.gal.paint, self.gal.fill, self.gal.stroke, self.gal.line_width);
        self.set_fill(false, true);
        self.gal.line_width = (radius / 4.0).max(gal_outline() * 2.0);
        let pi = std::f64::consts::PI;
        self.gal.paint.layer = start;
        self.gal.draw_arc(center, radius, pi / 2.0, pi);
        self.gal.paint.layer = end;
        self.gal.draw_arc(center, radius, 1.5 * pi, pi);
        (self.gal.paint, self.gal.fill, self.gal.stroke, self.gal.line_width) = keep;
    }
}

pub fn gal_outline() -> f64 {
    super::gal::OUTLINE_WIDTH
}

pub fn printable_char_count(text: &str) -> usize {
    text.chars().filter(|&c| c != '~' && c != '{' && c != '}').count()
}
