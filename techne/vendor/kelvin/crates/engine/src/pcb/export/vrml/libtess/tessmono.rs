// Port of SGI libtess (Mesa GLU 9.0.3 src/libtess/tessmono.c), the GLU tessellator that KiCad 10.0.8
// utils/idftools/vrml_layer.cpp calls.
// SGI FREE SOFTWARE LICENSE B (Version 2.0, Sept. 18, 2008). Copyright (C) 1991-2000 Silicon Graphics, Inc. All Rights
// Reserved. See the notice in mod.rs and http://oss.sgi.com/projects/FreeB/.

use super::geom::{St, edge_sign, vert_leq};
use super::mesh::{E_HEAD, EId, F_HEAD, FId, Mesh, VId, sym};

fn st(mesh: &Mesh, v: VId) -> St {
    let vertex = mesh.vx(v);
    St { s: vertex.s, t: vertex.t }
}

fn edge_goes_left(mesh: &Mesh, e: EId) -> bool {
    vert_leq(st(mesh, mesh.dst(e)), st(mesh, mesh.org(e)))
}

fn edge_goes_right(mesh: &Mesh, e: EId) -> bool {
    vert_leq(st(mesh, mesh.org(e)), st(mesh, mesh.dst(e)))
}

fn tessellate_mono_region(mesh: &mut Mesh, face: FId) {
    let mut up = mesh.fc(face).an_edge;
    while vert_leq(st(mesh, mesh.dst(up)), st(mesh, mesh.org(up))) {
        up = mesh.lprev(up);
    }
    while vert_leq(st(mesh, mesh.org(up)), st(mesh, mesh.dst(up))) {
        up = mesh.lnext(up);
    }
    let mut lo = mesh.lprev(up);
    while mesh.lnext(up) != lo {
        if vert_leq(st(mesh, mesh.dst(up)), st(mesh, mesh.org(lo))) {
            while mesh.lnext(lo) != up
                && (edge_goes_left(mesh, mesh.lnext(lo))
                    || edge_sign(st(mesh, mesh.org(lo)), st(mesh, mesh.dst(lo)), st(mesh, mesh.dst(mesh.lnext(lo)))) <= 0.0)
            {
                let temp = mesh.connect(mesh.lnext(lo), lo);
                lo = sym(temp);
            }
            lo = mesh.lprev(lo);
        } else {
            while mesh.lnext(lo) != up
                && (edge_goes_right(mesh, mesh.lprev(up))
                    || edge_sign(st(mesh, mesh.dst(up)), st(mesh, mesh.org(up)), st(mesh, mesh.org(mesh.lprev(up)))) >= 0.0)
            {
                let temp = mesh.connect(up, mesh.lprev(up));
                up = sym(temp);
            }
            up = mesh.lnext(up);
        }
    }
    while mesh.lnext(mesh.lnext(lo)) != up {
        let temp = mesh.connect(mesh.lnext(lo), lo);
        lo = sym(temp);
    }
}

pub fn tessellate_interior(mesh: &mut Mesh) {
    let mut f = mesh.fc(F_HEAD).next;
    while f != F_HEAD {
        let next = mesh.fc(f).next;
        if mesh.fc(f).inside {
            tessellate_mono_region(mesh, f);
        }
        f = next;
    }
}

pub fn set_winding_number(mesh: &mut Mesh, value: i32, keep_only_boundary: bool) {
    let mut e = mesh.ed(E_HEAD).next;
    while e != E_HEAD {
        let e_next = mesh.ed(e).next;
        let left_inside = mesh.fc(mesh.lface(e)).inside;
        if mesh.fc(mesh.rface(e)).inside != left_inside {
            mesh.ed_mut(e).winding = if left_inside { value } else { -value };
        } else if !keep_only_boundary {
            mesh.ed_mut(e).winding = 0;
        } else {
            mesh.mesh_delete(e);
        }
        e = e_next;
    }
}
