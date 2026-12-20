//! Hand-built Swiss region #2: Zermatt / Matterhorn.
//!
//! A second deterministic post-pass applied to chunk data, placed well away
//! from the Interlaken lake valley (region #1). It builds a dramatic horn-shaped
//! snow peak (the Matterhorn silhouette), an alpine river running down a
//! meadow valley, a compact cluster of dark-timber Valais chalets with snow
//! roofs, a small station with a mountain railway, and dense spruce forest on
//! the lower slopes. Everything outside its blend radius is untouched and
//! procedural / Vanilla.

use crate::world::{Block, SEA_LEVEL, World, WORLD_HEIGHT};
use std::collections::HashMap;

const TAU: f32 = std::f32::consts::TAU;
/// Core radius fully rewritten by this region.
const CORE: f32 = 96.0;
/// Outer blend radius.
const BLEND: f32 = 124.0;
/// Terrain merge radius: from CORE to MERGE the region height crossfades into
/// the surrounding continental (Europe) Alpine terrain.
const MERGE: f32 = 190.0;
/// Region of influence for the chunk post-pass.
const REGION: i32 = 196;

#[derive(Clone)]
pub struct Zermatt {
    pub center: [i32; 2],
    /// Valley floor (topmost solid ground at the village).
    pub wy: i32,
    /// Decor blocks grouped by chunk.
    decor: HashMap<(i32, i32), Vec<(i32, i32, i32, u8)>>,
    /// River centerline samples (x, z) from the glacier down past the village.
    river: Vec<[f32; 2]>,
    /// Railway samples (x, z, rail y).
    rail: Vec<[f32; 3]>,
    /// Flattened building pads.
    pads: Vec<(i32, i32, i32, i32, i32, i32)>,
    /// Directions of the peaks (angle, distance, height, sharpness).
    peaks: Vec<(f32, f32, f32, f32)>,
}

fn hash2(x: i32, z: i32, seed: u64) -> u64 {
    let mut h = (x as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (z as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB2F);
    h ^= seed;
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ (h >> 31)
}

fn hashf(x: f32, z: f32, seed: u64) -> f32 {
    let ix = x.floor() as i32;
    let iz = z.floor() as i32;
    let fx = x - ix as f32;
    let fz = z - iz as f32;
    let a = (hash2(ix, iz, seed) & 0xFFFF) as f32 / 65535.0;
    let b = (hash2(ix + 1, iz, seed) & 0xFFFF) as f32 / 65535.0;
    let c = (hash2(ix, iz + 1, seed) & 0xFFFF) as f32 / 65535.0;
    let d = (hash2(ix + 1, iz + 1, seed) & 0xFFFF) as f32 / 65535.0;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    (a + (b - a) * ux) + ((c + (d - c) * ux) - (a + (b - a) * ux)) * uz
}

fn vnoise(x: f32, z: f32, seed: u64) -> f32 {
    hashf(x, z, seed) * 2.0 - 1.0
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn dist_polyline(px: f32, pz: f32, pts: &[[f32; 2]]) -> f32 {
    let mut best = f32::MAX;
    for w in pts.windows(2) {
        let (ax, az) = (w[0][0], w[0][1]);
        let (bx, bz) = (w[1][0], w[1][1]);
        let dx = bx - ax;
        let dz = bz - az;
        let l2 = (dx * dx + dz * dz).max(1e-6);
        let t = (((px - ax) * dx + (pz - az) * dz) / l2).clamp(0.0, 1.0);
        let d = ((px - (ax + dx * t)).powi(2) + (pz - (az + dz * t)).powi(2)).sqrt();
        best = best.min(d);
    }
    best
}

impl Zermatt {
    /// Site offset from the Interlaken valley (region #1). Fixed and
    /// deterministic so the region always sits at the same place.
    pub fn site_offset() -> [i32; 2] {
        [430, -260]
    }

    pub fn design(_pond_center: [i32; 2]) -> Option<Zermatt> {
        // Fixed site on the Alpine belt axis (see europe.rs SITE_B) so the
        // continental terrain saddle always lines up with this region.
        let center = [509, -379];
        let wy = SEA_LEVEL + 34;
        // The Matterhorn horn stands north-west of the village, with a lower
        // shoulder and a background ridge, like the Zermatt valley view.
        let peaks = vec![
            // angle,   dist,  height, sharpness
            (-2.35f32, 88.0f32, 148.0f32, 1.0f32),
            (-1.75, 112.0, 104.0, 0.72),
            (-2.95, 108.0, 92.0, 0.68),
            (2.55, 116.0, 78.0, 0.6),
            (0.35, 122.0, 70.0, 0.55),
        ];
        // Alpine river from the glacier foot (north-west) down past the village
        // and out to the south-east, like the Matterhorn valley stream.
        let mut river: Vec<[f32; 2]> = Vec::new();
        let p0 = (-64.0f32, -66.0f32);
        let p1 = (-12.0f32, -6.0f32);
        let p2 = (96.0f32, 78.0f32);
        let n = 30;
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let wob = 6.0 * (t * 9.0).sin();
            let x = u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0
                + wob * (1.0 - t).min(t).max(0.0).sqrt();
            let z = u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1;
            river.push([center[0] as f32 + x, center[1] as f32 + z]);
        }
        let mut z = Zermatt {
            center,
            wy,
            decor: HashMap::new(),
            river,
            rail: Vec::new(),
            pads: Vec::new(),
            peaks,
        };
        z.build_rail();
        z.build_village();
        z.build_forest();
        Some(z)
    }

    pub fn river_dist(&self, x: f32, z: f32) -> f32 {
        dist_polyline(x, z, &self.river)
    }

    fn build_rail(&mut self) {
        // Mountain railway entering from the south along the valley floor and
        // terminating at a small station beside the village.
        let cx = self.center[0] as f32;
        let cz = self.center[1] as f32;
        let n = 140;
        for i in 0..n {
            let t = i as f32 / (n - 1) as f32;
            // From far south (rad 110, angle ~1.2) to near the village edge.
            let ang = 1.30 - t * 0.72;
            let rad = 112.0 - t * 70.0;
            let x = cx + ang.cos() * rad + 2.5 * (t * 9.0).sin();
            let z = cz + ang.sin() * rad;
            let y = (self.valley_h_base(x, z) + 0.4).round();
            self.rail.push([x, z, y]);
        }
        // Station platform + shelter near the terminus.
        let last = *self.rail.last().unwrap();
        let sx = last[0].round() as i32;
        let sz = last[1].round() as i32;
        let g = last[2] as i32;
        for u in -5..=5i32 {
            for v in -2..=2i32 {
                let x = sx + u;
                let z = sz + v;
                for y in g - 2..=g {
                    self.push_block(x, y, z, Block::Cobblestone);
                }
                self.push_block(x, g + 1, z, Block::Air);
            }
            if u % 2 == 0 {
                self.push_block(sx + u, g + 1, sz - 2, Block::SpruceWood);
                self.push_block(sx + u, g + 2, sz - 2, Block::SpruceWood);
            }
        }
        // Shelter roof.
        for u in -5..=5i32 {
            for v in -3..=1i32 {
                self.push_block(sx + u, g + 3, sz + v, Block::SpruceLeaves);
            }
        }
        // Signal post.
        for y in g + 1..=g + 4 {
            self.push_block(sx - 6, y, sz, Block::SpruceWood);
        }
        self.push_block(sx - 6, g + 5, sz, Block::RedTulip);
    }

    fn build_village(&mut self) {
        // Valais-style chalets: dark timber on stone bases, snow-covered
        // gable roofs, clustered along a lane running south from the station.
        let cx = self.center[0] as f32;
        let cz = self.center[1] as f32;
        let mut houses: Vec<([i32; 2], i32, i32, i32, i32, bool)> = Vec::new(); // x,z,w,d,h,rot
        for k in 0..22 {
            let a = 0.55 + k as f32 * 0.13;
            let rad = 26.0 + (k % 4) as f32 * 9.0 + (if k % 2 == 0 { 0.0 } else { 5.0 });
            let x = cx + a.cos() * rad;
            let z = cz + a.sin() * rad;
            if self.river_dist(x, z) < 8.0 {
                continue;
            }
            if (x - self.rail[0][0]).abs() + (z - self.rail[0][1]).abs() < 2.0 {
                continue;
            }
            let w = 6 + (k % 3) * 2;
            let d = 7 + (k % 2) * 2;
            let g = self.valley_h(x, z).round() as i32;
            if g <= self.wy + 1 {
                continue;
            }
            let xi = x.round() as i32;
            let zi = z.round() as i32;
            if houses.iter().any(|h| {
                (h.0[0] - xi).abs() <= (w + h.2) / 2 + 3 && (h.0[1] - zi).abs() <= (d + h.3) / 2 + 3
            }) {
                continue;
            }
            houses.push(([xi, zi], w, d, 2 + (k % 2), g, false));
        }
        for (i, (c, w, d, stories, g, _)) in houses.iter().enumerate() {
            let rot = i % 2 == 0;
            self.build_chalet(*c, *w, *d, *stories, *g, rot, i % 3 == 0);
            // Pad flattened under the footprint.
            self.pads.push((
                c[0] - w / 2 - 3,
                c[0] + w / 2 + 3,
                c[1] - d / 2 - 3,
                c[1] + d / 2 + 3,
                *g,
                2,
            ));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build_chalet(&mut self, c: [i32; 2], w: i32, d: i32, stories: i32, g: i32, rot: bool, tower: bool) {
        let hw = w / 2;
        let hd = d / 2;
        // Swap axes for the rotated variant.
        let (ax, az) = if rot { (hd, hw) } else { (hw, hd) };
        let wall_h = 3 * stories;
        // Stone base + dark timber walls.
        for dx in -ax..=ax {
            for dz in -az..=az {
                let x = c[0] + dx;
                let z = c[1] + dz;
                let edge = dx.abs() == ax || dz.abs() == az;
                for y in g - 2..=g + 1 {
                    self.push_block(x, y, z, Block::Cobblestone);
                }
                if edge {
                    for y in g + 2..=g + wall_h {
                        let corner = dx.abs() == ax && dz.abs() == az;
                        self.push_block(x, y, z, if corner { Block::Wood } else { Block::SpruceWood });
                    }
                } else {
                    for y in g + 2..=g + wall_h {
                        self.push_block(x, y, z, Block::Air);
                    }
                }
            }
        }
        // Windows and flower boxes.
        for &row in &[4, 7] {
            if row > wall_h {
                continue;
            }
            for dx in -ax + 1..ax {
                if dx.abs() < 2 {
                    continue;
                }
                self.push_block(c[0] + dx, g + row, c[1] - az, Block::Glass);
                if row > 4 {
                    self.push_block(c[0] + dx, g + row - 1, c[1] - az - 1, Block::RedTulip);
                }
            }
        }
        // Door.
        self.push_block(c[0], g + 2, c[1] - az, Block::Air);
        self.push_block(c[0], g + 3, c[1] - az, Block::Air);
        // Snow-covered gable roof.
        let mut r = 0i32;
        loop {
            let y = g + wall_h + 1 + r;
            let ex = ax + 1 - r;
            let ez = az + 1;
            if ex < 0 {
                break;
            }
            for dx in -ex..=ex {
                for dz in -ez..=ez {
                    let is_slope = dx.abs() == ex || r == 0;
                    let b = if r == 0 || (r > 1 && dx.abs() <= ex - 1) {
                        Block::Snow
                    } else {
                        Block::SpruceWood
                    };
                    let _ = is_slope;
                    self.push_block(c[0] + dx, y, c[1] + dz, b);
                }
            }
            r += 1;
            if r > ax + 1 {
                break;
            }
        }
        // Chimney.
        self.push_block(c[0] + ax - 1, g + wall_h + 2, c[1] + 1, Block::Cobblestone);
        self.push_block(c[0] + ax - 1, g + wall_h + 3, c[1] + 1, Block::Cobblestone);
        // Bell tower on a few chalets.
        if tower {
            for y in g + wall_h..=g + wall_h + 8 {
                for dx in -1..=1i32 {
                    for dz in -1..=1i32 {
                        let edge = dx.abs() == 1 || dz.abs() == 1;
                        if edge || y == g + wall_h + 7 || y == g + wall_h + 8 {
                            self.push_block(c[0] + dx + 2, y, c[1] + dz + 2, Block::StoneBricks);
                        } else if y == g + wall_h + 5 {
                            self.push_block(c[0] + dx + 2, y, c[1] + dz + 2, Block::Glass);
                        } else {
                            self.push_block(c[0] + dx + 2, y, c[1] + dz + 2, Block::Air);
                        }
                    }
                }
            }
            // Spire.
            for k in 0..4i32 {
                self.push_block(c[0] + 2, g + wall_h + 9 + k, c[1] + 2, Block::SpruceWood);
            }
            self.push_block(c[0] + 2, g + wall_h + 13, c[1] + 2, Block::RedTulip);
        }
    }

    fn build_forest(&mut self) {
        let cx = self.center[0] as f32;
        let cz = self.center[1] as f32;
        let mut r = 38.0f32;
        while r < 120.0 {
            let count = ((r * 1.1) as i32).max(14);
            for i in 0..count {
                let th = i as f32 / count as f32 * TAU + hashf(r, i as f32, 0x2E4) * 0.22;
                let rad = r + (hashf(r * 0.7, i as f32, 0x2E5) - 0.5) * 10.0;
                let x = cx + th.cos() * rad;
                let z = cz + th.sin() * rad;
                if self.river_dist(x, z) < 6.0 {
                    continue;
                }
                if self.pads.iter().any(|&(x0, x1, z0, z1, _, m)| {
                    x as i32 >= x0 - m && x as i32 <= x1 + m && z as i32 >= z0 - m && z as i32 <= z1 + m
                }) {
                    continue;
                }
                let h = self.valley_h(x, z);
                if h < self.wy as f32 + 1.0 || h > self.wy as f32 + 38.0 {
                    continue;
                }
                let dens = hash2(x as i32, z as i32, 0xF0E5) % 100;
                let keep = if rad < 55.0 { 26 } else if rad < 85.0 { 50 } else { 70 };
                if dens > keep {
                    continue;
                }
                let trunk = 4 + (hash2(x as i32, z as i32, 0x7) % 3) as i32;
                self.push_spruce(x.round() as i32, z.round() as i32, h.round() as i32, trunk);
            }
            r += 6.5;
        }
    }

    fn push_spruce(&mut self, tx: i32, tz: i32, g: i32, trunk: i32) {
        let t = g + trunk;
        for y in g + 1..=t {
            self.push_block(tx, y, tz, Block::SpruceWood);
        }
        for (k, rr) in [0i32, 1, 2, 2, 2, 3, 2, 1, 1, 0].iter().enumerate() {
            let y = t + 1 - k as i32;
            if k > 2 && y <= g + 1 {
                break;
            }
            let rad = *rr;
            for dx in -rad..=rad {
                for dz in -rad..=rad {
                    if dx == 0 && dz == 0 && k <= 2 {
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

    /// Terrain height of the Zermatt region: a broad meadow valley floor with
    /// steep horn peaks on the surrounding walls.
    fn valley_h_base(&self, x: f32, z: f32) -> f32 {
        let dx = x - self.center[0] as f32;
        let dz = z - self.center[1] as f32;
        let r = (dx * dx + dz * dz).sqrt();
        let th = dz.atan2(dx);
        let wyf = self.wy as f32;
        // Gentle valley floor with terraces.
        let mut h = wyf + 1.2
            + 1.4 * vnoise(x * 0.045, z * 0.045, 0x2A1)
            + 0.7 * smooth(26.0, 60.0, r) * (r - 26.0) * 0.12;
        // River channel.
        let rd = self.river_dist(x, z);
        if rd < 7.5 {
            let t = smooth(7.5, 2.6, rd);
            h -= 2.4 * t;
        }
        // Peaks: sharp pyramid horns with ridged noise.
        for &(ang, dist, height, sharp) in &self.peaks {
            let px = self.center[0] as f32 + ang.cos() * dist;
            let pz = self.center[1] as f32 + ang.sin() * dist;
            let pd = ((x - px).powi(2) + (z - pz).powi(2)).sqrt();
            let radius = 46.0 * sharp + 18.0;
            let t = (1.0 - pd / radius).clamp(0.0, 1.0);
            if t > 0.0 {
                let ridge = 0.82
                    + 0.22 * (td(ang, x, z) * 3.0 + 1.3).sin().abs()
                    + 0.14 * vnoise(x * 0.09, z * 0.09, 0x9EA + (dist as u64));
                // Steep, slightly concave horn profile.
                h = h.max(wyf + 2.0 + height * t.powf(sharp * 0.9 + 0.55) * ridge);
            }
        }
        // Valley walls closing the basin at the outer rim.
        if r > 70.0 {
            let t = ((r - 70.0) / 50.0).clamp(0.0, 1.3);
            let wall = 16.0 + 18.0 * (0.5 + 0.5 * (th * 5.0 + 0.7).sin());
            h += t.powf(1.8) * wall;
        }
        h
    }

    /// Final valley height including rail bed and pads.
    fn valley_h(&self, x: f32, z: f32) -> f32 {
        let mut h = self.valley_h_base(x, z);
        for &(x0, x1, z0, z1, py, _) in &self.pads {
            if x >= x0 as f32 && x <= x1 as f32 && z >= z0 as f32 && z <= z1 as f32 {
                let edge = (x - x0 as f32)
                    .min(x1 as f32 - x)
                    .min(z - z0 as f32)
                    .min(z1 as f32 - z)
                    .max(0.0);
                let t = smooth(0.0, 3.0, edge);
                h += (py as f32 - h) * t;
            }
        }
        // Rail bed.
        let mut best = f32::MAX;
        let mut by = 0.0f32;
        for w in self.rail.windows(2) {
            let (ax, az) = (w[0][0], w[0][1]);
            let (bx, bz) = (w[1][0], w[1][1]);
            let dx = bx - ax;
            let dz = bz - az;
            let l2 = (dx * dx + dz * dz).max(1e-6);
            let t = (((x - ax) * dx + (z - az) * dz) / l2).clamp(0.0, 1.0);
            let d = ((x - (ax + dx * t)).powi(2) + (z - (az + dz * t)).powi(2)).sqrt();
            if d < best {
                best = d;
                by = w[0][2] + (w[1][2] - w[0][2]) * t;
            }
        }
        if best < 5.5 {
            let t = smooth(5.5, 2.4, best);
            h += (by - 0.4 - h) * t;
        }
        h
    }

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

    pub fn wy(&self) -> i32 {
        self.wy
    }

    pub fn chunk_touched(&self, cx: i32, cz: i32) -> bool {
        let x0 = cx * 16;
        let z0 = cz * 16;
        let x1 = x0 + 15;
        let z1 = z0 + 15;
        let nx = self.center[0].clamp(x0, x1) - self.center[0];
        let nz = self.center[1].clamp(z0, z1) - self.center[1];
        (nx * nx + nz * nz) as f32 <= (REGION as f32) * (REGION as f32)
    }

    /// Rewrite a chunk with the Zermatt region.
    pub fn apply(&self, d: &mut [u8], cx: i32, cz: i32) {
        use crate::world::CHUNK_SIZE;
        let cs = CHUNK_SIZE as i32;
        let wy = self.wy;
        let snowline = wy as f32 + 34.0;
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
                let rd = self.river_dist(wxf, wzf);
                let in_river = rd < 5.2 && h < wy;
                let water_top = if in_river { wy } else { i32::MIN };
                let snow = h as f32 > snowline + vnoise(wxf * 0.05, wzf * 0.05, 0x5A1) * 6.0;
                let grassy = h >= wy && h < snowline as i32 && !in_river;
                let mut on_rail = false;
                for w in self.rail.windows(2) {
                    let (ax, az) = (w[0][0], w[0][1]);
                    let (bx, bz) = (w[1][0], w[1][1]);
                    let ddx = bx - ax;
                    let ddz = bz - az;
                    let l2 = (ddx * ddx + ddz * ddz).max(1e-6);
                    let t = (((wxf - ax) * ddx + (wzf - az) * ddz) / l2).clamp(0.0, 1.0);
                    let dd = ((wxf - (ax + ddx * t)).powi(2) + (wzf - (az + ddz * t)).powi(2)).sqrt();
                    if dd < 2.4 {
                        on_rail = true;
                        break;
                    }
                }
                for y in 1..WORLD_HEIGHT as i32 {
                    let cur = d[(lx + lz * cs + y * cs * cs) as usize];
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
                    } else if y == h {
                        if water_top >= 0 {
                            Block::Gravel
                        } else if on_rail {
                            Block::Gravel
                        } else if snow {
                            Block::Snow
                        } else if !grassy {
                            Block::Stone
                        } else if h <= wy + 1 && rd < 12.0 {
                            Block::Gravel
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
                    } else {
                        Block::from_u8(cur)
                    };
                    d[(lx + lz * cs + y * cs * cs) as usize] = nb as u8;
                }
                for y in h + 1..WORLD_HEIGHT as i32 {
                    let idx = (lx + lz * cs + y * cs * cs) as usize;
                    let cur = d[idx];
                    if water_top >= 0 && y <= water_top {
                        d[idx] = Block::Water as u8;
                    } else if cur != Block::Air as u8 {
                        d[idx] = Block::Air as u8;
                    }
                }
                if grassy && !snow && !on_rail && water_top < 0 {
                    let rv = hash2(wx, wz, 0x6A4) % 100;
                    if rv < 8 {
                        d[(lx + lz * cs + (h + 1) * cs * cs) as usize] = Block::TallGrass as u8;
                    } else if rv < 12 {
                        let f = match (hash2(wx, wz, 0x7F) >> 8) % 6 {
                            0..=2 => Block::Poppy,
                            3 => Block::Cornflower,
                            4 => Block::Dandelion,
                            _ => Block::OxeyeDaisy,
                        };
                        d[(lx + lz * cs + (h + 1) * cs * cs) as usize] = f as u8;
                    }
                }
            }
        }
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
}

fn td(ang: f32, x: f32, z: f32) -> f32 {
    let _ = ang;
    x * 0.06 + z * 0.06
}

// (end)