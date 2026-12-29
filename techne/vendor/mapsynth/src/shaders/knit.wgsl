// Loops drawn through loops. The twin of src/knit.rs, line for line.
struct KnitTop { z: f32, d: f32, s: f32, r: f32, way: vec2f, col: i32, row: i32 };
struct KnitLayer { dome: f32, p: vec2f, turn: vec2f, way: i32, from_: i32, to_: i32, id: i32 };

fn knit_bend(k: i32) -> vec3f {
    let t = f32(k) / f32(KNIT_N) * 6.2831853;
    let z = cos(2.0 * t);
    return vec3f(t / 6.2831853 + KNIT_LEAN * sin(2.0 * t), 0.5 - 0.5 * KNIT_TALL * cos(t), -KNIT_DEEP * z * (1.5 - 0.5 * z * z) + 0.48 * cos(t));
}
fn knit_turned(k: i32, i: i32, j: i32) -> f32 {
    var up = true;
    if (k == 2) { up = false; }
    if (k == 3) { up = cloth_mod(i, 4) < 2; }
    if (k == 4) {
        let c = cloth_mod(i, i32(KNIT_PANEL));
        if (c < 10) { up = false; } else if (c != 14 && c != 15) { up = cloth_mod(i + j, 2) == 0; }
    }
    return select(-1.0, 1.0, up);
}
fn knit_isle(i: i32, j: i32) -> i32 {
    let r = cloth_mod(j, 28);
    let x = abs(cloth_mod(i, 12) - 6);
    if (r <= 10) {
        let y = abs(r - 5);
        let m = max(x, y);
        let n = min(x, y);
        if (m <= 5 && n >= 1 && m - n <= 2 && m + n > 2) { return 1; }
        return select(0, 2, x == 6 && y < 2);
    }
    if (r == 12 || r == 26) { return 2; }
    if (r == 14 || r == 24) { return select(0, 1, cloth_mod(i, 4) == 2); }
    if (r >= 16 && r <= 22) {
        let z = abs(cloth_mod(i, 6) - 3);
        let y = r - 17;
        if (y == z || y == z + 1) { return 1; }
        return select(0, 2, y == z + 2);
    }
    return 0;
}

fn knit_loops(c: Cloth, p: vec2f, turn: i32, from_: i32, to_: i32, seed: u32) -> KnitTop {
    let w = c.pitch.x;
    let h = c.pitch.y;
    let yarn = 0.5 * c.yarn.x;
    var best = KnitTop(-1.0, 0.0, 0.0, yarn, vec2f(0.0, 1.0), 0, 0);
    let i0 = i32(floor(p.x));
    let j0 = i32(floor(p.y));
    for (var dj = -1; dj <= 1; dj++) {
        let j = j0 + dj;
        for (var di = -1; di <= 1; di++) {
            let i = i0 + di;
            if (i < from_ || i >= to_) { continue; }
            let own = solid_hash(i, j, 911 + i32(seed));
            let slack = c.hand * (solid_unit(own) - 0.5);
            let twisted = c.hand * (solid_unit(cloth_rol(own, 21u)) - 0.5);
            let q = vec2f((p.x - f32(i)) * w, (p.y - f32(j) - 0.10 * c.hand * (solid_unit(cloth_rol(own, 11u)) - 0.5)) * h);
            let reach = 1.25 * yarn;
            if (q.x < -reach || q.x > w + reach) { continue; }
            let own_way = knit_turned(turn, i, j);
            let left_way = 0.5 * (own_way + knit_turned(turn, i - 1, j));
            let right_way = 0.5 * (own_way + knit_turned(turn, i + 1, j));
            var run = 0.0;
            var a = vec3f(0.0);
            var near = KnitTop(0.0, 9.0, 0.0, yarn, vec2f(0.0, 1.0), i, j);
            for (var k = 0; k <= KNIT_N; k++) {
                var b = knit_bend(k);
                let t = f32(k) / f32(KNIT_N);
                let e = solid_ss(0.0, 0.14, t) * solid_ss(0.0, 0.14, 1.0 - t);
                let way = mix(select(left_way, right_way, t > 0.5), own_way, e);
                b = vec3f((b.x + 0.10 * slack * sin(2.0 * t * 6.2831853)) * w, b.y * h, (b.z * way + 0.16 * twisted * sin(t * 6.2831853)) * 2.0 * yarn);
                if (k > 0) {
                    let g = b.xy - a.xy;
                    let l2 = dot(g, g);
                    let o = q - a.xy;
                    let f = clamp(dot(o, g) / l2, 0.0, 1.0);
                    let l = sqrt(l2);
                    let long = sqrt(l2 + (b.z - a.z) * (b.z - a.z));
                    let far_ = length(o - g * f);
                    let ph = (t - (1.0 - f) / f32(KNIT_N)) * 6.2831853;
                    let r = yarn * (1.0 + 0.20 * slack) * (0.90 + 0.22 * sin(ph) * sin(ph)) * (1.0 - 0.13 * cos(ph));
                    if (far_ / r < abs(near.d)) {
                        let left = select(1.0, -1.0, g.x * o.y - g.y * o.x > 0.0);
                        near = KnitTop(mix(a.z, b.z, f), left * far_ / r, run + f * long, r, g / l, i, j);
                    }
                    run += long;
                    if ((k + 2) % 4 == 0 || k == KNIT_N) {
                        if (abs(near.d) < 1.0) {
                            near.z += 0.80 * near.r * sqrt(1.0 - near.d * near.d);
                            if (near.z > best.z) { best = near; }
                        }
                        near.d = 9.0;
                    }
                }
                a = b;
            }
            if (best.col == i && best.row == j && best.z > -1.0) { best.s += f32(cloth_mod(i, 64)) * run; }
        }
    }
    return best;
}

fn knit_strand(c: Cloth, x: f32, v: f32, col: f32, k: f32) -> KnitLayer {
    let w = c.pitch.x;
    let h = c.pitch.y;
    let f = 3.14159265 * v / KNIT_CROSS;
    let sn = sin(f);
    let at = 5.0 + 1.5 * k * cos(f);
    let slope = -1.5 * k * sn * 3.14159265 / KNIT_CROSS * w / h;
    let l = sqrt(1.0 + slope * slope);
    let across = (col - at) / l;
    let e = across / 1.62;
    var dome = -1.0;
    if (abs(e) < 1.0) { dome = c.yarn.x * (1.15 * sqrt(1.0 - e * e) - 0.25 - k * sn * abs(sn)); }
    let whole = i32(floor(x / KNIT_PANEL));
    return KnitLayer(dome, vec2f(across + 1.5, v + (col - at) * w * slope / l / h), vec2f(slope, 1.0) / l, 1, 0, 3, 40 + 8 * whole + select(4, 0, k > 0.0));
}

fn knit_looped(c: Cloth, a: ClothSpot) -> ClothRaw {
    let y = c.yarn.x;
    let near = solid_keep(1.5 * c.pitch.y, a.px);
    let swell = solid_keep(6.0 * c.pitch.x, a.px);
    let s = f32(a.seed) * 0.713;
    let drift = 1.0 + 0.09 * c.hand * solid_noise(vec3f(a.uv.x * 7.0, a.uv.y * 60.0, s)) + 0.06 * c.hand * solid_noise(vec3f(a.uv.x * 30.0, a.uv.y * 30.0, s + 5.0));
    let odd = select(c.odd, 0.0, c.knit == 5);
    let mean = select(c.warp, c.warp * KNIT_SHARES.x + c.weft * KNIT_SHARES.y + c.fleck * KNIT_SHARES.z, c.knit == 5);
    let far_ = mix(mean, c.fleck, odd) * drift;
    let loose = solid_ss(0.40, 0.33, c.yarn.x / c.pitch.x);
    var out = ClothRaw(far_, 0.0, 0.78, 1.0 - 0.14 * loose, vec2f(0.0, 1.0), 0);
    let x = a.uv.x / c.pitch.x;
    let v = a.uv.y / c.pitch.y;
    var all = array<KnitLayer, 3>();
    var n = 1;
    let lo = -2147483647;
    let hi = 2147483647;
    all[0] = KnitLayer(0.0, vec2f(x, v), vec2f(0.0, 1.0), c.knit, lo, hi, 0);
    if (c.knit == 3) {
        let q = 1.57079633 * (x - 1.0);
        all[0].dome = 0.62 * y * cos(q);
        all[0].p.x = x - 0.21 * sin(q);
    }
    if (c.knit == 4) {
        let col = x - floor(x / KNIT_PANEL) * KNIT_PANEL;
        let moss = solid_ss(9.5, 10.5, col) * solid_ss(0.0, 0.8, KNIT_PANEL - col);
        let e = (col - 15.0) / 1.35;
        all[0].dome = y * (0.35 * moss + 0.35 * sqrt(max(1.0 - e * e, 0.0)));
        if (col >= 0.4 && col <= 9.6) {
            n = 3;
            all[1] = knit_strand(c, x, v, col, 1.0);
            all[2] = knit_strand(c, x, v, col, -1.0);
        }
    }
    var t = KnitTop(0.0, 0.0, 0.0, 0.5 * y, vec2f(0.0, 1.0), 0, 0);
    var l = all[0];
    var high = -1.0;
    for (var k = 0; k < n; k++) {
        let o = all[k];
        if (o.dome <= -0.9) { continue; }
        var m = KnitTop(0.0, 0.0, 0.0, 0.5 * y, vec2f(0.0, 1.0), 0, 0);
        if (near > 0.0) { m = knit_loops(c, o.p, o.way, o.from_, o.to_, a.seed); }
        let z = o.dome * swell + near * max(m.z, -0.55 * y);
        if (z > high) { high = z; t = m; l = o; }
    }
    var bed = 1.0;
    for (var k = 0; k < n; k++) { bed = min(bed, 1.0 - 0.45 * clamp((all[k].dome - l.dome) / (1.6 * y), 0.0, 1.0)); }
    if (c.knit == 3) { let q = 0.5 - 0.5 * l.dome / (0.62 * y); bed = 1.0 - 0.45 * q * q; }
    if (c.knit == 4 && n == 3 && l.id == 0) { bed *= 0.80; }
    out.open = mix(0.78, 0.78 * bed, swell);
    out.h = high;
    if (near <= 0.0) { return out; }
    if (t.z <= -1.0) {
        out.cover = 1.0 - loose * near;
        out.c = mix(far_, far_ * 0.8, near);
        out.open = mix(out.open, 0.22 * bed, near);
        return out;
    }
    var dye = c.warp;
    if (c.knit == 5) {
        let k = knit_isle(t.col, t.row);
        if (k == 1) { dye = c.weft; }
        if (k == 2) { dye = c.fleck; }
    }
    var own = c;
    own.odd = odd;
    let id = t.row * 97 + l.id;
    let yarn = cloth_spun(own, dye, t.d, t.s, t.r, 0.5 * y, id, a.seed, a.px);
    let deep = clamp(((KNIT_DEEP + 0.42) * y - t.z) / (1.75 * y), 0.0, 1.0);
    let d3 = abs(t.d * t.d * t.d);
    let open_ = (1.0 - 0.86 * pow(deep, 1.25)) * (1.0 - 0.40 * d3) * bed;
    let m = sqrt(1.0 + yarn.lean * yarn.lean);
    let way = vec2f(t.way.x - yarn.lean * t.way.y, t.way.y + yarn.lean * t.way.x) / m;
    out.along = vec2f(way.x * l.turn.y + way.y * l.turn.x, way.y * l.turn.y - way.x * l.turn.x);
    out.c = mix(far_, yarn.c * drift, near);
    out.h = high + near * yarn.h;
    out.cover = mix(out.cover, 1.0, near);
    out.open = mix(out.open, open_, near);
    out.thread = id;
    return out;
}
