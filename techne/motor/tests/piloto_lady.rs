//! Compatibilidade dos formatos nativos com a ponte `godot_ponte` no piloto
//! Lady of Steel: primitiva no esquema Godot (`PlaneMesh` + `properties`) e
//! câmera com `current` também são lidas pelo `motor`; a serialização continua
//! no esquema nativo (`plane`/`box`/..., `active`).

use motor::cena::{Cena, NodeKind, PrimitiveDef};
use serde_json::json;

#[test]
fn cena_da_ponte_com_plane_mesh_e_camera_current_e_lida_pelo_motor() {
    let cena = Cena::from_json(
        r#"{
          "format": "anima.cena", "version": 1, "name": "ponte",
          "nodes": [
            {"id": "n0", "kind": "node3d"},
            {"id": "n1", "kind": "mesh_instance", "parent": "n0",
             "primitive": {"type": "PlaneMesh", "properties": {"size": "Vector2(40.0, 40.0)"}}},
            {"id": "n2", "kind": "mesh_instance", "parent": "n0",
             "primitive": {"type": "BoxMesh", "properties": {"size": "Vector3(2, 3, 4)"}}},
            {"id": "n3", "kind": "camera", "parent": "n0",
             "camera": {"fov": 60.0, "near": 0.2, "far": 800.0, "current": true}}
          ]
        }"#,
    )
    .expect("cena no esquema da ponte deve carregar");
    assert_eq!(
        cena.nodes[1].primitive,
        Some(PrimitiveDef::Plane { size: [40.0, 40.0] })
    );
    assert_eq!(
        cena.nodes[2].primitive,
        Some(PrimitiveDef::Box {
            size: [2.0, 3.0, 4.0]
        })
    );
    let cam = cena.nodes[3].camera.as_ref().expect("câmera");
    assert!(cam.active);
    assert!((cam.fov - 60.0).abs() < 1e-4);
    assert_eq!(cena.nodes[1].kind, NodeKind::MeshInstance);

    // Serializa de volta no esquema nativo do motor e relê.
    let texto = cena.to_json_pretty().unwrap();
    let v: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(
        v["nodes"][1]["primitive"],
        json!({"type": "plane", "size": [40.0, 40.0]})
    );
    assert_eq!(v["nodes"][3]["camera"]["active"], true);
    let relida = Cena::from_json(&texto).unwrap();
    assert_eq!(relida, cena);
}
