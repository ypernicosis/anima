// Port of KiCad 10.0.8 pcbnew/pcb_io/allegro/allegro_builder.cpp: buildTrack, buildVia and createTracks.

use crate::geom::V2;
use crate::kiid::Kiid;
use crate::pcb::layer::{PcbLayerId, F_CU, UNDEFINED_LAYER};
use crate::pcb::track::{BoardTrack, Track, Via};

use super::block_types::{pad_type, Block, Data};
use super::builder::{data_as, Builder, ZoneFillShape};
use super::structs::layer_class;

impl<'a> Builder<'a> {
    fn build_track(&mut self, block: &'a Block, net_code: i32) -> Vec<BoardTrack> {
        let track = data_as!(block, Track);
        let mut items = Vec::new();
        if track.layer.class == layer_class::ANTI_ETCH {
            return items;
        }
        let layer = self.get_layer(track.layer);
        for segment_block in self.walk(track.first_seg_ptr, block.key) {
            match &segment_block.data {
                Data::Segment(segment) => {
                    items.push(BoardTrack::Track(Track {
                        start: self.scale_point(segment.start_x, segment.start_y),
                        mid: None,
                        end: self.scale_point(segment.end_x, segment.end_y),
                        width: self.scale_int(segment.width as i32),
                        layer,
                        has_solder_mask: false,
                        local_solder_mask_margin: None,
                        net: net_code,
                        locked: false,
                        uuid: Kiid::random(),
                    }));
                }
                Data::Arc(arc) => {
                    let (start, mid, end) = self.arc_track_points(arc);
                    items.push(BoardTrack::Track(Track {
                        start,
                        mid: Some(mid),
                        end,
                        width: self.scale_int(arc.width as i32),
                        layer,
                        has_solder_mask: false,
                        local_solder_mask_margin: None,
                        net: net_code,
                        locked: false,
                        uuid: Kiid::random(),
                    }));
                }
                _ => {}
            }
        }
        items
    }

    fn build_via(&mut self, block: &Block, net_code: i32) -> Option<BoardTrack> {
        let via_data = data_as!(block, Via);
        let padstack_block = self.expect_block(via_data.padstack, 0x1C)?;
        let padstack = data_as!(padstack_block, Padstack);
        let mut via = Via::new();
        via.pos = self.scale_point(via_data.coords_x, via_data.coords_y);
        via.net = net_code;
        let mut via_width = 0;
        if padstack.layer_count > 0 {
            let pad_comp = padstack.components[padstack.num_fixed_comp_entries + 2];
            if pad_comp.kind != pad_type::NULL {
                via_width = self.scale_int(pad_comp.w);
            }
        }
        let mut via_drill = self.scale_int(padstack.drill_size as i32);
        if via_drill == 0 {
            via_drill = via_width / 2;
        }
        if via_width <= 0 {
            via_width = via_drill * 2;
        }
        via.padstack.set_size(V2::new(via_width, via_width), F_CU);
        via.padstack.drill.size = V2::new(via_drill, via_drill);
        Some(BoardTrack::Via(via))
    }

    pub fn create_tracks(&mut self) {
        let list = self.db.header.ll_0x1b_nets;
        for block in self.walk(list.head, list.tail) {
            if block.block_type != 0x1B {
                self.report_unexpected_block_type(block.block_type, 0x1B, 0, block.offset, "Net");
                continue;
            }
            let net = data_as!(block, Net);
            let Some(&net_code) = self.net_cache.get(&block.key) else { continue };
            for assign_block in self.walk(net.assignment, block.key) {
                if assign_block.block_type != 0x04 {
                    self.report_unexpected_block_type(assign_block.block_type, 0x04, 0, block.offset, "Net assignment");
                    continue;
                }
                let assign = data_as!(assign_block, NetAssignment);
                for conn_block in self.walk(assign.conn_item, assign_block.key) {
                    let mut new_items: Vec<BoardTrack> = Vec::new();
                    match conn_block.block_type {
                        0x05 => new_items = self.build_track(conn_block, net_code),
                        0x33 => new_items.extend(self.build_via(conn_block, net_code)),
                        0x28 => {
                            let fill = data_as!(conn_block, Shape);
                            let layer = self.get_layer(fill.layer);
                            if layer != UNDEFINED_LAYER {
                                self.set_zone_fill_shape(conn_block, net_code, layer);
                            }
                        }
                        _ => {}
                    }
                    self.board.tracks.extend(new_items);
                }
            }
        }
    }

    fn set_zone_fill_shape(&mut self, block: &'a Block, net_code: i32, layer: PcbLayerId) {
        let value = ZoneFillShape { block, net_code, layer };
        *self.zone_fill_shapes.entry(block.key, || value) = value;
    }
}
