//! Hand-made Swiss alpine valley scene (inspired by the Swiss reference
//! video â€” Interlaken, Caumasee, Gimmelwald, Zermatt): an irregular emerald
//! lake with a sandy shore, a river winding out of the lake, a narrow-gauge
//! railway loop with a station and parked train, a lakeside village of
//! chalets with a paved street and a funicular climbing the slope, a chateau
//! island, a pier and a paddle steamer, a waterfall on the massif, dense
//! spruce/birch forest and snow-capped peaks ringing the valley.
//!
//! The scene is a deterministic post-pass applied to chunk block data right
//! before the chunk is inserted into the game world (see `World::poll_worker`
//! and `World::generate_chunk`), so it works with both the Vanilla
//! (Soulshale) worldgen and the procedural fallback. Everything outside the
//! blend radius is left untouched and procedural.

use crate::world::{Block, SEA_LEVEL, World, WORLD_HEIGHT};
use std::collections::HashMap;

const TAU: f32 = std::f32::consts::TAU;
/// Approximate lake radius in blocks.
const R: f32 = 30.0;
/// Core radius fully replaced by the valley terrain.
const CORE: f32 = 118.0;
/// Outer blend radius back into the procedural/Vanilla terrain.
const BLEND: f32 = 150.0;
/// Terrain merge radius: between CORE and MERGE the valley height crossfades
/// smoothly into the surrounding continental (Europe) terrain so the scene
/// has no hard circular wall.
const MERGE: f32 = 196.0;
/// Region of influence (column rewrite + decor) around the lake center.
const REGION: i32 = 200;

#[derive(Clone)]
struct House {
    /// World position of the front-centre of the house.
    x: i32,
    z: i32,
    /// Cardinal unit vector the front faces (towards the lake/street).
    fx: i32,
    fz: i32,
    /// Footprint width (along the front) and depth.
    w: i32,
    d: i32,
    stories: i32,
    pad_y: i32,
    snow_roof: bool,
    /// 0 = chalet, 1 = townhouse, 2 = barn.
    style: u8,
}

/// A carved ground path (road / funicular) that the terrain shaping flattens
/// a band around and `apply` paves or lays track on.
#[derive(Clone)]
struct Path {
    /// Samples: (x, z, ground y).
    pts: Vec<[f32; 3]>,
    /// Half-width of the flattened band.
    width: f32,
    /// 0 = paved street, 1 = funicular track, 2 = lakeside promenade.
    kind: u8,
}

impl Path {
    fn xy(&self) -> Vec<[f32; 2]> {
        self.pts.iter().map(|p| [p[0], p[1]]).collect()
    }
    fn y_at(&self, seg: usize) -> f32 {
        self.pts[seg.min(self.pts.len() - 1)][2]
    }
}

#[derive(Clone)]
pub struct Pond {
    /// Lake center in world blocks.
    pub center: [i32; 2],
    /// Water surface height (topmost water block).
    pub wy: i32,
    /// Direction (radians) of the highest, snow-capped massif.
    ang_far: f32,
    /// River centerline points (x, z) from the lake outlet outward.
    river: Vec<[f32; 2]>,
    /// Railway loop samples (x, z, rail top block y).
    rail: Vec<[f32; 3]>,
    /// Funicular track samples (x, z, ground y).
    funi: Vec<[f32; 3]>,
    /// Waterfall samples (x, z, bed y) running down the massif.
    fall: Vec<[f32; 3]>,
    /// Carved paths (roads / promenade / funicular terrain).
    paths: Vec<Path>,
    /// Chalets (pads + fronts).
    houses: Vec<House>,
    /// Flattened building pads (x0, x1, z0, z1, pad_y, margin).
    pads: Vec<(i32, i32, i32, i32, i32, i32)>,
    /// Pre-built decor blocks grouped by chunk (trees, chalets, station, train,
    /// boat, fences, pier, castle) so pieces can span chunk borders seamlessly.
    decor: HashMap<(i32, i32), Vec<(i32, i32, i32, u8)>>,
}

/// Nudge a world coordinate so its in-chunk index falls in `lo..=hi`.
fn nudge(v: i32, lo: i32, hi: i32) -> i32 {
    let i = v & 15;
    if (lo..=hi).contains(&i) {
        v
    } else {
        (v & !15) + (lo + hi) / 2
    }
}

/// Deterministic 2D position hash.
fn hash2(x: i32, z: i32, seed: u64) -> u64 {
    let mut h = (x as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (z as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB2F)
        ^ seed;
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h
}

fn hashf(x: f32, z: f32, seed: u64) -> f32 {
    let xi = x.floor() as i32;
    let zi = z.floor() as i32;
    (hash2(xi, zi, seed) & 0xFFFFFF) as f32 / 0xFFFFFF as f32
}

/// Smooth 2D value noise in -1..1.
fn vnoise(x: f32, z: f32, seed: u64) -> f32 {
    let xi = x.floor();
    let zi = z.floor();
    let fx = x - xi;
    let fz = z - zi;
    let u = fx * fx * (3.0 - 2.0 * fx);
    let v = fz * fz * (3.0 - 2.0 * fz);
    let a = hashf(xi, zi, seed);
    let b = hashf(xi + 1.0, zi, seed);
    let c = hashf(xi, zi + 1.0, seed);
    let d = hashf(xi + 1.0, zi + 1.0, seed);
    ((a + (b - a) * u) + ((c + (d - c) * u) - (a + (b - a) * u)) * v) * 2.0 - 1.0
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Distance from (x, z) to a polyline, plus the segment tangent direction.
fn dist_polyline(px: f32, pz: f32, pts: &[[f32; 2]]) -> (f32, f32, usize) {
    let mut best = f32::MAX;
    let mut ang = 0.0f32;
    let mut bi = 0usize;
    for i in 0..pts.len().saturating_sub(1) {
        let a = pts[i];
        let b = pts[i + 1];
        let dx = b[0] - a[0];
        let dz = b[1] - a[1];
        let l2 = dx * dx + dz * dz;
        if l2 < 1e-6 {
            continue;
        }
        let t = (((px - a[0]) * dx + (pz - a[1]) * dz) / l2).clamp(0.0, 1.0);
        let cx = a[0] + dx * t;
        let cz = a[1] + dz * t;
        let d2 = (px - cx) * (px - cx) + (pz - cz) * (pz - cz);
        if d2 < best {
            best = d2;
            ang = dz.atan2(dx);
            bi = i;
        }
    }
    (best.sqrt(), ang, bi)
}

/// Irregular lake edge radius as a function of angle around the center.
fn lake_r(theta: f32) -> f32 {
    R + 4.5 * (theta * 3.0 + 1.0).sin()
        + 2.5 * (theta * 5.0 + 2.3).sin()
        + 1.6 * (theta * 7.0 + 0.5).sin()
}

/// Round a direction to the nearest cardinal unit vector.
fn cardinal(dx: f32, dz: f32) -> (i32, i32) {
    if dx.abs() >= dz.abs() {
        (if dx >= 0.0 { 1 } else { -1 }, 0)
    } else {
        (0, if dz >= 0.0 { 1 } else { -1 })
    }
}

impl Pond {
    /// Pick the best site near the spawn and design the scene. Returns
    /// `None` when no suitable site exists (the world stays procedural).
    pub fn design(world: &World, spawn: [f32; 3]) -> Option<Pond> {
        let sx = spawn[0].round() as i32;
        let sz = spawn[2].round() as i32;
        let mut best: Option<(i32, [i32; 2])> = None;
        let mut top: Vec<(i32, i32, i32, &'static str)> = Vec::new();
        let mut dx = -110;
        while dx <= 110 {
            let mut dz = -110;
            while dz <= 110 {
                let c = [sx + dx, sz + dz];
                let s = world.score_pond_site(c);
                if s > -400 {
                    let h = world.surface_height(c[0], c[1]);
                    let name = match Block::from_u8(world.get(c[0], h, c[1])) {
                        Block::Grass => "grass",
                        Block::Sand => "sand",
                        Block::Dirt => "dirt",
                        Block::Snow => "snow",
                        Block::Stone => "stone",
                        _ => "other",
                    };
                    top.push((s, c[0], c[1], name));
                }
                if best.as_ref().map_or(true, |(bs, _)| s > *bs) {
                    best = Some((s, c));
                }
                dz += 6;
            }
            dx += 6;
        }
        top.sort_unstable_by(|a, b| b.0.cmp(&a.0));
        if std::env::var("VOXEL_LOG").is_ok() {
            for &(s, x, z, n) in top.iter().take(8) {
                eprintln!("[pond] candidate score {} at ({}, {}) top={}", s, x, z, n);
            }
        }
        let (score, center) = best?;
        if score <= -400 {
            return None;
        }
        let h_c = world.surface_height(center[0], center[1]);
        let ring = world.ring_average(center, 45);
        let base = if ring == 0 { h_c } else { h_c.min(ring) };
        let wy = (base - 4).clamp(SEA_LEVEL + 2, SEA_LEVEL + 44);

        // Direction of the high snow massif: opposite the side the player came
        // from, so the initial shore view looks across the lake at the peaks.
        let dx0 = spawn[0] - center[0] as f32;
        let dz0 = spawn[2] - center[1] as f32;
        let back = if dx0.abs() + dz0.abs() < 1.0 {
            0.6
        } else {
            dz0.atan2(dx0)
        };
        let ang_far = back + std::f32::consts::PI;

        // River: winds out of the lake on a side roughly perpendicular to the
        // view axis so it crosses the valley floor.
        let ang_riv = ang_far + 1.15;
        let mut river: Vec<[f32; 2]> = Vec::new();
        let mut rr = 26.0f32;
        while rr <= 200.0 {
            let lr = lake_r(ang_riv + 0.5 * ((rr - 30.0) * 0.03).sin());
            if rr >= lr - 4.0 {
                let th = ang_riv
                    + 0.36 * ((rr - 30.0) * 0.055).sin()
                    + 0.16 * ((rr - 30.0) * 0.13 + 1.0).sin();
                river.push([
                    center[0] as f32 + th.cos() * rr,
                    center[1] as f32 + th.sin() * rr,
                ]);
            }
            rr += 3.0;
        }

        // Railway: a narrow-gauge loop around the lake on a gentle grade.
        let mut rail: Vec<[f32; 3]> = Vec::new();
        let n = 600;
        for i in 0..n {
            let th = i as f32 / n as f32 * TAU;
            let rad = 50.0
                + 4.0 * (th * 2.0 + 0.7).sin()
                + 2.0 * (th * 5.0 + 0.2).sin();
            let x = center[0] as f32 + th.cos() * rad;
            let z = center[1] as f32 + th.sin() * rad;
            let base_h = wy as f32
                + 5.0
                + 0.0042 * (rad - R).max(0.0).powi(2)
                + 1.2 * vnoise(x * 0.06, z * 0.06, 0x51A7);
            let y = base_h.round();
            rail.push([x, z, y]);
        }

        // Waterfall: a cascade on the far massif face feeding the lake.
        let mut fall: Vec<[f32; 3]> = Vec::new();
        let fall_ang = ang_far + 0.62;
        for k in 0..24 {
            let t = k as f32 / 23.0;
            let rad = 108.0 - t * 46.0;
            let a = fall_ang + 0.10 * (t * 5.0).sin();
            let x = center[0] as f32 + a.cos() * rad;
            let z = center[1] as f32 + a.sin() * rad;
            fall.push([x, z, 0.0]);
        }

        let mut pond = Pond {
            center,
            wy,
            ang_far,
            river,
            rail,
            funi: Vec::new(),
            fall: Vec::new(),
            paths: Vec::new(),
            houses: Vec::new(),
            pads: Vec::new(),
            decor: HashMap::new(),
        };

        // Waterfall bed heights from the (path-free) valley profile.
        for k in 0..fall.len() {
            let x = fall[k][0];
            let z = fall[k][1];
            fall[k][2] = pond.valley_h_base(x, z).floor();
        }
        pond.fall = fall;

        // Village street: from a dock on the far shore up through the
        // hillside village to the upper terrace. Heights follow the slope.
        let street_ang = ang_far - 0.18;
        let mut street_pts: Vec<[f32; 3]> = Vec::new();
        let mut sr = 36.0f32;
        let mut prev_y = wy as f32 + 2.0;
        let mut k = 0;
        while sr <= 104.0 {
            let th = street_ang
                + 0.42 * ((sr - 36.0) * 0.035).sin()
                + 0.12 * ((sr - 36.0) * 0.11 + 0.6).sin();
            let x = center[0] as f32 + th.cos() * sr;
            let z = center[1] as f32 + th.sin() * sr;
            let base_y = pond.valley_h_base(x, z);
            // Gentle grade: follow the terrain but limit step height.
            let y = if k == 0 {
                base_y.max(wy as f32 + 2.0)
            } else {
                base_y.clamp(prev_y - 1.5, prev_y + 1.8)
            };
            prev_y = y;
            street_pts.push([x, z, y]);
            sr += 2.0;
            k += 1;
        }
        pond.paths.push(Path {
            pts: street_pts,
            width: 2.2,
            kind: 0,
        });

        // Lakeside promenade along the village shore (connects the dock, the
        // railway station side and the street foot).
        let mut prom: Vec<[f32; 3]> = Vec::new();
        for k in 0..40 {
            let th = ang_far - 0.85 + k as f32 / 39.0 * 1.15;
            let rad = lake_r(th) + 2.6;
            let x = center[0] as f32 + th.cos() * rad;
            let z = center[1] as f32 + th.sin() * rad;
            let y = (wy as f32 + 2.0).max(pond.valley_h_base(x, z));
            prom.push([x, z, y]);
        }
        let prom_end = *prom.last().unwrap();
        // Link the promenade's inland end to the foot of the street.
        let street0 = pond.paths[0].pts[0];
        if (prom_end[0] - street0[0]).abs() + (prom_end[1] - street0[1]).abs() > 4.0 {
            for t in 1..=6 {
                let f = t as f32 / 6.0;
                prom.push([
                    prom_end[0] + (street0[0] - prom_end[0]) * f,
                    prom_end[1] + (street0[1] - prom_end[1]) * f,
                    prom_end[2] + (street0[2] - prom_end[2]) * f,
                ]);
            }
        }
        pond.paths.push(Path {
            pts: prom,
            width: 2.0,
            kind: 2,
        });

        // Funicular climbing the slope from the village up the massif.
        let funi_ang = ang_far + 0.82;
        let mut funi_pts: Vec<[f32; 3]> = Vec::new();
        let mut fr = 56.0f32;
        let mut prev_y = pond.valley_h_base(
            center[0] as f32 + funi_ang.cos() * fr,
            center[1] as f32 + funi_ang.sin() * fr,
        );
        while fr <= 116.0 {
            let th = funi_ang + 0.30 * ((fr - 56.0) * 0.045).sin();
            let x = center[0] as f32 + th.cos() * fr;
            let z = center[1] as f32 + th.sin() * fr;
            let base_y = pond.valley_h_base(x, z);
            let y = if funi_pts.is_empty() {
                base_y
            } else {
                base_y.clamp(prev_y - 0.5, prev_y + 1.6)
            };
            prev_y = y;
            funi_pts.push([x, z, y]);
            fr += 2.5;
        }
        pond.funi = funi_pts.clone();
        pond.paths.push(Path {
            pts: funi_pts,
            width: 1.8,
            kind: 1,
        });

        // Bridge over the river where the railway crosses it.
        let riv_ang = ang_riv;

        // ---- Houses ------------------------------------------------------
        // Dense lakefront village on the far shore + terraced upper hamlet +
        // a few chalets on the near and side shores.
        let mut houses: Vec<House> = Vec::new();
        let mut try_house = |pond: &Pond,
                             houses: &mut Vec<House>,
                             ang: f32,
                             rad: f32,
                             w: i32,
                             d: i32,
                             stories: i32,
                             style: u8,
                             snow: bool,
                             front_to_center: bool| {
            let x = center[0] + (ang.cos() * rad).round() as i32;
            let z = center[1] + (ang.sin() * rad).round() as i32;
            // Keep clear of the rail, river, waterfall, paths and other houses.
            if pond.near_rail(x as f32, z as f32, 4.5) {
                return;
            }
            if pond.river_dist(x as f32, z as f32).0 < 7.0 {
                return;
            }
            if dist_polyline(
                x as f32,
                z as f32,
                &pond.fall.iter().map(|p| [p[0], p[1]]).collect::<Vec<_>>(),
            )
            .0 < 6.0
            {
                return;
            }
            for p in &pond.paths {
                if dist_polyline(x as f32, z as f32, &p.xy()).0 < (p.width + 3.0).max(4.5) {
                    return;
                }
            }
            for h in houses.iter() {
                if (x - h.x).abs() <= (w + h.w) / 2 + 3 && (z - h.z).abs() <= (d + h.d) / 2 + 3 {
                    return;
                }
            }
            let (dxc, dzc) = if front_to_center {
                (center[0] as f32 - x as f32, center[1] as f32 - z as f32)
            } else {
                (x as f32 - center[0] as f32, z as f32 - center[1] as f32)
            };
            let (fx, fz) = cardinal(dxc, dzc);
            // Front-centre sits half a depth back from the pad centre.
            let pad_y = pond.valley_h(x as f32, z as f32).round() as i32;
            if pad_y <= wy + 1 {
                return;
            }
            let cx = x + fx * (d / 2);
            let cz = z + fz * (d / 2);
            houses.push(House {
                x: cx,
                z: cz,
                fx,
                fz,
                w,
                d,
                stories,
                pad_y,
                snow_roof: snow,
                style,
            });
        };

        // Lakefront terrace: a row of townhouses/chalets facing the lake.
        for k in 0..9 {
            let a = ang_far - 0.55 + k as f32 * 0.14;
            let rad = 40.0 + (k % 2) as f32 * 3.0;
            try_house(&pond, &mut houses, a, rad, 7, 8, 2, 1, k % 3 == 0, true);
        }
        // Mid-hillside hamlet.
        for k in 0..9 {
            let a = ang_far - 0.78 + k as f32 * 0.19;
            let rad = 57.0 + ((k * 5) % 3) as f32 * 4.0;
            try_house(&pond, &mut houses, a, rad, 5 + (k % 2) * 2, 7, 1 + (k % 2), 0, k % 2 == 0, true);
        }
        // Upper terrace near the top of the street.
        for k in 0..5 {
            let a = ang_far - 0.62 + k as f32 * 0.28;
            let rad = 78.0 + ((k * 3) % 2) as f32 * 5.0;
            try_house(&pond, &mut houses, a, rad, 5, 7, 1, 0, true, true);
        }
        // Near-shore buildings (behind the spawn) and the flanks.
        for &(off, rad, w, d, st, sty) in &[
            (2.75f32, 42.0f32, 7i32, 9i32, 2i32, 1u8),
            (2.55, 54.0, 5, 7, 1, 0),
            (2.95, 58.0, 7, 8, 2, 0),
            (1.75, 42.0, 5, 7, 1, 0),
            (1.62, 58.0, 7, 7, 2, 0),
            (4.05, 46.0, 7, 8, 1, 2),
            (4.25, 62.0, 5, 7, 1, 0),
        ] {
            try_house(&pond, &mut houses, ang_far + off, rad, w, d, st, sty, off > 2.0, true);
        }
        // Barns on the outer fringe.
        for k in 0..4 {
            let a = ang_far + 0.9 + k as f32 * 0.5;
            try_house(&pond, &mut houses, a, 76.0 + (k % 2) as f32 * 6.0, 7, 9, 1, 2, false, true);
        }

        // Building pads (flatten ground under and around each house).
        for h in &houses {
            // Footprint spans from front-centre backward by `d` and sideways
            // by `w`.
            let rx = -h.fz;
            let rz = h.fx;
            let hw = h.w / 2;
            let mut minx = i32::MAX;
            let mut maxx = i32::MIN;
            let mut minz = i32::MAX;
            let mut maxz = i32::MIN;
            for (v, u) in [(-2, -hw - 2), (-2, hw + 2), (h.d + 2, -hw - 2), (h.d + 2, hw + 2)] {
                let bx = h.x + h.fx * v + rx * u;
                let bz = h.z + h.fz * v + rz * u;
                minx = minx.min(bx);
                maxx = maxx.max(bx);
                minz = minz.min(bz);
                maxz = maxz.max(bz);
            }
            pond.pads.push((minx, maxx, minz, maxz, h.pad_y, 3));
        }

        // Trees: dense spruce forest on the valley slopes, birch groves near
        // the shore, none on the rail/river/paths/houses.
        let mut trees: Vec<(i32, i32, i32, i32, u8)> = Vec::new(); // x,z,trunk,g,kind (0 spruce,1 birch,2 oak)
        let mut tr = 34.0f32;
        while tr < 146.0 {
            let count = ((tr * 1.25) as i32).max(14);
            for i in 0..count {
                let th = i as f32 / count as f32 * TAU + hashf(tr, i as f32, 0xA1) * 0.2;
                let rad = tr + (hashf(tr * 0.7, i as f32, 0xB2) - 0.5) * 10.0;
                if rad < lake_r(th) + 4.0 {
                    continue;
                }
                let tx = nudge(center[0] + (th.cos() * rad).round() as i32, 2, 13);
                let tz = nudge(center[1] + (th.sin() * rad).round() as i32, 2, 13);
                if pond.near_rail(tx as f32, tz as f32, 4.0) {
                    continue;
                }
                if pond.river_dist(tx as f32, tz as f32).0 < 7.0 {
                    continue;
                }
                if dist_polyline(
                    tx as f32,
                    tz as f32,
                    &pond.fall.iter().map(|p| [p[0], p[1]]).collect::<Vec<_>>(),
                )
                .0 < 6.0
                {
                    continue;
                }
                if pond.paths.iter().any(|p| dist_polyline(tx as f32, tz as f32, &p.xy()).0 < p.width + 2.5) {
                    continue;
                }
                if pond.pads.iter().any(|&(x0, x1, z0, z1, _, m)| {
                    tx >= x0 - m && tx <= x1 + m && tz >= z0 - m && tz <= z1 + m
                }) {
                    continue;
                }
                let h = pond.valley_h(tx as f32, tz as f32);
                if h < wy as f32 + 2.5 || h > wy as f32 + 48.0 {
                    continue;
                }
                // Keep the spawn shore view open behind the camera.
                let sa = ang_far + std::f32::consts::PI;
                let spx = center[0] as f32 + sa.cos() * 36.0;
                let spz = center[1] as f32 + sa.sin() * 36.0;
                if (tx as f32 - spx).powi(2) + (tz as f32 - spz).powi(2) < 8.0 * 8.0 {
                    continue;
                }
                let density = hash2(tx, tz, 0xC0FFEE) % 100;
                // Dense conifer belt on the mid/upper slopes like Caumasee.
                let keep = if rad < 44.0 {
                    30
                } else if rad < 64.0 {
                    46
                } else if rad < 100.0 {
                    72
                } else {
                    60
                };
                if density > keep {
                    continue;
                }
                let kind = if rad < 46.0 && hash2(tx, tz, 0xB1) % 100 < 30 {
                    1
                } else if rad < 56.0 && hash2(tx, tz, 0xB2) % 100 < 12 {
                    2
                } else {
                    0
                };
                let trunk = 5 + (hash2(tx, tz, 0xD00D) % 4) as i32;
                trees.push((tx, tz, trunk, h.round() as i32, kind));
            }
            tr += 7.0;
        }
        eprintln!(
            "[pond] valley: {} trees, {} river pts, {} rail pts, {} houses, {} paths",
            trees.len(),
            pond.river.len(),
            pond.rail.len(),
            houses.len(),
            pond.paths.len()
        );

        // Build all decor blocks into per-chunk lists.
        for &(tx, tz, trunk, g, kind) in &trees {
            match kind {
                1 => pond.push_birch(tx, tz, g, trunk),
                2 => pond.push_oak(tx, tz, g, trunk),
                _ => pond.push_tree(tx, tz, g, trunk),
            }
        }
        for h in &houses {
            pond.push_house(h);
        }
        pond.houses = houses;
        let station_ang = ang_far - 0.90;
        pond.build_station(station_ang);
        pond.build_train(station_ang);
        pond.build_fences();
        pond.build_rail_track();
        pond.build_bridge(riv_ang);
        pond.build_pier();
        pond.build_boat();
        pond.build_island_chateau();
        pond.build_street_decor();
        pond.build_funicular();
        pond.build_waterfall();
        let _ = station_ang;

        Some(pond)
    }

    /// Radius of the lake edge at angle `theta` around the center.
    pub fn lake_r(&self, theta: f32) -> f32 {
        lake_r(theta)
    }

    /// Terrain height (in blocks, before rounding) of the valley scene at
    /// (x, z), or `None` outside the blend radius. Used by the far LOD terrain
    /// and the minimap so they show the lake, river and mountains.
    pub fn far_info(&self, x: f32, z: f32) -> Option<f32> {
        let dx = x - self.center[0] as f32;
        let dz = z - self.center[1] as f32;
        let r = (dx * dx + dz * dz).sqrt();
        if r >= MERGE {
            return None;
        }
        let wt = (1.0 - smooth(CORE, MERGE, r)).clamp(0.0, 1.0);
        let vh = self.valley_h(x, z);
        if wt >= 1.0 {
            return Some(vh);
        }
        let eh = crate::europe::height(x, z);
        Some(eh + (vh - eh) * wt)
    }

    fn push_block(&mut self, x: i32, y: i32, z: i32, b: Block) {
        if y < 1 || y >= WORLD_HEIGHT as i32 {
            return;
        }
        let r = ((x - self.center[0]).pow(2) + (z - self.center[1]).pow(2)) as f32;
        if r > BLEND * BLEND {
            return;
        }
        self.decor
            .entry((x >> 4, z >> 4))
            .or_default()
            .push((x, y, z, b as u8));
    }

    /// Same as push_block but only if the target cell is currently air (used
    /// for details like leaves/flowers that should not overwrite walls).
    fn push_if_air(&mut self, x: i32, y: i32, z: i32, b: Block) {
        self.decor
            .entry((x >> 4, z >> 4))
            .or_default()
            .push((x, y, z, b as u8));
    }

    fn push_tree(&mut self, tx: i32, tz: i32, g: i32, trunk: i32) {
        let t = g + trunk;
        for y in g + 1..=t {
            self.push_block(tx, y, tz, Block::SpruceWood);
        }
        let base = hash2(tx, tz, 0x7EE5) % 3;
        for (k, r) in [0i32, 1, 2, 2, 2, 3, 2, 1, 1, 0].iter().enumerate() {
            let y = t + 1 - k as i32;
            if k > 2 && y <= g + 1 {
                break;
            }
            let rad = *r;
            for dx in -rad..=rad {
                for dz in -rad..=rad {
                    if dx == 0 && dz == 0 && k <= 2 {
                        continue;
                    }
                    if dx.abs() == rad && dz.abs() == rad && rad >= 2 && base == 0 {
                        continue;
                    }
                    let bh = hash2(tx + dx, tz + dz, 0x1EAF + y as u64);
                    if rad == 0 && bh % 5 == 0 {
                        continue;
                    }
                    if rad >= 2 && bh % 11 == 0 {
                        continue;
                    }
                    self.push_block(tx + dx, y, tz + dz, Block::SpruceLeaves);
                }
            }
        }
        self.push_block(tx, t + 3, tz, Block::SpruceLeaves);
    }

    fn push_birch(&mut self, tx: i32, tz: i32, g: i32, trunk: i32) {
        let t = g + trunk;
        for y in g + 1..=t {
            self.push_block(tx, y, tz, Block::BirchWood);
        }
        for k in 0..=2i32 {
            let r: i32 = if k == 2 { 1 } else { 2 };
            let y = t + 1 - k;
            for dx in -r..=r {
                for dz in -r..=r {
                    if dx == 0 && dz == 0 && k < 2 {
                        continue;
                    }
                    if dx.abs() == r && dz.abs() == r && hash2(tx + dx, tz + dz, 0xB17) % 3 == 0 {
                        continue;
                    }
                    self.push_block(tx + dx, y, tz + dz, Block::BirchLeaves);
                }
            }
        }
        self.push_block(tx, g + 2, tz, Block::BirchLeaves);
    }

    fn push_oak(&mut self, tx: i32, tz: i32, g: i32, trunk: i32) {
        let t = g + trunk;
        for y in g + 1..=t {
            self.push_block(tx, y, tz, Block::Wood);
        }
        for k in 0..=2i32 {
            let r: i32 = if k == 2 { 1 } else { 2 };
            let y = t + 1 - k;
            for dx in -r..=r {
                for dz in -r..=r {
                    if dx == 0 && dz == 0 && k < 2 {
                        continue;
                    }
                    if dx.abs() == r && dz.abs() == r && hash2(tx + dx, tz + dz, 0x0A7) % 3 == 0 {
                        continue;
                    }
                    self.push_block(tx + dx, y, tz + dz, Block::Leaves);
                }
            }
        }
    }

    /// Generic chalet/townhouse/barn builder oriented by its front vector.
    fn push_house(&mut self, h: &House) {
        let g = h.pad_y;
        let fx = h.fx;
        let fz = h.fz;
        let rx = -fz;
        let rz = fx;
        let w = h.w;
        let d = h.d;
        let hw = w / 2;
        let at = |u: i32, v: i32| -> (i32, i32) {
            (h.x + fx * v + rx * u, h.z + fz * v + rz * u)
        };
        // Footprint helper: u in -hw..=hw, v in 0..d-1.
        let ground_wall = match h.style {
            1 => Block::StoneBricks,
            2 => Block::SpruceWood,
            _ => Block::Cobblestone,
        };
        let upper_wall = match h.style {
            1 => Block::Planks,
            2 => Block::SpruceWood,
            _ => Block::Planks,
        };
        let wall_h = 3 * h.stories;
        // Foundation and walls.
        for u in -hw..=hw {
            for v in 0..d {
                let (x, z) = at(u, v);
                for y in g - 4..=g {
                    self.push_block(x, y, z, Block::Cobblestone);
                }
                let edge = u == -hw || u == hw || v == 0 || v == d - 1;
                if edge {
                    for y in g + 1..=g + wall_h {
                        let story = (y - g - 1) / 3;
                        let b = if story == 0 { ground_wall } else { upper_wall };
                        // Corner posts of dark wood.
                        let corner = (u == -hw || u == hw) && (v == 0 || v == d - 1);
                        self.push_block(x, y, z, if corner { Block::SpruceWood } else { b });
                    }
                }
            }
        }
        // Clear interior.
        for u in -hw + 1..hw {
            for v in 1..d - 1 {
                let (x, z) = at(u, v);
                for y in g + 1..=g + wall_h {
                    self.push_block(x, y, z, Block::Air);
                }
            }
        }
        let glass_rows: &[i32] = &[2, 5, 8];
        for &row in glass_rows {
            if row > wall_h {
                continue;
            }
            // Front windows (two, leaving the centre door on the ground floor).
            for &u in &[-hw + 2, hw - 2] {
                if u.abs() >= hw - 1 {
                    continue;
                }
                let (x, z) = at(u, 0);
                if row == 2 && u == 0 {
                    continue;
                }
                self.push_block(x, g + row, z, Block::Glass);
                // Flower box under the upper windows.
                if row > 2 && h.style != 2 {
                    let (bx, bz) = at(u, -1);
                    let f = if (u + row) % 2 == 0 { Block::Poppy } else { Block::RedTulip };
                    self.push_block(bx, g + row - 1, bz, f);
                }
            }
            // Side windows.
            for &v in &[2, d - 3] {
                let (x, z) = at(-hw, v);
                self.push_block(x, g + row, z, Block::Glass);
                let (x, z) = at(hw, v);
                self.push_block(x, g + row, z, Block::Glass);
            }
            // Back windows.
            for &u in &[-hw / 2, hw / 2] {
                let (x, z) = at(u, d - 1);
                self.push_block(x, g + row, z, Block::Glass);
            }
        }
        // Door (front centre, 1x2).
        {
            let (x, z) = at(0, 0);
            self.push_block(x, g + 1, z, Block::Air);
            self.push_block(x, g + 2, z, Block::Air);
            let (x, z) = at(0, 1);
            self.push_block(x, g + 1, z, Block::Air);
        }
        // Furniture inside.
        let (fx1, fz1) = at(-hw + 1, 2);
        self.push_block(fx1, g + 1, fz1, Block::Bookshelf);
        let (fx2, fz2) = at(hw - 1, 2);
        self.push_block(fx2, g + 1, fz2, if h.style == 2 { Block::Hay } else { Block::Pumpkin });
        let (fx3, fz3) = at(hw - 1, d - 3);
        self.push_block(fx3, g + 1, fz3, Block::Hay);

        // Balcony on the first upper floor of chalets/townhouses.
        if h.stories >= 2 && h.style != 2 {
            let by = g + 4;
            for u in -hw..=hw {
                let (x, z) = at(u, -1);
                self.push_block(x, by, z, Block::Planks);
                // Railing.
                self.push_block(x, by + 1, z, Block::SpruceWood);
                if (u + hw) % 2 == 0 {
                    self.push_block(x, by + 2, z, Block::SpruceWood);
                }
                if u == -hw || u == hw {
                    let (x2, z2) = at(u, -2);
                    self.push_block(x2, by, z2, Block::Planks);
                    self.push_block(x2, by + 1, z2, Block::SpruceWood);
                    self.push_block(x2, by + 2, z2, Block::SpruceWood);
                }
            }
        }

        // Gabled roof: ridge runs along the depth (v axis).
        let rb = g + wall_h + 1;
        let half = hw;
        // Gable end walls (planks) under the roof at front and back.
        for v in [0, d - 1] {
            for u in -hw + 1..hw {
                let level = half - u.abs();
                for y in rb..=rb + level - 1 {
                    let (x, z) = at(u, v);
                    self.push_block(x, y, z, upper_wall);
                }
            }
        }
        for u in -hw..=hw {
            let level = half - u.abs();
            for v in -1..=d {
                let (x, z) = at(u, v);
                self.push_block(x, rb + level, z, Block::SpruceWood);
                if h.snow_roof {
                    self.push_block(x, rb + level + 1, z, Block::Snow);
                }
            }
        }
        // Chimney.
        let cu = if half > 1 { half - 1 } else { 0 };
        let (cx, cz) = at(cu, 1);
        for y in rb..=rb + half + 2 {
            self.push_block(cx, y, cz, Block::Stone);
        }
        self.push_block(cx, rb + half + 3, cz, Block::Hay);
        // Gable lantern.
        let (lx, lz) = at(0, d / 2);
        self.push_block(lx, rb + half + 2, lz, Block::SpruceWood);
        if h.snow_roof {
            self.push_block(lx, rb + half + 3, lz, Block::Snow);
        }
    }

    /// Station building beside the rail at angle `ang` plus a stone platform.
    fn build_station(&mut self, ang: f32) {
        let rad = 50.0 + 4.0 * (ang * 2.0 + 0.7).sin() + 2.0 * (ang * 5.0 + 0.2).sin();
        let cx = (self.center[0] as f32 + ang.cos() * rad).round() as i32;
        let cz = (self.center[1] as f32 + ang.sin() * rad).round() as i32;
        let ry = self.rail_info(cx as f32, cz as f32).1 as i32 + 3;
        let ox = (ang.cos()).round() as i32;
        let oz = (ang.sin()).round() as i32;
        let tx = -(ang.sin()).round() as i32;
        let tz = (ang.cos()).round() as i32;
        // Platform: 13 x 5 blocks on the outer (hill) side of the track.
        for s in -6..=6 {
            for w in 2..=6 {
                let x = cx + ox * w + tx * s;
                let z = cz + oz * w + tz * s;
                for y in ry - 3..=ry {
                    self.push_block(x, y, z, Block::StoneBricks);
                }
            }
        }
        // Canopy over the platform.
        for s in -5..=5 {
            for w in 4..=6 {
                self.push_block(cx + ox * w + tx * s, ry + 4, cz + oz * w + tz * s, Block::SpruceWood);
            }
        }
        for (s, w) in [(-5, 4), (5, 4), (-5, 6), (5, 6)] {
            let x = cx + ox * w + tx * s;
            let z = cz + oz * w + tz * s;
            for y in ry + 1..=ry + 3 {
                self.push_block(x, y, z, Block::SpruceWood);
            }
        }
        // Station house behind the platform.
        let bx = cx + ox * 10;
        let bz = cz + oz * 10;
        let bg = ry + 1;
        for s in -4..=4 {
            for w in -4..=4 {
                let x = bx + tx * s + ox * w;
                let z = bz + tz * s + oz * w;
                for y in bg - 5..=bg {
                    self.push_block(x, y, z, Block::Cobblestone);
                }
                let edge = w == -4 || w == 4 || s == -4 || s == 4;
                if edge {
                    for y in bg + 1..=bg + 4 {
                        let b = if y <= bg + 2 { Block::StoneBricks } else { Block::Planks };
                        self.push_block(x, y, z, b);
                    }
                    // Windows.
                    if (s == -2 || s == 2) && w == -4 {
                        let b1 = bg + 2;
                        self.push_block(x, b1, z, Block::Glass);
                    }
                }
            }
        }
        // Door on the platform side.
        self.push_block(bx - ox * 4, bg + 1, bz - oz * 4, Block::Air);
        self.push_block(bx - ox * 4, bg + 2, bz - oz * 4, Block::Air);
        // Roof.
        for s in -5..=5 {
            for w in -5..=5 {
                let x = bx + tx * s + ox * w;
                let z = bz + tz * s + oz * w;
                let edge = s.abs() == 5 || w.abs() == 5;
                self.push_block(x, bg + 5, z, Block::Bricks);
                if edge || s.abs() < 4 {
                    self.push_block(x, bg + 6, z, Block::Snow);
                }
            }
        }
        // Clock tower at the front-right corner.
        for y in bg + 1..=bg + 12 {
            for s in [-4, -3] {
                for w in [-4, -3] {
                    let x = bx + tx * s + ox * w;
                    let z = bz + tz * s + oz * w;
                    let b = match y {
                        y if y == bg + 8 => Block::Glass,
                        y if y == bg + 9 => Block::Glass,
                        _ => Block::StoneBricks,
                    };
                    self.push_block(x, y, z, b);
                }
            }
        }
        for y in bg + 13..=bg + 15 {
            for s in -4..=-3 {
                for w in -4..=-3 {
                    let x = bx + tx * s + ox * w;
                    let z = bz + tz * s + oz * w;
                    if y == bg + 15 {
                        self.push_block(x, y, z, Block::Snow);
                    } else {
                        self.push_block(x, y, z, Block::Bricks);
                    }
                }
            }
        }
        // Platform lamps and benches.
        for s in [-6, -2, 2, 6] {
            let x = cx + ox * 6 + tx * s;
            let z = cz + oz * 6 + tz * s;
            self.push_block(x, ry + 1, z, Block::SpruceWood);
            self.push_block(x, ry + 2, z, Block::SpruceWood);
            self.push_block(x, ry + 3, z, Block::Hay);
            let bx = cx + ox * 3 + tx * (s + 1);
            let bz = cz + oz * 3 + tz * (s + 1);
            self.push_block(bx, ry + 1, bz, Block::Planks);
        }
    }

    /// Park a small steam train on the track just past the station.
    fn build_train(&mut self, ang: f32) {
        let n = self.rail.len();
        let i0 = ((ang / TAU) * n as f32) as i32;
        let len = 44i32;
        for k in 0..len {
            let idx = ((i0 + k + n as i32) % n as i32) as f32;
            let p = self.rail[idx as usize];
            let q = self.rail[((idx as usize) + 2) % n];
            let along_x = q[0] - p[0];
            let along_z = q[1] - p[1];
            let l2 = (along_x * along_x + along_z * along_z).sqrt().max(1e-4);
            let (ax, az) = (along_x / l2, along_z / l2);
            let (px, pz) = (-az, ax);
            let y = p[2].round() as i32;
            let cx = p[0].round() as i32;
            let cz = p[1].round() as i32;
            // Locomotive (0..=11), tender (12..=16), gangways, two coaches.
            let coach = (17..=29).contains(&k) || (31..=43).contains(&k);
            let w = if k <= 16 { 1i32 } else { 2 };
            let height = if k <= 11 { 4 } else { 4 };
            let body = match k {
                0..=11 => Block::Stone,
                12..=16 => Block::Hay,
                _ => Block::SpruceWood,
            };
            let roof = match k {
                0..=11 => Block::Deepslate,
                12..=16 => Block::SpruceWood,
                _ => Block::Planks,
            };
            for wu in -w..=w {
                for h in 0..height {
                    let bx = cx + (px * wu as f32).round() as i32;
                    let bz = cz + (pz * wu as f32).round() as i32;
                    let by = y + 3 + h;
                    let b = if h == height - 1 {
                        roof
                    } else if coach && h == 2 && (wu == -w || wu == w) && k % 3 != 0 {
                        Block::Glass
                    } else if h == 0 && wu != 0 {
                        Block::Deepslate
                    } else {
                        body
                    };
                    self.push_block(bx, by, bz, b);
                }
            }
            // Chimney and cab on the locomotive.
            if (2..=3).contains(&k) {
                self.push_block(cx, y + 3 + height, cz, Block::Deepslate);
                self.push_block(cx, y + 3 + height + 1, cz, Block::Hay);
            }
            if (8..=10).contains(&k) {
                for wu in -1..=1 {
                    let bx = cx + (px * wu as f32).round() as i32;
                    let bz = cz + (pz * wu as f32).round() as i32;
                    self.push_block(bx, y + 3 + height, bz, Block::Glass);
                    self.push_block(bx, y + 3 + height + 1, bz, Block::SpruceWood);
                }
            }
            // Headlamp.
            if k == 0 {
                self.push_block(cx, y + 7, cz, Block::Hay);
            }
        }
    }

    /// Wooden post-and-rail fence along both sides of the track.
    fn build_fences(&mut self) {
        let n = self.rail.len();
        let station_ang = self.ang_far - 0.90;
        let mut prev: [Option<(i32, i32, i32)>; 2] = [None, None];
        let mut k = 0usize;
        while k < n {
            let p = self.rail[k];
            let q = self.rail[(k + 2) % n];
            let ax = q[0] - p[0];
            let az = q[1] - p[1];
            let l2 = (ax * ax + az * az).sqrt().max(1e-4);
            let (px, pz) = (-az / l2, ax / l2);
            let ang = (p[1] - self.center[1] as f32).atan2(p[0] - self.center[0] as f32);
            let mut da = (ang - station_ang).abs();
            if da > std::f32::consts::PI {
                da = TAU - da;
            }
            let skip_station = da < 0.22;
            for s in 0..2 {
                let sign = if s == 0 { 1.0f32 } else { -1.0f32 };
                let x = (p[0] + px * sign * 4.2).round() as i32;
                let z = (p[1] + pz * sign * 4.2).round() as i32;
                let g = self.valley_h(x as f32, z as f32).round() as i32;
                if g <= self.wy || skip_station || self.river_dist(x as f32, z as f32).0 < 7.0 {
                    prev[s] = None;
                    continue;
                }
                self.push_block(x, g + 1, z, Block::SpruceWood);
                self.push_block(x, g + 2, z, Block::SpruceWood);
                if let Some((x0, z0, y0)) = prev[s] {
                    let steps = (x - x0).abs().max((z - z0).abs());
                    if steps > 0 && steps < 14 {
                        let ry = y0.min(g) + 2;
                        for t in 1..steps {
                            let fx = x0 + (x - x0) * t / steps;
                            let fz = z0 + (z - z0) * t / steps;
                            self.push_block(fx, ry, fz, Block::Planks);
                        }
                    }
                }
                prev[s] = Some((x, z, g));
            }
            k += 5;
        }
    }

    /// Stone viaduct where the railway crosses the river.
    fn build_bridge(&mut self, _riv_ang: f32) {
        let n = self.rail.len();
        for k in 0..n {
            let p = self.rail[k];
            let (rd, _, _) = self.river_dist(p[0], p[1]);
            if rd > 11.0 {
                continue;
            }
            let q = self.rail[(k + 2) % n];
            let ax = q[0] - p[0];
            let az = q[1] - p[1];
            let l2 = (ax * ax + az * az).sqrt().max(1e-4);
            let (px, pz) = (-az / l2, ax / l2);
            let y = p[2].round() as i32;
            let cx = p[0].round() as i32;
            let cz = p[1].round() as i32;
            // Parapet walls either side of the deck.
            for side in [-4.0f32, 4.0] {
                let x = cx + (px * side).round() as i32;
                let z = cz + (pz * side).round() as i32;
                self.push_block(x, y + 1, z, Block::StoneBricks);
                self.push_block(x, y + 2, z, Block::StoneBricks);
            }
            // Piers under the deck in the channel.
            if rd < 5.0 && k % 9 == 0 {
                let bed = self.wy - 4;
                for y2 in bed..=y - 1 {
                    for wu in -3..=3 {
                        let x = cx + (px * wu as f32).round() as i32;
                        let z = cz + (pz * wu as f32).round() as i32;
                        self.push_block(x, y2, z, Block::StoneBricks);
                    }
                }
            }
        }
    }

    /// Wooden pier extending from the village street foot into the lake.
    fn build_pier(&mut self) {
        let th = self.ang_far - 0.18;
        let lr = lake_r(th);
        let steps = 26;
        for k in 0..=steps {
            let r = lr + 2.0 - k as f32 * 0.72;
            let x = (self.center[0] as f32 + th.cos() * r).round() as i32;
            let z = (self.center[1] as f32 + th.sin() * r).round() as i32;
            let tx = (-th.sin()).round() as i32;
            let tz = th.cos().round() as i32;
            for w in -1..=1 {
                self.push_block(x + tx * w, self.wy + 2, z + tz * w, Block::Planks);
            }
            if k % 4 == 0 {
                for w in [-2i32, 2] {
                    let px2 = x + tx * w;
                    let pz2 = z + tz * w;
                    for y in self.wy - 8..=self.wy + 3 {
                        self.push_block(px2, y, pz2, Block::SpruceWood);
                    }
                    self.push_block(px2, self.wy + 4, pz2, Block::Hay);
                }
            }
        }
    }

    /// Small motor launch moored on the lake near the pier.
    fn build_boat(&mut self) {
        let th = self.ang_far - 0.42;
        let r = lake_r(th) - 10.0;
        let bx = (self.center[0] as f32 + th.cos() * r).round() as i32;
        let bz = (self.center[1] as f32 + th.sin() * r).round() as i32;
        let dx = th.cos().round() as i32;
        let dz = th.sin().round() as i32;
        let sx = -dz;
        let sz = dx;
        // Hull: 8 long, 4 wide, sitting on the water surface.
        for i in -4..=4i32 {
            let hw = if i.abs() == 4 { 1 } else { 2 };
            for w in -hw..=hw {
                let x = bx + dx * i + sx * w;
                let z = bz + dz * i + sz * w;
                let edge = w.abs() == hw || i.abs() == 4;
                self.push_block(x, self.wy + 1, z, if edge { Block::SpruceWood } else { Block::Planks });
                if edge {
                    self.push_block(x, self.wy + 2, z, Block::SpruceWood);
                    if i.abs() < 3 && w.abs() == hw {
                        self.push_block(x, self.wy + 3, z, Block::Planks);
                    }
                }
            }
        }
        // Cabin and funnel.
        for i in -1..=1i32 {
            for w in -1..=1i32 {
                let x = bx + dx * i + sx * w;
                let z = bz + dz * i + sz * w;
                self.push_block(x, self.wy + 3, z, if i == 0 && w == 0 { Block::Glass } else { Block::Planks });
                self.push_block(x, self.wy + 4, z, Block::Bricks);
            }
        }
        let fx = bx + dx * 2;
        let fz = bz + dz * 2;
        self.push_block(fx, self.wy + 3, fz, Block::Deepslate);
        self.push_block(fx, self.wy + 4, fz, Block::Deepslate);
        self.push_block(fx, self.wy + 5, fz, Block::Bricks);
    }

    fn island_pos(&self) -> (f32, f32) {
        let a = self.ang_far + 1.50;
        (
            self.center[0] as f32 + a.cos() * 18.0,
            self.center[1] as f32 + a.sin() * 18.0,
        )
    }

    /// Stone chateau tower on the lake island.
    fn build_island_chateau(&mut self) {
        let (ix, iz) = self.island_pos();
        let cx = ix.round() as i32;
        let cz = iz.round() as i32;
        let g = self.wy + 2;
        // Keep tower 5x5 with thick stone walls.
        for dx in -2..=2i32 {
            for dz in -2..=2i32 {
                let x = cx + dx;
                let z = cz + dz;
                let edge = dx.abs() == 2 || dz.abs() == 2;
                for y in g - 3..=g {
                    self.push_block(x, y, z, Block::Cobblestone);
                }
                if edge {
                    for y in g + 1..=g + 9 {
                        let b = if (y == g + 5 || y == g + 7) && (dx == 0 || dz == 0) && !(dx.abs() == 2 && dz.abs() == 2) {
                            Block::Glass
                        } else if (y - g) % 3 == 0 {
                            Block::MossyCobblestone
                        } else {
                            Block::StoneBricks
                        };
                        self.push_block(x, y, z, b);
                    }
                }
            }
        }
        for dx in -1..=1i32 {
            for dz in -1..=1i32 {
                for y in g + 1..=g + 9 {
                    self.push_block(cx + dx, y, cz + dz, Block::Air);
                }
            }
        }
        // Door facing the shore.
        self.push_block(cx - 2, g + 1, cz, Block::Air);
        self.push_block(cx - 2, g + 2, cz, Block::Air);
        // Crenellated roof and a brick spire with a flag.
        for dx in -3..=3i32 {
            for dz in -3..=3i32 {
                self.push_block(cx + dx, g + 10, cz + dz, Block::StoneBricks);
                if dx.abs() == 3 || dz.abs() == 3 {
                    if (dx + dz) % 2 == 0 {
                        self.push_block(cx + dx, g + 11, cz + dz, Block::StoneBricks);
                    }
                }
            }
        }
        for dx in -1..=1i32 {
            for dz in -1..=1i32 {
                self.push_block(cx + dx, g + 11, cz + dz, Block::StoneBricks);
                if dx == 0 && dz == 0 {
                    for y in g + 12..=g + 15 {
                        self.push_block(cx, y, cz, Block::StoneBricks);
                    }
                }
            }
        }
        let px = cx;
        let pz = cz - 2;
        for y in g + 11..=g + 16 {
            self.push_block(px, y, pz, Block::SpruceWood);
        }
        for y in (g + 12..=g + 15).rev() {
            self.push_block(px + 1, y, pz, Block::RedTulip);
            if y < g + 15 {
                self.push_block(px + 2, y, pz, Block::RedTulip);
            }
        }
    }

    /// Lamps, benches and flower beds along the village street and promenade.
    fn build_street_decor(&mut self) {
        for (pi, p) in self.paths.clone().iter().enumerate() {
            if p.kind != 0 && p.kind != 2 {
                continue;
            }
            let n = p.pts.len();
            let step = if p.kind == 0 { 9 } else { 7 };
            let mut k = 4usize;
            while k < n - 2 {
                let a = p.pts[k];
                let b = p.pts[(k + 1).min(n - 1)];
                let ax = b[0] - a[0];
                let az = b[1] - a[1];
                let l2 = (ax * ax + az * az).sqrt().max(1e-4);
                let (sx, sz) = (-az / l2, ax / l2);
                let side = if (k / step) % 2 == 0 { 1.0f32 } else { -1.0 };
                let off = p.width + 0.8;
                let x = (a[0] + sx * side * off).round() as i32;
                let z = (a[1] + sz * side * off).round() as i32;
                let g = self.valley_h(x as f32, z as f32).round() as i32;
                if g > self.wy {
                    // Lamp post.
                    self.push_block(x, g + 1, z, Block::SpruceWood);
                    self.push_block(x, g + 2, z, Block::SpruceWood);
                    self.push_block(x, g + 3, z, Block::SpruceWood);
                    self.push_block(x, g + 4, z, Block::Hay);
                    // Bench on the opposite side.
                    let bx = (a[0] - sx * side * off).round() as i32;
                    let bz = (a[1] - sz * side * off).round() as i32;
                    let gb = self.valley_h(bx as f32, bz as f32).round() as i32;
                    if gb > self.wy {
                        self.push_block(bx, gb + 1, bz, Block::Planks);
                    }
                    // Flower bed along the path edge.
                    if pi == 0 && k % 2 == 0 {
                        let fx = (a[0] + sx * side * (p.width + 2.4)).round() as i32;
                        let fz = (a[1] + sz * side * (p.width + 2.4)).round() as i32;
                        let gf = self.valley_h(fx as f32, fz as f32).round() as i32;
                        if gf > self.wy && self.river_dist(fx as f32, fz as f32).0 > 7.0 {
                            let b = match (k + pi) % 4 {
                                0 => Block::Poppy,
                                1 => Block::Cornflower,
                                2 => Block::Dandelion,
                                _ => Block::RedTulip,
                            };
                            self.push_block(fx, gf + 1, fz, b);
                        }
                    }
                }
                k += step;
            }
        }
    }

    /// Funicular track up the massif: rails, sleepers and a small station hut.
    fn build_funicular(&mut self) {
        let n = self.funi.len();
        if n < 2 {
            return;
        }
        for k in 0..n {
            let p = self.funi[k];
            let q = self.funi[(k + 1).min(n - 1)];
            let ax = q[0] - p[0];
            let az = q[1] - p[1];
            let l2 = (ax * ax + az * az).sqrt().max(1e-4);
            let (sx, sz) = (-az / l2, ax / l2);
            let y = p[2].round() as i32;
            let cx = p[0].round() as i32;
            let cz = p[1].round() as i32;
            // Two narrow rails.
            for w in [-1.0f32, 1.0] {
                let x = cx + (sx * w).round() as i32;
                let z = cz + (sz * w).round() as i32;
                self.push_block(x, y, z, Block::Gravel);
                self.push_block(x, y + 1, z, Block::Planks);
            }
            if k % 3 == 0 {
                self.push_block(cx, y + 1, cz, Block::SpruceWood);
            }
            if k % 2 == 0 {
                self.push_block(cx - (sx * 2.0).round() as i32, y + 2, cz - (sz * 2.0).round() as i32, Block::SpruceWood);
                self.push_block(cx + (sx * 2.0).round() as i32, y + 2, cz + (sz * 2.0).round() as i32, Block::SpruceWood);
            }
            // Lamp posts near the lower and upper stations.
            if k == 2 || k == n - 3 {
                let hx = cx + (sx * 3.0).round() as i32;
                let hz = cz + (sz * 3.0).round() as i32;
                for yy in y + 1..=y + 4 {
                    self.push_block(hx, yy, hz, Block::SpruceWood);
                }
                self.push_block(hx, y + 5, hz, Block::Hay);
            }
        }
        // Station hut at each end.
        for &(k, _label) in &[(n.saturating_sub(2), "top"), (1, "bottom")] {
            let p = self.funi[k.min(n - 1)];
            let y = p[2].round() as i32 + 1;
            let cx = p[0].round() as i32;
            let cz = p[1].round() as i32;
            let q = self.funi[(k + 1).min(n - 1)];
            let ax = q[0] - p[0];
            let az = q[1] - p[1];
            let l2 = (ax * ax + az * az).sqrt().max(1e-4);
            let (sx, sz) = (-az / l2, ax / l2);
            for u in 2..=6i32 {
                for v in -2..=2i32 {
                    let x = cx + (sx * u as f32).round() as i32 + (az / l2 * v as f32).round() as i32;
                    let z = cz + (sz * u as f32).round() as i32 - (ax / l2 * v as f32).round() as i32;
                    for yy in y - 4..=y {
                        self.push_block(x, yy, z, Block::Cobblestone);
                    }
                    let edge = u == 2 || u == 6 || v.abs() == 2;
                    if edge {
                        for yy in y + 1..=y + 3 {
                            self.push_block(x, yy, z, if yy == y + 3 { Block::Planks } else { Block::SpruceWood });
                        }
                    }
                    let roof = v.abs() == 2 || v == 0;
                    self.push_block(x, y + 4, z, Block::SpruceWood);
                    if roof {
                        self.push_block(x, y + 5, z, Block::Snow);
                    }
                }
            }
        }
    }

    /// Waterfall cascade down the far massif face into the lake.
    fn build_waterfall(&mut self) {
        let n = self.fall.len();
        if n < 2 {
            return;
        }
        for k in 0..n {
            let p = self.fall[k];
            let q = self.fall[(k + 1).min(n - 1)];
            let ax = q[0] - p[0];
            let az = q[1] - p[1];
            let l2 = (ax * ax + az * az).sqrt().max(1e-4);
            let (sx, sz) = (-az / l2, ax / l2);
            let top = p[2].round() as i32 + 1;
            let cx = p[0].round() as i32;
            let cz = p[1].round() as i32;
            for w in -1..=1i32 {
                let x = cx + (sx * w as f32).round() as i32;
                let z = cz + (sz * w as f32).round() as i32;
                for y in top.saturating_sub(4)..=top {
                    self.push_block(x, y, z, Block::Water);
                }
                // Mist / spray blocks at the lip and base.
                if k == 0 || k == n - 1 {
                    self.push_block(x, top + 1, z, if (k as i32 + w) % 2 == 0 { Block::Snow } else { Block::Ice });
                }
            }
        }
    }

    /// Ballast, sleepers and rails along the loop.
    fn build_rail_track(&mut self) {
        let n = self.rail.len();
        for k in 0..n {
            let p = self.rail[k];
            let q = self.rail[(k + 2) % n];
            let ax = q[0] - p[0];
            let az = q[1] - p[1];
            let l2 = (ax * ax + az * az).sqrt().max(1e-4);
            let (sx, sz) = (-az / l2, ax / l2);
            let y = p[2].round() as i32;
            let cx = p[0].round() as i32;
            let cz = p[1].round() as i32;
            // Ballast shoulder.
            for w in -1..=1i32 {
                let x = cx + (sx * w as f32).round() as i32;
                let z = cz + (sz * w as f32).round() as i32;
                self.push_block(x, y, z, Block::Gravel);
                if w.abs() == 1 {
                    self.push_block(x, y - 1, z, Block::Gravel);
                }
            }
            // Sleepers.
            if k % 4 == 0 {
                for w in -1..=1i32 {
                    let x = cx + (sx * w as f32).round() as i32;
                    let z = cz + (sz * w as f32).round() as i32;
                    self.push_block(x, y + 1, z, Block::SpruceWood);
                }
            }
            // Rails.
            for w in [-1.0f32, 1.0] {
                let x = cx + (sx * w).round() as i32;
                let z = cz + (sz * w).round() as i32;
                self.push_block(x, y + 1, z, Block::Planks);
                self.push_block(x, y + 2, z, Block::Planks);
            }
        }
    }

    /// Distance to the river centreline and nearest sample height.
    fn river_dist(&self, x: f32, z: f32) -> (f32, f32, usize) {
        if self.river.is_empty() {
            return (f32::MAX, 0.0, 0);
        }
        let (d, ang, bi) = dist_polyline(x, z, &self.river);
        (d, ang, bi)
    }

    /// Distance to the railway centreline and its deck height.
    fn rail_info(&self, x: f32, z: f32) -> (f32, f32) {
        let mut best = f32::MAX;
        let mut by = 0.0f32;
        let n = self.rail.len();
        for i in (0..n).step_by(2) {
            let a = self.rail[i];
            let b = self.rail[(i + 1) % n];
            let dx = b[0] - a[0];
            let dz = b[1] - a[1];
            let l2 = dx * dx + dz * dz;
            if l2 < 1e-6 {
                continue;
            }
            let t = (((x - a[0]) * dx + (z - a[1]) * dz) / l2).clamp(0.0, 1.0);
            let cx = a[0] + dx * t;
            let cz = a[1] + dz * t;
            let d2 = (x - cx) * (x - cx) + (z - cz) * (z - cz);
            if d2 < best {
                best = d2;
                by = a[2] + (b[2] - a[2]) * t;
            }
        }
        (best.sqrt(), by)
    }

    fn near_rail(&self, x: f32, z: f32, dist: f32) -> bool {
        self.rail_info(x, z).0 < dist
    }

    /// Raw valley terrain height before river / rail / road / pad shaping.
    fn valley_h_base(&self, x: f32, z: f32) -> f32 {
        let dx = x - self.center[0] as f32;
        let dz = z - self.center[1] as f32;
        let r = (dx * dx + dz * dz).sqrt();
        let th = dz.atan2(dx);
        let lr = lake_r(th);
        let wyf = self.wy as f32;
        if r < lr {
            let t = 1.0 - r / lr;
            let depth = 2.0 + 10.0 * smooth(0.0, 1.0, t);
            let mut h = wyf - depth;
            // Stone islet in the lake carrying the chateau tower.
            let (ix, iz) = self.island_pos();
            let id = ((x - ix).powi(2) + (z - iz).powi(2)).sqrt();
            if id < 12.0 {
                let tt = smooth(12.0, 7.5, id);
                h += ((wyf + 2.2) - h).max(0.0) * tt;
            }
            return h;
        }
        let floor = wyf + 2.2 + 0.8 * vnoise(x * 0.065, z * 0.065, 0x791);
        let bank = smooth(lr, lr + 7.0, r);
        let mut h = wyf - 2.0 + (floor - (wyf - 2.0)) * bank;
        // Gentle terrace up to the rail, then the mountain ring.
        let foot = 72.0f32;
        if r > foot {
            let t = ((r - foot) / 54.0).clamp(0.0, 1.35);
            let rv = 0.6 * (th * 4.0 + 0.7).sin() + 0.4 * (th * 7.0 + 2.1).sin();
            let ridge = (0.5 + 0.5 * rv).clamp(0.0, 1.0);
            let facing = 0.62 + 0.38 * (th - self.ang_far).cos();
            let crag = 0.75 + 0.5 * vnoise(x * 0.045, z * 0.045, 0xC4A6);
            let mut peak = (38.0 + 40.0 * ridge) * facing * crag;
            // Leave a gap where the river runs out.
            let (rd, _, _) = self.river_dist(x, z);
            let gap = smooth(6.0, 30.0, rd);
            peak *= 0.35 + 0.65 * gap;
            h += t.powf(1.75) * peak;
            h += 5.0 * t * vnoise(x * 0.11, z * 0.11, 0x5C4F);
        }
        h
    }

    /// Final valley terrain height including river, railway, roads and pads.
    fn valley_h(&self, x: f32, z: f32) -> f32 {
        let mut h = self.valley_h_base(x, z);
        let wyf = self.wy as f32;
        // Railway graded bed.
        let (rd, ry) = self.rail_info(x, z);
        if rd < 6.5 {
            let t = smooth(6.5, 2.8, rd);
            h += (ry - h) * t;
        }
        // Paths cut into the slope.
        for p in &self.paths {
            let (d, _, bi) = dist_polyline(x, z, &p.xy());
            let w = p.width + 2.2;
            if d < w {
                let t = smooth(w, p.width * 0.45, d);
                h += (p.y_at(bi) - h) * t;
            }
        }
        // Building pads.
        for &(x0, x1, z0, z1, py, m) in &self.pads {
            let xi = x.round() as i32;
            let zi = z.round() as i32;
            if xi >= x0 - m && xi <= x1 + m && zi >= z0 - m && zi <= z1 + m {
                h = py as f32;
            }
        }
        // River channel.
        let (riv_d, _, bi) = self.river_dist(x, z);
        if riv_d < 11.0 {
            let t = smooth(11.0, 3.5, riv_d);
            let bed = wyf - 6.0 + 1.2 * hashf(x, z, 0x8197) + (bi as f32 * 0.01).min(1.0);
            if h > bed {
                h += (bed - h) * t;
            }
        }
        h
    }

    /// True if this chunk overlaps the scene region.
    pub fn chunk_touched(&self, cx: i32, cz: i32) -> bool {
        let x0 = cx * 16;
        let z0 = cz * 16;
        let x1 = x0 + 15;
        let z1 = z0 + 15;
        let nx = self.center[0].clamp(x0, x1) - self.center[0];
        let nz = self.center[1].clamp(z0, z1) - self.center[1];
        (nx * nx + nz * nz) as f32 <= (REGION as f32) * (REGION as f32)
    }

    /// Rewrite a whole chunk in place with the hand-made valley scene.
    pub fn apply(&self, d: &mut [u8], cx: i32, cz: i32) {
        use crate::world::CHUNK_SIZE;
        let cs = CHUNK_SIZE as i32;
        let wy = self.wy;
        let snowline = wy as f32 + 42.0;
        for lx in 0..cs {
            for lz in 0..cs {
                let wx = cx * cs + lx;
                let wz = cz * cs + lz;
                let dx = wx as f32 - self.center[0] as f32;
                let dz = wz as f32 - self.center[1] as f32;
                let r = (dx * dx + dz * dz).sqrt();
                let wt = (1.0 - smooth(CORE, MERGE, r)).clamp(0.0, 1.0);
                if wt <= 0.0 {
                    continue;
                }
                // Existing column height (continental terrain already written
                // by europe::apply_chunk) so the valley crossfades into it.
                let old_h = if wt < 1.0 {
                    crate::europe::height(wx as f32, wz as f32).round() as i32
                } else {
                    0
                };
                let mut hf = self.valley_h(wx as f32, wz as f32);
                if wt < 1.0 && old_h > 0 {
                    hf = old_h as f32 + (hf - old_h as f32) * wt;
                }
                let h = hf.round() as i32;
                let wxf = wx as f32;
                let wzf = wz as f32;
                let (riv_d, _, _) = self.river_dist(wxf, wzf);
                let (rail_d, _) = self.rail_info(wxf, wzf);
                let in_lake = h < wy;
                let in_river = riv_d < 6.0 && h < wy - 1;
                let water_top = if in_lake { wy } else if in_river { wy - 2 } else { i32::MIN };
                let snow = (h as f32 + vnoise(wxf * 0.018, wzf * 0.018, 0x5A0) * 8.0) > snowline;
                let lr = lake_r(dz.atan2(dx));
                let grassy = h >= wy && h < snowline as i32 && !in_lake && !in_river;
                let on_rail = rail_d < 2.6;
                let on_path = self.paths.iter().any(|p| dist_polyline(wxf, wzf, &p.xy()).0 < p.width * 0.9);
                for y in 1..WORLD_HEIGHT as i32 {
                    let cur = d[(lx + lz * cs + y * cs * cs) as usize];
                    // Blend weight grows with height so only the valley column
                    // swaps over; everything below the floor keeps old stone.
                    let b = if y <= h { 1.0 } else { wt };
                    if b < 0.5 {
                        continue;
                    }
                    let nb = if y > h {
                        if water_top >= 0 && y <= water_top {
                            Block::Water
                        } else {
                            Block::Air
                        }
                    } else if water_top >= 0 && y > h {
                        Block::Water
                    } else if water_top >= 0 && y == h {
                        if in_lake {
                            if riv_d < 9.0 { Block::Gravel } else { Block::Sand }
                        } else {
                            Block::Gravel
                        }
                    } else if y == h {
                        if on_path {
                            Block::Gravel
                        } else if on_rail {
                            Block::Gravel
                        } else if snow {
                            Block::Snow
                        } else if !grassy {
                            Block::Stone
                        } else if h <= wy + 1 && r < lr + 9.0 {
                            Block::Sand
                        } else {
                            Block::Grass
                        }
                    } else if y >= h - 3 {
                        if snow {
                            Block::Stone
                        } else if grassy {
                            Block::Dirt
                        } else {
                            Block::Stone
                        }
                    } else if y >= h - 8 {
                        Block::Stone
                    } else {
                        Block::from_u8(cur)
                    };
                    let _ = b;
                    d[(lx + lz * cs + y * cs * cs) as usize] = nb as u8;
                }
                // Clear any old terrain or trees above the new height.
                for y in h + 1..WORLD_HEIGHT as i32 {
                    let idx = (lx + lz * cs + y * cs * cs) as usize;
                    let cur = d[idx];
                    if water_top >= 0 && y <= water_top {
                        d[idx] = Block::Water as u8;
                    } else if cur != Block::Air as u8 {
                        d[idx] = Block::Air as u8;
                    }
                }
                // Meadow ground cover right on the new surface.
                if grassy && !snow && !on_path && !on_rail && water_top < 0 {
                    let r_h = hash2(wx, wz, 0x6EAD);
                    let rv = r_h % 100;
                    if rv < 9 {
                        d[(lx + lz * cs + (h + 1) * cs * cs) as usize] = Block::TallGrass as u8;
                    } else if rv < 13 {
                        let f = match (r_h >> 8) % 10 {
                            0..=3 => Block::Poppy,
                            4..=6 => Block::Cornflower,
                            7 => Block::Dandelion,
                            8 => Block::OxeyeDaisy,
                            _ => Block::RedTulip,
                        };
                        d[(lx + lz * cs + (h + 1) * cs * cs) as usize] = f as u8;
                    }
                }
            }
        }
        // Decor blocks (trees, buildings, fences, train, ...) on top. In the
        // blended rim the ground was shifted toward the continental terrain,
        // so shift the decor vertically by the same delta to keep trees rooted.
        if let Some(list) = self.decor.get(&(cx, cz)) {
            for &(x, y, z, b) in list {
                let dx = x as f32 - self.center[0] as f32;
                let dz = z as f32 - self.center[1] as f32;
                let r = (dx * dx + dz * dz).sqrt();
                let wt = (1.0 - smooth(CORE, MERGE, r)).clamp(0.0, 1.0);
                let mut y = y;
                if wt < 1.0 && wt > 0.0 {
                    let vh = self.valley_h(x as f32, z as f32);
                    let eh = crate::europe::height(x as f32, z as f32);
                    let delta = ((eh + (vh - eh) * wt) - vh).round() as i32;
                    y += delta;
                }
                if y < 1 || y >= WORLD_HEIGHT as i32 {
                    continue;
                }
                if x >> 4 != cx || z >> 4 != cz {
                    continue;
                }
                let lx = (x & 15) as usize;
                let lz = (z & 15) as usize;
                let idx = lx + lz * cs as usize + (y as usize) * cs as usize * cs as usize;
                d[idx] = b;
            }
        }
    }

    /// Island position (also used by terrain shaping to raise the islet).
    pub fn island_center(&self) -> [i32; 2] {
        let (x, z) = self.island_pos();
        [x.round() as i32, z.round() as i32]
    }
}