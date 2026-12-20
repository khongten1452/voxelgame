//! Hand-built region #3: Paris, France.
//!
//! Placed at its real geographic spot on the whole-Earth map (2.35E, 48.86N)
//! and applied as a deterministic chunk post-pass, like the Swiss regions.
//! It builds a compact Parisian quarter: the Seine winding through the city
//! with islands and stone quays, Haussmann apartment blocks with cream facades
//! and slate mansard roofs along tree-lined boulevards, the Eiffel Tower with
//! the Champ de Mars lawn, the Arc de Triomphe with its star of avenues, and
//! small parks/cafes. Outside its blend radius the European/world terrain is
//! untouched.

use crate::world::{Block, SEA_LEVEL, World, WORLD_HEIGHT};
use std::collections::HashMap;

const TAU: f32 = std::f32::consts::TAU;
/// Core radius fully rewritten by this region.
const CORE: f32 = 250.0;
/// Outer blend radius.
const MERGE: f32 = 340.0;
/// Region of influence for the chunk post-pass.
const REGION: i32 = 350;

#[derive(Clone)]
pub struct Paris {
    pub center: [i32; 2],
    /// City ground level (top solid street/ground block).
    pub wy: i32,
    /// Seine centreline samples (world x, z).
    river: Vec<[f32; 2]>,
    /// River half-width along the polyline.
    river_w: f32,
    /// Flattened building pads (x0, x1, z0, z1, y).
    pads: Vec<(i32, i32, i32, i32, i32)>,
    /// Decor blocks grouped by chunk.
    decor: HashMap<(i32, i32), Vec<(i32, i32, i32, u8)>>,
    /// Landmark positions (Eiffel, Arc, Notre-Dame, Louvre).
    pub landmarks: Vec<(&'static str, [i32; 2], i32)>,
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

impl Paris {
    /// Site fixed at Paris' real geographic position on the world map.
    pub fn design(_pond_center: [i32; 2]) -> Option<Paris> {
        let center = [crate::europe::SITE_PARIS[0], crate::europe::SITE_PARIS[1]];
        let base = crate::worldmap::terrain_height(center[0] as f32, center[1] as f32);
        let wy = (base.round() as i32).clamp(SEA_LEVEL + 8, 200);
        // Seine meandering east -> west through the centre with a bend.
        let river: Vec<[f32; 2]> = vec![
            [460.0, 70.0],
            [330.0, 20.0],
            [210.0, -20.0],
            [100.0, -10.0],
            [20.0, 30.0],
            [-70.0, 15.0],
            [-160.0, -30.0],
            [-260.0, -15.0],
            [-360.0, 30.0],
            [-480.0, 20.0],
        ]
        .into_iter()
        .map(|[x, z]| [center[0] as f32 + x, center[1] as f32 + z])
        .collect();
        let mut p = Paris {
            center,
            wy,
            river,
            river_w: 16.0,
            pads: Vec::new(),
            decor: HashMap::new(),
            landmarks: Vec::new(),
        };
        p.build_city();
        Some(p)
    }

    fn push_block(&mut self, x: i32, y: i32, z: i32, b: Block) {
        if y < 1 || y >= WORLD_HEIGHT as i32 {
            return;
        }
        let dx = x - self.center[0];
        let dz = z - self.center[1];
        if dx * dx + dz * dz > REGION * REGION {
            return;
        }
        self.decor
            .entry((x >> 4, z >> 4))
            .or_default()
            .push((x, y, z, b as u8));
    }

    /// Fill a box with a block (only exterior walls / shell for buildings).
    fn box_walls(&mut self, c: [i32; 2], w: i32, d: i32, y0: i32, y1: i32, wall: Block, floor: Block) {
        let hw = w / 2;
        let hd = d / 2;
        for y in y0..=y1 {
            for dx in -hw..=hw {
                for dz in -hd..=hd {
                    let edge = dx.abs() == hw || dz.abs() == hd;
                    if y == y0 || edge {
                        self.push_block(c[0] + dx, y, c[1] + dz, wall);
                    } else if y == y1 - 1 {
                        self.push_block(c[0] + dx, y, c[1] + dz, floor);
                    }
                }
            }
        }
    }

    fn add_windows(&mut self, c: [i32; 2], w: i32, d: i32, y0: i32, y1: i32) {
        let hw = w / 2;
        let hd = d / 2;
        let mut y = y0 + 2;
        while y + 2 <= y1 {
            // rows of tall french windows on the long sides
            let mut x = -hw + 2;
            while x <= hw - 2 {
                self.push_block(c[0] + x, y, c[1] - hd, Block::Glass);
                self.push_block(c[0] + x, y + 1, c[1] - hd, Block::Glass);
                self.push_block(c[0] + x, y, c[1] + hd, Block::Glass);
                self.push_block(c[0] + x, y + 1, c[1] + hd, Block::Glass);
                x += 3;
            }
            let mut z = -hd + 2;
            while z <= hd - 2 {
                self.push_block(c[0] - hw, y, c[1] + z, Block::Glass);
                self.push_block(c[0] - hw, y + 1, c[1] + z, Block::Glass);
                self.push_block(c[0] + hw, y, c[1] + z, Block::Glass);
                self.push_block(c[0] + hw, y + 1, c[1] + z, Block::Glass);
                z += 3;
            }
            // iron balcony rail on the first and top floors
            if y == y0 + 2 || y + 2 > y1 - 2 {
                for x in -hw..=hw {
                    self.push_block(c[0] + x, y, c[1] - hd - 1, Block::Deepslate);
                    self.push_block(c[0] + x, y, c[1] + hd + 1, Block::Deepslate);
                }
                for z in -hd + 1..hd {
                    self.push_block(c[0] - hw - 1, y, c[1] + z, Block::Deepslate);
                    self.push_block(c[0] + hw + 1, y, c[1] + z, Block::Deepslate);
                }
            }
            y += 4;
        }
    }

    /// Haussmann-style building: cream stone facade, slate mansard roof with
    /// dormers, chimney stacks, and a ground floor of shop fronts.
    fn building(&mut self, c: [i32; 2], w: i32, d: i32, floors: i32) {
        let g = self.wy;
        let hw = w / 2;
        let hd = d / 2;
        let top = g + 1 + floors * 4;
        // Ground floor shopfront: darker stone piers with large glass panes.
        for dx in -hw..=hw {
            for &zz in &[-hd, hd] {
                let pier = dx % 5 == 0 || dx == -hw || dx == hw;
                self.push_block(c[0] + dx, g + 1, c[1] + zz, if pier { Block::Stone } else { Block::Planks });
                self.push_block(c[0] + dx, g + 2, c[1] + zz, if pier { Block::Stone } else { Block::Glass });
                self.push_block(c[0] + dx, g + 3, c[1] + zz, Block::Sandstone);
            }
        }
        for dz in -hd..=hd {
            for &xx in &[-hw, hw] {
                let pier = dz % 5 == 0 || dz == -hd || dz == hd;
                self.push_block(c[0] + xx, g + 1, c[1] + dz, if pier { Block::Stone } else { Block::Planks });
                self.push_block(c[0] + xx, g + 2, c[1] + dz, if pier { Block::Stone } else { Block::Glass });
                self.push_block(c[0] + xx, g + 3, c[1] + dz, Block::Sandstone);
            }
        }
        // Upper floors in pale limestone with tall windows.
        self.box_walls(c, w, d, g + 4, top - 1, Block::Sandstone, Block::Planks);
        self.add_windows(c, w, d, g + 4, top - 1);
        // String courses (horizontal cornices) every two floors.
        for f in 1..floors {
            let y = g + 1 + f * 4 + 3;
            for dx in -hw - 1..=hw + 1 {
                for &zz in &[-hd - 1, hd + 1] {
                    self.push_block(c[0] + dx, y, c[1] + zz, Block::StoneBricks);
                }
            }
            for dz in -hd..=hd {
                for &xx in &[-hw - 1, hw + 1] {
                    self.push_block(c[0] + xx, y, c[1] + dz, Block::StoneBricks);
                }
            }
        }
        // Slate mansard roof, stepped inward, with dormer windows.
        let mut r = 0;
        while hw - 1 - r >= 0 && hd - 1 - r >= 0 {
            let y = top + r;
            let ax = hw - 1 - r;
            let az = hd - 1 - r;
            for dx in -ax..=ax {
                for dz in -az..=az {
                    let edge = dx.abs() == ax || dz.abs() == az;
                    let b = if r == 2 { Block::StoneBricks } else if edge { Block::Deepslate } else if r >= 3 { Block::Deepslate } else { Block::Stone };
                    self.push_block(c[0] + dx, y, c[1] + dz, b);
                }
            }
            if r == 0 {
                // Dormer windows in the lower roof slope.
                let mut dx = -ax + 2;
                while dx <= ax - 2 {
                    self.push_block(c[0] + dx, y + 1, c[1] - az, Block::Glass);
                    self.push_block(c[0] + dx, y + 1, c[1] + az, Block::Glass);
                    dx += 4;
                }
            }
            if r >= 3 {
                break;
            }
            r += 1;
        }
        // Chimneys.
        for (ci, &(ox, oz)) in [(-hw + 3, hd - 3), (hw - 3, -hd + 3), (0, 0)].iter().enumerate() {
            let ch = top + 4 + (ci % 2) as i32;
            for y in top + 2..=ch {
                self.push_block(c[0] + ox, y, c[1] + oz, Block::Bricks);
            }
            self.push_block(c[0] + ox, ch + 1, c[1] + oz, Block::Stone);
        }
        self.pads.push((c[0] - hw - 2, c[0] + hw + 2, c[1] - hd - 2, c[1] + hd + 2, g));
    }

    /// A leafy boulevard tree (plane tree).
    fn tree(&mut self, x: i32, z: i32, seed: u64) {
        let g = self.wy + 1;
        let trunk = 4 + (hash2(x, z, seed) % 3) as i32;
        for y in 1..=trunk {
            self.push_block(x, g + y - 1, z, Block::Wood);
        }
        let top = g + trunk;
        for dy in 0..=3i32 {
            let rad = if dy == 1 { 3 } else { 2 };
            for dx in -rad..=rad {
                for dz in -rad..=rad {
                    if dx * dx + dz * dz > rad * rad + 1 {
                        continue;
                    }
                    if hash2(x + dx, z + dz, seed + dy as u64) % 7 == 0 {
                        continue;
                    }
                    self.push_block(x + dx, top + dy - 1, z + dz, Block::Leaves);
                }
            }
        }
    }

    /// Eiffel Tower: four splayed lattice legs meeting at two platforms, a
    /// tapering upper shaft and an antenna. Dark iron look (deepslate/stone).
    fn eiffel_tower(&mut self, c: [i32; 2], base_y: i32) {
        let iron = Block::Deepslate;
        let trim = Block::StoneBricks;
        let height = 108;
        // Legs: each leg's centre moves inward as it rises along a curve.
        for leg in 0..4 {
            let sx = if leg & 1 == 0 { 1.0 } else { -1.0 };
            let sz = if leg & 2 == 0 { 1.0 } else { -1.0 };
            for y in 0..=height {
                let t = y as f32 / height as f32;
                // Splayed base curving in to the shaft at the top.
                let spread = 30.0 * (1.0 - t).powf(2.1) + 5.0 * (1.0 - t) + 2.0;
                let cx = c[0] + (sx * spread).round() as i32;
                let cz = c[1] + (sz * spread).round() as i32;
                let thick: i32 = if y < 12 { 4 } else if y < 34 { 3 } else { 2 };
                for dx in -(thick - 1)..=thick - 1 {
                    for dz in -(thick - 1)..=thick - 1 {
                        // Hollow lattice look: skip interior cells on some rows.
                        let edge = dx.abs() == thick - 1 || dz.abs() == thick - 1;
                        if y < 12 && !edge && dx != 0 && dz != 0 {
                            continue;
                        }
                        let b = if y == 0 || y == 34 || y == 62 || y == height { trim } else { iron };
                        self.push_block(cx + dx, base_y + y, cz + dz, b);
                    }
                }
                // Cross-braced arches joining this leg to its neighbour on the
                // same side, sagging in a curve like the real tower's arches.
                if y % 9 == 0 && y > 6 && y < 58 {
                    let xa = c[0] + (sx * spread).round() as i32;
                    let za = c[1] + (sz * spread).round() as i32;
                    let xb = c[0] + (sx * spread).round() as i32;
                    let zb = c[1] - (sz * spread).round() as i32;
                    for k in 0..=32 {
                        let u = k as f32 / 32.0;
                        let sag = (u * std::f32::consts::PI).sin() * 6.0;
                        let x = (xa as f32 * (1.0 - u) + xb as f32 * u).round() as i32;
                        let z = (za as f32 * (1.0 - u) + zb as f32 * u).round() as i32;
                        self.push_block(x, base_y + y - sag as i32, z, iron);
                    }
                }
            }
        }
        // Platforms (restaurants/observation decks) and upper shaft.
        for (level, half) in [(34i32, 20i32), (62i32, 12i32)] {
            for dx in -half..=half {
                for dz in -half..=half {
                    let edge = dx.abs() == half || dz.abs() == half;
                    self.push_block(c[0] + dx, base_y + level, c[1] + dz, trim);
                    if edge {
                        self.push_block(c[0] + dx, base_y + level + 1, c[1] + dz, iron);
                        self.push_block(c[0] + dx, base_y + level + 2, c[1] + dz, Block::Glass);
                    }
                    self.push_block(c[0] + dx, base_y + level + 3, c[1] + dz, iron);
                }
            }
        }
        // Tapering shaft above the second platform.
        for y in 66..=height {
            let t = (y - 66) as f32 / (height - 66) as f32;
            let rad = (4.5 * (1.0 - t * 0.8)).round() as i32;
            for dx in -rad..=rad {
                for dz in -rad..=rad {
                    if dx * dx + dz * dz > rad * rad + 1 {
                        continue;
                    }
                    if dx.abs() == rad || dz.abs() == rad || y % 8 == 0 {
                        self.push_block(c[0] + dx, base_y + y, c[1] + dz, iron);
                    }
                }
            }
        }
        // Antenna spire.
        for y in height + 1..=height + 18 {
            self.push_block(c[0], base_y + y, c[1], if y > height + 14 { Block::RedTulip } else { iron });
        }
        self.pads.push((c[0] - 34, c[0] + 34, c[1] - 34, c[1] + 34, base_y - 1));
    }

    fn arc_de_triomphe(&mut self, c: [i32; 2]) {
        let g = self.wy;
        let w: i32 = 24;
        let d: i32 = 14;
        let h: i32 = 22;
        for dx in -w..=w {
            for dz in -d..=d {
                for y in 1..=h {
                    let edge = dx.abs() <= 3 && dz.abs() <= 3;
                    // Central arch opening through the monument.
                    let arch_open = edge && y <= 12 && (
                        ((dx as f32 / 3.4).powi(2) + (((y as f32 - 12.0) / 9.0).max(0.0)).powi(2)) <= 1.0
                    );
                    if arch_open {
                        continue;
                    }
                    let outer = dx.abs() == w || dz.abs() == d;
                    if outer || y == h || y == 1 {
                        let b = if y == h || y == 1 { Block::StoneBricks } else { Block::Sandstone };
                        self.push_block(c[0] + dx, g + y, c[1] + dz, b);
                    }
                }
            }
        }
        // Attic and cornice.
        for dx in -w + 1..=w - 1 {
            for dz in -d + 1..=d - 1 {
                self.push_block(c[0] + dx, g + h + 1, c[1] + dz, Block::StoneBricks);
            }
        }
        self.pads.push((c[0] - w - 12, c[0] + w + 12, c[1] - d - 12, c[1] + d + 12, g));
    }

    fn build_city(&mut self) {
        let cx = self.center[0];
        let cz = self.center[1];
        let g = self.wy;
        // Landmarks, at relative offsets from the city centre.
        let eiffel = [cx - 96, cz + 48];
        let arc = [cx + 190, cz - 150];
        let champ = [cx - 52, cz + 118];
        self.landmarks.push(("EIFFEL", eiffel, g));
        self.landmarks.push(("ARC", arc, g));
        self.eiffel_tower(eiffel, g);
        self.arc_de_triomphe(arc);
        // Champ de Mars: a formal lawn with gravel paths and trees, running
        // southeast from the tower toward the Seine.
        for dx in -30..=30 {
            for dz in -40..=40 {
                let x = champ[0] + dx;
                let z = champ[1] + dz;
                if self.river_dist(x as f32, z as f32) < self.river_w + 4.0 {
                    continue;
                }
                if dx.abs() <= 2 || dz.abs() == 38 {
                    self.push_block(x, g + 1, z, Block::Gravel);
                } else {
                    self.push_block(x, g + 1, z, Block::Grass);
                }
            }
        }
        for (i, dz) in [-34, -14, 8, 28].iter().enumerate() {
            for &dx in &[-24, 24] {
                self.tree(champ[0] + dx, champ[1] + dz, 0xC0FFEE + i as u64);
            }
        }
        // Star of avenues radiating from the Arc de Triomphe.
        let avenues: Vec<(f32, f32)> = (0..12)
            .map(|i| {
                let a = i as f32 / 12.0 * TAU + 0.26;
                (a.cos(), a.sin())
            })
            .collect();
        // Place Haussmann blocks on a street grid, skipping the river,
        // landmark plazas and avenue corridors.
        let mut k = 0u64;
        for ix in -4..=4i32 {
            for iz in -4..=4i32 {
                k += 1;
                let hx = cx + ix * 62;
                let hz = cz + iz * 62;
                let r = (((hx - cx).pow(2) + (hz - cz).pow(2)) as f32).sqrt();
                if r > CORE - 8.0 {
                    continue;
                }
                // Keep clear of the river corridor.
                if self.river_dist(hx as f32, hz as f32) < self.river_w + 22.0 {
                    continue;
                }
                // Keep the Eiffel/Champ de Mars and Arc plazas open.
                if (hx - eiffel[0]).abs() < 46 && (hz - eiffel[1]).abs() < 46 {
                    continue;
                }
                if (hx - champ[0]).abs() < 42 && (hz - champ[1]).abs() < 52 {
                    continue;
                }
                if (hx - arc[0]).abs() < 50 && (hz - arc[1]).abs() < 42 {
                    continue;
                }
                let w = 34 + (k % 3) as i32 * 4;
                let d = 26 + (k % 2) as i32 * 6;
                // Split each block into two buildings along x for a denser
                // street wall.
                for half in [-1i32, 1] {
                    let c = [hx + half * (w / 2 + 3), hz];
                    if self.river_dist(c[0] as f32, c[1] as f32) < self.river_w + 17.0 {
                        continue;
                    }
                    if (c[0] - eiffel[0]).abs() < 38 && (c[1] - eiffel[1]).abs() < 38 {
                        continue;
                    }
                    if (c[0] - champ[0]).abs() < 36 && (c[1] - champ[1]).abs() < 46 {
                        continue;
                    }
                    let floors = 4 + (hash2(c[0], c[1], 0x9A11) % 3) as i32;
                    self.building(c, w / 2, d, floors);
                }
            }
        }
        // Boulevard trees along the grid streets on both sides.
        for gx in -4..=4i32 {
            for i in 0..34 {
                let along = -CORE as i32 + 14 + i * 15;
                for &side in &[-1.0f32, 1.0] {
                    // north-south streets
                    let x = cx + gx * 62 + (side * 7.0) as i32;
                    let z = cz + along;
                    if ((x - cx).pow(2) + (z - cz).pow(2) as i32) < CORE as i32 * CORE as i32
                        && self.river_dist(x as f32, z as f32) > self.river_w + 4.0
                        && hash2(x, z, 0x7EE) % 3 != 0
                    {
                        self.tree(x, z, 0x7EE5);
                    }
                    // east-west streets
                    let z2 = cz + gx * 62 + (side * 7.0) as i32;
                    let x2 = cx + along;
                    if ((x2 - cx).pow(2) + (z2 - cz).pow(2) as i32) < CORE as i32 * CORE as i32
                        && self.river_dist(x2 as f32, z2 as f32) > self.river_w + 4.0
                        && hash2(x2, z2, 0x7EF) % 3 != 0
                    {
                        self.tree(x2, z2, 0x7EE6);
                    }
                }
            }
        }
        // Cafes / kiosks near the centre: small dark-green kiosks with striped
        // awnings.
        for (kx, kz) in [(-22, -84), (30, 70), (74, -34), (-110, -70)] {
            let c = [cx + kx, cz + kz];
            if self.river_dist(c[0] as f32, c[1] as f32) < self.river_w + 6.0 {
                continue;
            }
            for dx in -4..=4i32 {
                for dz in -3..=3i32 {
                    let edge = dx.abs() == 4 || dz.abs() == 3;
                    for y in 1..=4 {
                        if edge && !(y == 2 && (dx == 0 || dz == 0)) {
                            self.push_block(c[0] + dx, g + y, c[1] + dz, Block::SpruceWood);
                        }
                    }
                    if !edge {
                        self.push_block(c[0] + dx, g + 5, c[1] + dz, Block::SpruceWood);
                    }
                }
            }
            // Striped awning.
            for dx in -5..=5 {
                for dz in -4..=4 {
                    if ((dx + dz) & 1) == 0 {
                        self.push_block(c[0] + dx, g + 4, c[1] + dz, Block::RedTulip);
                    }
                }
            }
        }
    }

    fn river_dist(&self, x: f32, z: f32) -> f32 {
        dist_polyline(x, z, &self.river)
    }

    /// Ground height (top solid block) at a column including the river carve.
    fn ground_h(&self, x: f32, z: f32) -> f32 {
        let dx = x - self.center[0] as f32;
        let dz = z - self.center[1] as f32;
        let r = (dx * dx + dz * dz).sqrt();
        let wt = 1.0 - smooth(CORE, MERGE, r);
        if wt <= 0.0 {
            return crate::europe::height(x, z);
        }
        let wyf = self.wy as f32;
        let mut h = wyf + 1.0 + 0.8 * vnoise(x * 0.03, z * 0.03, 0x9A2);
        // Gentle rise toward the outer city edge and the Chaillot/Montmartre
        // style hill on the north-west side.
        h += 5.0 * smooth(CORE * 0.6, MERGE, r);
        let hx = x - self.center[0] as f32;
        let hz = z - self.center[1] as f32;
        let hill = (-(hx + 110.0).powi(2) - (hz - 40.0).powi(2)).exp() * 16.0
            + (-(hx - 40.0).powi(2) - (hz + 150.0).powi(2)).exp() * 14.0;
        h += hill * smooth(360.0, 80.0, r);
        // River channel: bed 3 blocks below the water surface, water at wy.
        let rd = self.river_dist(x, z);
        if rd < self.river_w + 5.0 {
            let bed = wyf - 3.0;
            let t = 1.0 - smooth(self.river_w - 3.0, self.river_w + 5.0, rd);
            h += (bed - h) * t;
        }
        // Flatten pads (buildings, plazas, tower base).
        for &(x0, x1, z0, z1, py) in &self.pads {
            if x >= x0 as f32 && x <= x1 as f32 && z >= z0 as f32 && z <= z1 as f32 {
                let edge = (x - x0 as f32)
                    .min(x1 as f32 - x)
                    .min(z - z0 as f32)
                    .min(z1 as f32 - z)
                    .max(0.0);
                let t = smooth(0.0, 4.0, edge);
                h += (py as f32 - h) * t;
            }
        }
        if wt < 1.0 {
            let eh = crate::europe::height(x, z);
            h = eh + (h - eh) * wt;
        }
        h
    }

    pub fn far_info(&self, x: f32, z: f32) -> Option<f32> {
        let dx = x - self.center[0] as f32;
        let dz = z - self.center[1] as f32;
        if dx * dx + dz * dz >= MERGE * MERGE {
            return None;
        }
        Some(self.ground_h(x, z))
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

    fn is_street(&self, wx: i32, wz: i32) -> bool {
        let rx = wx - self.center[0];
        let rz = wz - self.center[1];
        let r = ((rx * rx + rz * rz) as f32).sqrt();
        if r > CORE + 10.0 {
            return false;
        }
        // Grid avenues every 62 blocks, both axes.
        let gx = (rx.rem_euclid(62) - 31).abs();
        let gz = (rz.rem_euclid(62) - 31).abs();
        if gx <= 4 || gz <= 4 {
            return true;
        }
        // Diagonals radiating from the Arc de Triomphe.
        let ax = wx - (self.center[0] + 190);
        let az = wz - (self.center[1] - 150);
        let ad = (ax * ax + az * az) as f32;
        if ad < 420.0 * 420.0 {
            let ang = (az as f32).atan2(ax as f32);
            let k = (ang / (TAU / 12.0) - 0.26 / (TAU / 12.0)).round();
            let line = (ang - (k * TAU / 12.0 + 0.26)).abs();
            let dist = ad.sqrt() * line.sin();
            if line < 1.0 && dist <= 5.0 {
                return true;
            }
        }
        // Riverside quays.
        if self.river_dist(wx as f32, wz as f32) < self.river_w + 6.5 {
            return true;
        }
        false
    }

    /// Rewrite a chunk with the Paris region.
    pub fn apply(&self, d: &mut [u8], cx: i32, cz: i32) {
        use crate::world::CHUNK_SIZE;
        let cs = CHUNK_SIZE as i32;
        let wy = self.wy;
        for lx in 0..cs {
            for lz in 0..cs {
                let wx = cx * cs + lx;
                let wz = cz * cs + lz;
                let dx = wx as f32 - self.center[0] as f32;
                let dz = wz as f32 - self.center[1] as f32;
                let r = (dx * dx + dz * dz).sqrt();
                let wt = 1.0 - smooth(CORE, MERGE, r);
                if wt <= 0.0 {
                    continue;
                }
                let rd = self.river_dist(wx as f32, wz as f32);
                let water_top = if rd < self.river_w - 1.0 { wy } else { i32::MIN };
                let hf = self.ground_h(wx as f32, wz as f32);
                let h = hf.round() as i32;
                let on_street = water_top < 0 && self.is_street(wx, wz);
                let in_park = water_top < 0
                    && ((wx - (self.center[0] - 52)).abs() <= 30
                        && (wz - (self.center[1] + 118)).abs() <= 40);
                let grass = !on_street && !in_park && water_top < 0 && h >= wy;
                for y in 1..WORLD_HEIGHT as i32 {
                    let cur = d[(lx + lz * cs + y * cs * cs) as usize];
                    if y > h {
                        let nb = if water_top >= 0 && y <= water_top { Block::Water } else { Block::Air };
                        if cur != nb as u8 {
                            d[(lx + lz * cs + y * cs * cs) as usize] = nb as u8;
                        }
                    } else if y == h {
                        let top = if water_top >= 0 {
                            if h >= wy - 2 { Block::Gravel } else { Block::Clay }
                        } else if on_street {
                            if (wx + wz).rem_euclid(5) == 0 { Block::StoneBricks } else { Block::Gravel }
                        } else if in_park {
                            if (wx - (self.center[0] - 52)).abs() <= 2
                                || (wz - (self.center[1] + 118)).abs() == 38
                            {
                                Block::Gravel
                            } else {
                                Block::Grass
                            }
                        } else {
                            Block::Grass
                        };
                        d[(lx + lz * cs + y * cs * cs) as usize] = top as u8;
                    } else if y >= h - 3 {
                        d[(lx + lz * cs + y * cs * cs) as usize] = Block::Dirt as u8;
                    }
                }
                // A few flowers / grass tufts on plain grass outside the decor
                // map (the decor pass above ground still wins for structures).
                if grass && !self.decor.contains_key(&(cx, cz)) {
                    let rv = hash2(wx, wz, 0x6A4) % 100;
                    if rv < 5 {
                        d[(lx + lz * cs + (h + 1) * cs * cs) as usize] = Block::TallGrass as u8;
                    } else if rv < 7 {
                        d[(lx + lz * cs + (h + 1) * cs * cs) as usize] = Block::Poppy as u8;
                    }
                }
            }
        }
        // Apply the decor pass (buildings, tower, trees, kiosks). Each block
        //'s y is shifted by the terrain blend delta at its column.
        if let Some(list) = self.decor.get(&(cx, cz)) {
            for &(x, y, z, b) in list {
                let dx = x as f32 - self.center[0] as f32;
                let dz = z as f32 - self.center[1] as f32;
                let r = (dx * dx + dz * dz).sqrt();
                let wt = 1.0 - smooth(CORE, MERGE, r);
                let mut y = y;
                if wt < 1.0 && wt > 0.0 {
                    let vh = self.ground_h_local(x, z);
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
                d[lx + lz * cs as usize + y as usize * cs as usize * cs as usize] = b;
            }
        }
    }

    /// Local (unblended) ground height, used for shifting decor after blend.
    fn ground_h_local(&self, x: i32, z: i32) -> f32 {
        let xf = x as f32;
        let zf = z as f32;
        let dx = xf - self.center[0] as f32;
        let dz = zf - self.center[1] as f32;
        let r = (dx * dx + dz * dz).sqrt();
        let wyf = self.wy as f32;
        let mut h = wyf + 1.0 + 0.8 * vnoise(xf * 0.03, zf * 0.03, 0x9A2);
        h += 5.0 * smooth(CORE * 0.6, MERGE, r);
        let hill = (-(dx + 110.0).powi(2) - (dz - 40.0).powi(2)).exp() * 16.0
            + (-(dx - 40.0).powi(2) - (dz + 150.0).powi(2)).exp() * 14.0;
        h += hill * smooth(360.0, 80.0, r);
        let rd = self.river_dist(xf, zf);
        if rd < self.river_w + 5.0 {
            let bed = wyf - 3.0;
            let t = 1.0 - smooth(self.river_w - 3.0, self.river_w + 5.0, rd);
            h += (bed - h) * t;
        }
        for &(x0, x1, z0, z1, py) in &self.pads {
            if xf >= x0 as f32 && xf <= x1 as f32 && zf >= z0 as f32 && zf <= z1 as f32 {
                let edge = (xf - x0 as f32)
                    .min(x1 as f32 - xf)
                    .min(zf - z0 as f32)
                    .min(z1 as f32 - zf)
                    .max(0.0);
                let t = smooth(0.0, 4.0, edge);
                h += (py as f32 - h) * t;
            }
        }
        h
    }
}