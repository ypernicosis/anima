// Port of KiCad 10.0.8 3d-viewer/3d_rendering/raytracing/render_3d_raytrace_base.cpp (the buffer size and offset of
// initializeBlockPositions) and raytracing/mortoncodes.cpp (DecodeMorton2X, DecodeMorton2Y).

const RAYPACKET_DIM: u32 = 1 << 3;
const RAYPACKET_INVMASK: u32 = !(RAYPACKET_DIM - 1);

fn compact_1_by_1(x: u32) -> u32 {
    let mut x = x & 0x5555_5555;
    x = (x ^ (x >> 1)) & 0x3333_3333;
    x = (x ^ (x >> 2)) & 0x0f0f_0f0f;
    x = (x ^ (x >> 4)) & 0x00ff_00ff;
    (x ^ (x >> 8)) & 0x0000_ffff
}

pub fn real_buffer(window: (u32, u32)) -> Option<((u32, u32), (u32, u32))> {
    let margin = 4 * RAYPACKET_DIM + 4;
    if window.0 <= margin || window.1 <= margin {
        return None;
    }
    let (limit_x, limit_y) = (window.0 - margin, window.1 - margin);
    let mut real = (0, 0);
    let mut i: u32 = 0;
    loop {
        let (m_x, m_y) = (compact_1_by_1(i), compact_1_by_1(i >> 1));
        i += 1;
        let block = (m_x * 4 * RAYPACKET_DIM - m_x * 4, m_y * 4 * RAYPACKET_DIM - m_y * 4);
        if block.0 >= limit_x && block.1 >= limit_y {
            break;
        }
        if block.0 < limit_x && block.1 < limit_y {
            real = (real.0.max(block.0), real.1.max(block.1));
        }
    }
    let size = ((real.0 + RAYPACKET_DIM * 4) & RAYPACKET_INVMASK, (real.1 + RAYPACKET_DIM * 4) & RAYPACKET_INVMASK);
    Some((size, ((window.0 - size.0) / 2, (window.1 - size.1) / 2)))
}
