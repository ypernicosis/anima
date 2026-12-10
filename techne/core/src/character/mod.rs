//! Low-poly character workbench.
//!
//! The tutorial this module follows is a head modelled plane by plane over a
//! front and a side photograph. The workbench gives that method its measuring
//! and checking instruments:
//!
//! - [`sheet`] — front/side references reduced to head units;
//! - [`head`] — a symmetric all-quad head cage with loops on the feature lines;
//! - [`hair`] — a scalp cap and clumped hair cards;
//! - [`check`] — the gate: quads, manifold, symmetry, budget, proportions;
//! - [`recipe`] — the tutorial's steps, in order, with the Blender shortcut and
//!   the techne equivalent for each.
//!
//! The geometry is plain [`crate::model::bmesh::BMesh`], so every result opens
//! in the model studio, can be edited with the existing tools and exported as
//! OBJ/STL like any other object.

pub mod check;
pub mod hair;
pub mod head;
pub mod recipe;
pub mod sheet;

pub use check::{report, MeshReport};
pub use hair::{hair, HairSpec};
pub use head::{head, HeadSpec};
pub use recipe::{Stage, Step};
pub use sheet::{FaceLandmarks, Point, RefSheet, SheetMeasures};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_workbench_builds_a_head_with_hair_and_passes_the_gate() {
        let spec = HeadSpec::default();
        let h = head(&spec);
        let r = report(&h);
        assert!(r.passes(8000), "{r:?}");
        let hair = hair(
            &HairSpec {
                count: 80,
                ..Default::default()
            },
            &spec,
        );
        assert!(hair.faces.len() > 80);
        let rs = report(&hair);
        assert_eq!(rs.non_manifold_edges, 0);
    }
}
