// Port of SGI libtess (Mesa GLU 9.0.3 src/libtess/dict.c and dict-list.h), the GLU tessellator that KiCad 10.0.8
// utils/idftools/vrml_layer.cpp calls.
// SGI FREE SOFTWARE LICENSE B (Version 2.0, Sept. 18, 2008). Copyright (C) 1991-2000 Silicon Graphics, Inc. All Rights
// Reserved. See the notice in mod.rs and http://oss.sgi.com/projects/FreeB/.

use super::mesh::{NONE, RId};

pub type NodeId = u32;
pub const DICT_HEAD: NodeId = 0;

#[derive(Debug, Clone)]
pub struct DictNode {
    pub key: RId,
    pub next: NodeId,
    pub prev: NodeId,
}

#[derive(Debug, Clone)]
pub struct Dict {
    pub nodes: Vec<DictNode>,
}

impl Dict {
    pub fn new() -> Dict {
        Dict { nodes: vec![DictNode { key: NONE, next: DICT_HEAD, prev: DICT_HEAD }] }
    }

    pub fn key(&self, node: NodeId) -> RId {
        self.nodes[node as usize].key
    }

    pub fn succ(&self, node: NodeId) -> NodeId {
        self.nodes[node as usize].next
    }

    pub fn pred(&self, node: NodeId) -> NodeId {
        self.nodes[node as usize].prev
    }

    pub fn min(&self) -> NodeId {
        self.nodes[DICT_HEAD as usize].next
    }

    pub fn insert_before(&mut self, mut node: NodeId, key: RId, leq: impl Fn(RId, RId) -> bool) -> NodeId {
        loop {
            node = self.nodes[node as usize].prev;
            let node_key = self.nodes[node as usize].key;
            if node_key == NONE || leq(node_key, key) {
                break;
            }
        }
        let new_node = self.nodes.len() as NodeId;
        let next = self.nodes[node as usize].next;
        self.nodes.push(DictNode { key, next, prev: node });
        self.nodes[next as usize].prev = new_node;
        self.nodes[node as usize].next = new_node;
        new_node
    }

    pub fn delete(&mut self, node: NodeId) {
        let DictNode { next, prev, .. } = self.nodes[node as usize];
        self.nodes[next as usize].prev = prev;
        self.nodes[prev as usize].next = next;
    }

    pub fn search(&self, key_leq: impl Fn(RId) -> bool) -> NodeId {
        let mut node = DICT_HEAD;
        loop {
            node = self.nodes[node as usize].next;
            let node_key = self.nodes[node as usize].key;
            if node_key == NONE || key_leq(node_key) {
                return node;
            }
        }
    }
}
