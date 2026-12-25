//! The modeling engine: a Blender-inspired rewrite in Rust.
//!
//! The layers mirror the ones a modeler actually depends on:
//!
//! - **bmesh**   — the editable mesh: verts, explicit edges, face loops,
//!   selection flags and the topology operators (extrude, inset, loop cut,
//!   subdivide, merge, fill, delete);
//! - **modifiers** — the non-destructive stack (Catmull-Clark, mirror, array,
//!   solidify, bevel), evaluated on a copy;
//! - **scene**   — the data-block database (`Main`), objects, meshes,
//!   materials, collections, undo snapshots and RNA-style property paths;
//! - **render**  — the software viewport and picking maths.
//!
//! Nothing here is copied from Blender: the architecture (ID data-blocks,
//! copy-on-write evaluation, modes, a modifier stack, an edit cage) is studied
//! from the Blender source and rebuilt as original Rust.

pub mod anim;
pub mod bmesh;
pub mod boolean;
pub mod gltf;
pub mod io;
pub mod materials;
pub mod modifiers;
pub mod render;
pub mod scene;
pub mod sculpt;
pub mod uv;

pub use anim::{ease, AnimTrack, Interp, Keyframe};
pub use bmesh::{BMEdge, BMFace, BMesh, BMVert, Element};
pub use boolean::BooleanOp;
pub use gltf::{GltfMaterial, GltfMesh, GltfNode, GltfPrimitive, GltfScene};
pub use materials::{LibMaterial, MaterialLibrary};
pub use modifiers::{apply_stack, Modifier};
pub use render::{Camera, MeshView, Options};
pub use scene::{Collection, Main, Material, MeshData, Object, ObjectKind, ObjectMode, Primitive, PropValue, Scene, Transform};
pub use sculpt::{SculptBrush, SculptSettings};
pub use uv::UvProjection;
