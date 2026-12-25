pub mod board;
pub mod common;
pub mod editor;
pub mod enums;
pub mod net_classes;
pub mod nng;
pub mod pcb;
pub mod plugin;
pub mod sch;
pub mod server;
pub mod text;
pub mod utils;

#[cfg(test)]
mod tests;

#[allow(clippy::all, clippy::pedantic)]
pub mod kiapi {
    pub mod common {
        include!(concat!(env!("OUT_DIR"), "/kiapi.common.rs"));
        pub mod types {
            include!(concat!(env!("OUT_DIR"), "/kiapi.common.types.rs"));
        }
        pub mod commands {
            include!(concat!(env!("OUT_DIR"), "/kiapi.common.commands.rs"));
        }
        pub mod project {
            include!(concat!(env!("OUT_DIR"), "/kiapi.common.project.rs"));
        }
    }
    pub mod board {
        include!(concat!(env!("OUT_DIR"), "/kiapi.board.rs"));
        pub mod types {
            include!(concat!(env!("OUT_DIR"), "/kiapi.board.types.rs"));
        }
        pub mod commands {
            include!(concat!(env!("OUT_DIR"), "/kiapi.board.commands.rs"));
        }
    }
    pub mod schematic {
        pub mod types {
            include!(concat!(env!("OUT_DIR"), "/kiapi.schematic.types.rs"));
        }
    }
}
