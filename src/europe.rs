//! Continental "Europe" terrain model for the world around and beyond the
//! hand-built Swiss regions.
//!
//! Real Switzerland sits inside the Alps, with the Mediterranean / Atlantic
//! coast far away. This module builds that shape procedurally:
//!  * a continuous east-west Alpine mountain belt passing through the
//!    Interlaken and Zermatt regions (ridged multifractal noise, no lone cones),
//!  * a gentle saddle around the two hand-built regions so they merge into the
//!    surrounding foothills instead of sitting in a hard circular bubble,
//!  * rolling foothills and plains further out,
//!  * an irregular coastline and open sea several kilometres to the south
//!    (Mediterranean) and further to the north (North Sea / Atlantic).
//!
//! The same height function feeds the chunk post-pass (`apply_chunk`), the
//! far-LOD horizon, the continental backdrop mesh and the minimap, so every
//! view agrees. `VOXEL_NO_EUROPE=1` disables the chunk rewrite.

use crate::world::{Block, CHUNK_SIZE, SEA_LEVEL, WORLD_HEIGHT};
use std::sync::OnceLock;

// Interlaken valley site (where the pond scene lands) and Zermatt site.
pub const SITE_A: [f32; 2] = [-136.0, -102.0];
pub const SITE_B: [f32; 2] = [509.0, -379.0];
/// Hand-built region #3 (Paris) at its real geographic spot on the world map.
pub const SITE_PARIS: [i32; 2] = [-7345, -2678];

fn site_a() -> [f32; 2] {
    SITE_A
}

// Belt axis through the two Swiss sites (midpoint + unit direction).
const MID: [f32; 2] = [294.0, -249.0];
const UX: f32 = 0.856_3;
const UZ: f32 = -0.516_5;
const VX: f32 = 0.516_5;
const VZ: f32 = 0.856_3;

fn hashf(x: f32, z: f32, seed: u64) -> f32 {
    let mut h = (x as i64 as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (z as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB2F)
        ^ seed;
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^= h >> 33;
    (h & 0xFFFFFF) as f32 / 0xFFFFFF as f32
}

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

/// Signed distance helper: positive south (Mediterranean side), positive
/// north (Atlantic side) in the `across` coordinate.
fn belt_coords(x: f32, z: f32) -> (f32, f32) {
    let dx = x - MID[0];
    let dz = z - MID[1];
    let along = dx * UX + dz * UZ;
    let across = dx * VX + dz * VZ;
    (along, across)
}

fn dist_to_sites(x: f32, z: f32) -> f32 {
    let da = ((x - SITE_A[0]).powi(2) + (z - SITE_A[1]).powi(2)).sqrt();
    let db = ((x - SITE_B[0]).powi(2) + (z - SITE_B[1]).powi(2)).sqrt();
    da.min(db)
}

/// Continental terrain height in game y coordinates (top solid block).
/// Sea cells return a value below `SEA_LEVEL`.
pub fn height(x: f32, z: f32) -> f32 {
    let (along, across) = belt_coords(x, z);
    let dmin = dist_to_sites(x, z);

    // Rolling lowland base. Near the two Swiss regions it sits just above the
    // local valley water level (Interlaken lake at y~156, Zermatt at y~160) so
    // the hand-built scenes blend into foothills that match their floor.
    let hills = 8.0 * (0.5 + 0.5 * vnoise(x * 0.0022, z * 0.0022, 0xE55))
        + 4.0 * (0.5 + 0.5 * vnoise(x * 0.0055 + 3.0, z * 0.0055, 0xF11));
    let lift = 17.0 * smooth(620.0, 180.0, dmin);
    let mut h = SEA_LEVEL as f32 + 4.0 + hills + lift
        + 1.6 * vnoise(x * 0.02, z * 0.02, 0xF66);

    // Continuous Alpine belt along the east-west axis: ridged multifractal
    // noise so peaks join into a connected range instead of lone cones.
    // Meander the belt axis slowly so the chain bends like a real range.
    let across_w = across + 380.0 * vnoise(along * 0.00042, 1.5, 0x999);
    let band = (1.0 - (across_w / 2300.0).abs()).clamp(0.0, 1.0);
    let belt_env = smooth(0.0, 0.5, band);
    let along_end = 1.0 - smooth(3200.0, 5600.0, along.abs());
    // Gentle saddle around the hand-built regions: mountains start beyond the
    // valley rim and build up over a few hundred blocks.
    // The saddle is elongated along the belt axis so valleys run along the
    // range instead of the sites sitting in a circular bowl.
    let sa = site_a();
    let sdx = x - sa[0];
    let sdz = z - sa[1];
    let s_along = (sdx * UX + sdz * UZ) / 1.7;
    let s_across = sdx * VX + sdz * VZ;
    let d_ell = (s_along * s_along + s_across * s_across).sqrt();
    let saddle = 0.10 + 0.90 * smooth(240.0, 800.0, d_ell.min(dmin));
    // Rolling foothill relief on the foreland (kept away from the two Swiss
    // sites so their valley floors stay calm).
    let fore = smooth(260.0, 900.0, dmin);
    if fore > 0.0 {
        let fh = 0.5 + 0.5 * vnoise(x * 0.0017, z * 0.0017, 0xF0A);
        let fr = 1.0 - vnoise(x * 0.0029, z * 0.0029, 0xF0B).abs();
        h += fore * (10.0 + 34.0 * fh * fr);
    }
    if belt_env > 0.0 && along_end > 0.0 && saddle > 0.0 {
        let r1 = 1.0 - vnoise(along * 0.00075 + 3.1, across_w * 0.00095, 0xA11).abs();
        let r2 = 1.0 - vnoise(along * 0.0019, across_w * 0.0023 + 5.3, 0xB22).abs();
        let r3 = 1.0 - vnoise(along * 0.0046, across_w * 0.0051 + 1.7, 0xC33).abs();
        let ridge = 0.52 * r1 + 0.30 * r2 + 0.18 * r3;
        let peaks = ridge.powf(1.75);
        // Vary range height along the belt so it has high massifs and lower
        // passes, like the real chain.
        let massif = 0.64 + 0.36 * (0.5 + 0.5 * vnoise(along * 0.0005, 2.0, 0xD44));
        let amp = 188.0 * massif * belt_env * along_end * saddle;
        h += amp * peaks;
        // Craggy detail on the slopes.
        h += 12.0 * belt_env * saddle * along_end * vnoise(x * 0.012, z * 0.012, 0xC4A6);
    }

    // Subsidence towards the distant sea. Irregular coastlines: the coast
    // distance is pushed in and out by noise so bays and peninsulas form.
    let coast_n = 34.0 * vnoise(along * 0.0016, 7.7, 0x717)
        + 18.0 * vnoise(along * 0.0042, 3.3, 0x818);
    let south = across.max(0.0) + coast_n;
    let north = (-across).max(0.0) - coast_n;
    let ends = along.abs() + 0.7 * coast_n;
    let mut sub = smooth(3000.0, 4300.0, south);
    sub = sub.max(smooth(4200.0, 5600.0, north));
    sub = sub.max(smooth(4700.0, 6200.0, ends));
    if sub > 0.0 {
        let floor = SEA_LEVEL as f32 - 42.0;
        h += (floor - h) * sub;
    }
    // Beyond the detailed Alpine model the whole-Earth map takes over: its
    // continents, deserts and coastlines replace the local shape (the Swiss
    // regions sit at the same geographic spot, so the two line up).
    let wm_w = smooth(1900.0, 3600.0, dmin);
    if wm_w > 0.0 {
        let wm = crate::worldmap::terrain_height(x, z);
        h += (wm - h) * wm_w;
    }
    h
}

/// (height, is_water, top block) for a world column, used by the far LOD,
/// the continental backdrop mesh and the minimap.
pub fn sample(wx: i32, wz: i32) -> (i16, bool, u8) {
    let h = height(wx as f32, wz as f32);
    let hi = h.round() as i32;
    if hi < SEA_LEVEL {
        (SEA_LEVEL as i16, true, Block::Water as u8)
    } else {
        let bt = top_block(hi as f32, wx, wz);
        (hi as i16, false, bt as u8)
    }
}

pub fn top_block(h: f32, wx: i32, wz: i32) -> Block {
    // Far from the Swiss Alps the whole-Earth map decides the surface type
    // (deserts, tundra, distant ranges).
    let dmin = dist_to_sites(wx as f32, wz as f32);
    if dmin > 3600.0 {
        return match crate::worldmap::surface_kind(h, wx as f32, wz as f32) {
            0 => Block::Sand,
            1 => Block::Sand,
            3 => Block::Stone,
            4 => Block::Snow,
            _ => Block::Grass,
        };
    }
    let n = vnoise(wx as f32 * 0.045, wz as f32 * 0.045, 0x5A0);
    let n2 = vnoise(wx as f32 * 0.014, wz as f32 * 0.014, 0x5A1);
    if h > 224.0 + n * 14.0 + n2 * 12.0 {
        Block::Snow
    } else if h > 186.0 + n * 10.0 + n2 * 8.0 {
        Block::Stone
    } else if h <= SEA_LEVEL as f32 + 1.5 {
        Block::Sand
    } else {
        Block::Grass
    }
}

/// Rewrite a chunk to the continental terrain (used for every chunk outside
/// the hand-built Swiss regions, before the region post-passes blend on top).
pub fn apply_chunk(d: &mut [u8], cx: i32, cz: i32) {
    if std::env::var("VOXEL_NO_EUROPE").is_ok() {
        return;
    }
    let cs = CHUNK_SIZE as i32;
    for lx in 0..cs {
        for lz in 0..cs {
            let wx = cx * cs + lx;
            let wz = cz * cs + lz;
            let hf = height(wx as f32, wz as f32);
            let h = hf.round() as i32;
            let water_top = if h < SEA_LEVEL { SEA_LEVEL } else { i32::MIN };
            let top = top_block(hf, wx, wz);
            for y in 1..WORLD_HEIGHT as i32 {
                let nb = if y > h {
                    if water_top >= 0 && y <= water_top {
                        Block::Water
                    } else {
                        Block::Air
                    }
                } else if y == h {
                    if water_top >= 0 {
                        if h >= SEA_LEVEL - 3 {
                            Block::Sand
                        } else {
                            Block::Gravel
                        }
                    } else {
                        top
                    }
                } else if y >= h - 3 {
                    if h < SEA_LEVEL + 2 {
                        Block::Sand
                    } else if top == Block::Snow || top == Block::Stone {
                        Block::Stone
                    } else {
                        Block::Dirt
                    }
                } else {
                    Block::Stone
                };
                d[(lx + lz * cs + y * cs * cs) as usize] = nb as u8;
            }
        }
    }
}

/// Scatter deterministic ground cover and conifers on the continental terrain
/// after `apply_chunk`, so the foothills and plains are not bare. Keeps every
/// block inside the chunk (trees near the border are skipped).
pub fn decorate(d: &mut [u8], cx: i32, cz: i32) {
    if std::env::var("VOXEL_NO_EUROPE").is_ok() {
        return;
    }
    let cs = CHUNK_SIZE as i32;
    let idx = |lx: i32, y: i32, lz: i32| -> usize {
        (lx + lz * cs + y * cs * cs) as usize
    };
    let mut trees: Vec<(i32, i32, i32, u64)> = Vec::new();
    for lz in 3..cs - 3 {
        for lx in 3..cs - 3 {
            let wx = cx * cs + lx;
            let wz = cz * cs + lz;
            let hf = height(wx as f32, wz as f32);
            let h = hf.round() as i32;
            if h <= SEA_LEVEL + 1 || h > 186 {
                continue;
            }
            // Only on grass tops (skip stone/snow/sand).
            if top_block(hf, wx, wz) != Block::Grass {
                continue;
            }
            if d[idx(lx, h, lz)] != Block::Grass as u8 || d[idx(lx, h + 1, lz)] != Block::Air as u8 {
                continue;
            }
            let r = hashf(wx as f32, wz as f32, 0x7EE);
            let i = (r * 1_000_000.0) as u64;
            // Regional forest cover: wooded belts (noise-driven) are dense,
            // open plains and meadows sparse so continents read as forests,
            // clearings and farmland instead of an even scattering.
            let forest = 0.5 + 0.5 * vnoise(wx as f32 * 0.0011 + 3.0, wz as f32 * 0.0011, 0xF01);
            let dense = forest > 0.58;
            let dens = if hf > 170.0 { 30 } else if dense { 16 } else { 85 };
            // Distant regions mix in broadleaf trees (oak/birch) for variety.
            let far = wx.abs() > 2600 || wz.abs() > 2600;
            let broadleaf = far && forest > 0.48 && hf < 175.0 && (wx + wz) % 3 != 0;
            if i % dens == 0 {
                trees.push((lx, lz, h, i | ((broadleaf as u64) << 62)));
                continue;
            }
            let g = i % 100;
            if g < 9 {
                d[idx(lx, h + 1, lz)] = Block::TallGrass as u8;
            } else if g < 12 {
                let f = match (i >> 8) % 8 {
                    0 => Block::Poppy,
                    1 => Block::Cornflower,
                    2 => Block::Dandelion,
                    3 => Block::OxeyeDaisy,
                    4 => Block::RedTulip,
                    5 => Block::Allium,
                    6 => Block::AzureBluet,
                    _ => Block::OxeyeDaisy,
                };
                d[idx(lx, h + 1, lz)] = f as u8;
            } else if g < 15 && dense {
                d[idx(lx, h + 1, lz)] = Block::Fern as u8;
            }
        }
    }
    for (lx, lz, g, i) in trees {
        let broad = (i >> 62) & 1 == 1;
        let trunk = if broad { 4 + (i % 3) as i32 } else { 4 + (i % 3) as i32 };
        let log = if broad && (i >> 5) % 3 == 0 { Block::BirchWood } else if broad { Block::Wood } else { Block::SpruceWood };
        for dy in 1..=trunk {
            if g + dy < WORLD_HEIGHT as i32 {
                d[idx(lx, g + dy, lz)] = log as u8;
            }
        }
        let top = g + trunk;
        let leaf = if broad {
            if (i >> 5) % 3 == 0 { Block::BirchLeaves } else { Block::Leaves }
        } else {
            Block::SpruceLeaves
        };
        if broad {
            // Rounded broadleaf canopy.
            for dy in -2..=1i32 {
                let rad: i32 = if dy >= 0 { 2 } else { 3 };
                for dx in -rad..=rad {
                    for dz in -rad..=rad {
                        if dx * dx + dz * dz > rad * rad + 1 {
                            continue;
                        }
                        if dx == 0 && dz == 0 && dy <= 0 {
                            continue;
                        }
                        if hashf((lx + dx) as f32, (lz + dz) as f32, (i & 0xFFFF) + dy as u64) > 0.78 {
                            continue;
                        }
                        let nx = lx + dx;
                        let nz = lz + dz;
                        let y = top + dy;
                        if nx < 0 || nz < 0 || nx >= cs || nz >= cs || y >= WORLD_HEIGHT as i32 {
                            continue;
                        }
                        let cell = idx(nx, y, nz);
                        if d[cell] == Block::Air as u8 || d[cell] == Block::TallGrass as u8 {
                            d[cell] = leaf as u8;
                        }
                    }
                }
            }
            continue;
        }
        for k in 0..4i32 {
            let rad = 2 - (k / 2);
            let y = top + 1 - k;
            if y >= WORLD_HEIGHT as i32 {
                continue;
            }
            for dx in -rad..=rad {
                for dz in -rad..=rad {
                    if dx == 0 && dz == 0 && k < 3 {
                        continue;
                    }
                    if dx.abs() == rad && dz.abs() == rad && hashf((lx + dx) as f32, (lz + dz) as f32, i & 0xFFFF) > 0.6 {
                        continue;
                    }
                    let nx = lx + dx;
                    let nz = lz + dz;
                    if nx < 0 || nz < 0 || nx >= cs || nz >= cs {
                        continue;
                    }
                    let cell = idx(nx, y, nz);
                    if d[cell] == Block::Air as u8 || d[cell] == Block::TallGrass as u8 {
                        d[cell] = Block::SpruceLeaves as u8;
                    }
                }
            }
        }
        let ty = top + 1;
        if ty < WORLD_HEIGHT as i32 {
            d[idx(lx, ty, lz)] = Block::SpruceLeaves as u8;
        }
    }
}

/// Cached convenience: whether Europe rewriting is enabled.
pub fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("VOXEL_NO_EUROPE").is_err())
}