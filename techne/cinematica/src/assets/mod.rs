//! Portes dos módulos de assets da skill cinematográfica (um arquivo por módulo Python).

use crate::mesh::Part;
use serde_json::Value;

pub mod backdrop;
pub mod blockout;
pub mod casters;
pub mod harbour;
pub mod kit_roof;
pub mod mid;
pub mod r1;
pub mod r1_roof;
pub mod r2;
pub mod r2_roof;
pub mod signs;
pub mod street;
pub mod tower;
pub mod tower_roof;
pub mod traffic;
pub mod trees;
pub mod triple;
pub mod vehicles;
pub mod village;

pub fn build(id: &str, params: &Value, seed: i64) -> Option<Vec<Part>> {
    let name = id.trim().to_ascii_lowercase();
    Some(match name.as_str() {
        "backdrop" | "fundo" => backdrop::build(params, seed),
        "blockout" => blockout::build(params, seed),
        "casters" => casters::build(params, seed),
        "kit_roof" | "kitroof" => kit_roof::build(params, seed),
        "harbour" | "porto" => harbour::build(params, seed),
        "mid" => mid::build(params, seed),
        "r1" => r1::build(params, seed),
        "r1_roof" | "r1roof" => r1_roof::build(params, seed),
        "r2" => r2::build(params, seed),
        "r2_roof" | "r2roof" => r2_roof::build(params, seed),
        "signs" | "placas" => signs::build(params, seed),
        "street" | "rua" => street::build(params, seed),
        "tower" | "torre" => tower::build(params, seed),
        "tower_roof" | "torreroof" => tower_roof::build(params, seed),
        "traffic" | "trafego" => traffic::build(params, seed),
        "trees" | "arvores" => trees::build(params, seed),
        "triple" => triple::build(params, seed),
        "vehicles" | "veiculos" => vehicles::build(params, seed),
        "village" | "vila" => village::build(params, seed),
        _ => return None,
    })
}
