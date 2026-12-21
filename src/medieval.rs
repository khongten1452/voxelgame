//! Imported region: the "Medieval City" Minecraft save.
//!
//! A harbour town with a twin-spired Gothic cathedral, palace, canal quarter,
//! docks, ships and farms, originally built in a Minecraft Java world. The
//! builder (`tools/import_mc_city.py`) exported the visible block shell of the
//! built area into `assets/medieval_city.bin`; this module decodes it at
//! startup and drops it onto a coastal spot on the whole-Earth map, where it is
//! applied as a deterministic chunk post-pass like the other hand-built
//! regions. Everything is mapped onto the game's Stratum block palette (dark
//! oak, slate and wool were added for the timber framing, roofs and sails).
//!
//! The asset is a zlib stream (little-endian):
//!   "MCRG", u16 version, i16 crop_x0, crop_z0, u16 crop_w, crop_h, u16 y0, y1,
//!   u16 palette_len, u16[palette_len] game block ids, u32 column_count,
//!   then per column: u16 x, u16 z (crop relative), u16 n,
//!   n Ã— (u8 dy, u8 palette index) with y ascending (dy = gap from previous y,
//!   first entry relative to y0). Minecraft y maps to game y = mc y + 64.
//!
//! Placement: the built town sits in the north-west of the export crop, the
//! harbour and open sea in the east and south and the farms to the south-west.
//! The city ground (MC y=64) is laid at game y 128, the sea surface (MC y=62)
//! exactly at SEA_LEVEL. The export is sunken into the coast: inside the crop
//! the imported ground/water replaces the continental terrain, and a blend
//! band around the crop morphs it into the surrounding land (including an
//! all-sea zone to the east and south where the land stops at x>400 or z>300
//! of the crop, matching the open bay of the original).

use crate::world::{Block, CHUNK_SIZE, SEA_LEVEL, WORLD_HEIGHT};
use std::collections::HashMap;
use std::io::Read;

/// Minecraft y -> game y (same +64 shift as the Vanilla terrain import).
const MC_Y_OFFSET: i32 = 64;
/// Game y of the city street level (MC y=64).
const WY: i32 = SEA_LEVEL + 2;
/// Blend band around the exported crop where the town sinks into the
/// surrounding continental terrain.
const MERGE: f32 = 220.0;
/// Site: Patras, Greece (21.73E, 38.25N) at the mouth of the Gulf of
/// Corinth on the whole-Earth map: the town sits on the coast with open sea
/// to the west and south-east (matching the original bay).
pub const SITE_MEDIEVAL: [i32; 2] = [17849, 11115];

#[derive(Clone)]
pub struct Medieval {
    pub center: [i32; 2],
    /// Game y of the city street level (flat harbour floor).
    pub wy: i32,
    /// Crop origin on the world (top-left corner).
    origin: [i32; 2],
    w: i32,
    h: i32,
    /// Shell blocks grouped by chunk (chunk coord -> entries).
    chunk_blocks: HashMap<(i32, i32), Vec<(u16, u16, u16, u8)>>,
    /// Per chunk: the highest imported block placed in the chunk (used by the
    /// far-LOD heightmap so skyline silhouettes read from far away).
    chunk_top: HashMap<(i32, i32), i16>,
    /// Per crop cell: top solid surface y (game y) of the column, or -1 if the
    /// column is empty / sea-only.
    ground: Vec<i16>,
    /// Per crop cell: water surface y (game y), or -1 for dry columns.
    water: Vec<i16>,
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash2(x: i32, z: i32, seed: u64) -> u64 {
    let mut h = (x as i64 as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (z as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB2F)
        ^ seed;
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^= h >> 33;
    h
}

fn rd_u16(d: &[u8], o: &mut usize) -> u16 {
    let v = u16::from_le_bytes([d[*o], d[*o + 1]]);
    *o += 2;
    v
}

fn rd_i16(d: &[u8], o: &mut usize) -> i16 {
    let v = i16::from_le_bytes([d[*o], d[*o + 1]]);
    *o += 2;
    v
}

fn rd_u32(d: &[u8], o: &mut usize) -> u32 {
    let v = u32::from_le_bytes([d[*o], d[*o + 1], d[*o + 2], d[*o + 3]]);
    *o += 4;
    v
}

impl Medieval {
    pub fn design(_pond_center: [i32; 2]) -> Option<Medieval> {
        let raw = include_bytes!("../assets/medieval_city.bin");
        let mut decoder = flate2::read::ZlibDecoder::new(&raw[..]);
        let mut d = Vec::new();
        decoder.read_to_end(&mut d).ok()?;
        if d.len() < 24 || &d[0..4] != b"MCRG" {
            eprintln!("[medieval] bad asset header");
            return None;
        }
        let mut o = 4usize;
        let _ver = rd_u16(&d, &mut o);
        let _crop_x0 = rd_i16(&d, &mut o) as i32;
        let _crop_z0 = rd_i16(&d, &mut o) as i32;
        let w = rd_u16(&d, &mut o) as i32;
        let h = rd_u16(&d, &mut o) as i32;
        let y0 = rd_u16(&d, &mut o) as i32;
        let _y1 = rd_u16(&d, &mut o);
        let pal_len = rd_u16(&d, &mut o) as usize;
        let mut pal = Vec::with_capacity(pal_len);
        for _ in 0..pal_len {
            pal.push(rd_u16(&d, &mut o) as u8);
        }
        let ncols = rd_u32(&d, &mut o) as usize;

        let ncell = (w * h) as usize;
        let mut ground = vec![-1i16; ncell];
        let mut water = vec![-1i16; ncell];
        let mut chunk_blocks: HashMap<(i32, i32), Vec<(u16, u16, u16, u8)>> = HashMap::new();
        let mut chunk_top: HashMap<(i32, i32), i16> = HashMap::new();
        // The crop's north-west corner is placed so the cathedral and the old
        // town street grid (around crop cell (360, 140)) sit on the region
        // centre.
        let origin = [SITE_MEDIEVAL[0] - 360, SITE_MEDIEVAL[1] - 140];
        let mut blocks = 0usize;

        for _ in 0..ncols {
            if o + 6 > d.len() {
                break;
            }
            let cx = rd_u16(&d, &mut o) as i32;
            let cz = rd_u16(&d, &mut o) as i32;
            let n = rd_u16(&d, &mut o) as usize;
            if cx >= w || cz >= h {
                o += n * 2;
                continue;
            }
            let mut prev = y0;
            let ci = (cz * w + cx) as usize;
            // The lowest solid block of the column is its natural ground
            // surface (the export keeps only the visible shell plus the
            // topmost natural ground block per column).
            let mut floor_y = i32::MAX;
            let mut water_top = -1i32;
            let wx = origin[0] + cx;
            let wz = origin[1] + cz;
            let key = (wx >> 4, wz >> 4);
            let mut entries: Vec<(u16, u16, u16, u8)> = Vec::new();
            for _ in 0..n {
                if o + 2 > d.len() {
                    break;
                }
                let dy = d[o] as i32;
                let pi = d[o + 1] as usize;
                o += 2;
                prev += dy;
                let gy = prev + MC_Y_OFFSET;
                if gy < 1 || gy >= WORLD_HEIGHT as i32 {
                    continue;
                }
                let block = if pi < pal.len() { pal[pi] } else { Block::Stone as u8 };
                if block == Block::Air as u8 {
                    continue;
                }
                if block == Block::Water as u8 {
                    water_top = water_top.max(gy);
                    continue;
                }
                entries.push(((wx & 15) as u16, (wz & 15) as u16, gy as u16, block));
                if gy < floor_y {
                    floor_y = gy;
                }
                let e = chunk_top.entry(key).or_insert(0);
                if gy as i16 > *e {
                    *e = gy as i16;
                }
                blocks += 1;
            }
            if !entries.is_empty() {
                chunk_blocks.entry(key).or_default().extend(entries);
                // The city floor is MC y=64-ish; plant the ground directly
                // under it so imported blocks never hang in the air.
                ground[ci] = floor_y.min(WY) as i16;
            }
            if water_top >= 0 {
                water[ci] = water_top as i16;
            }
        }
        eprintln!(
            "[medieval] decoded {} columns, {} shell blocks palette {} crop {}x{} at ({}, {})",
            ncols, blocks, pal.len(), w, h, origin[0], origin[1]
        );
        Some(Medieval {
            center: SITE_MEDIEVAL,
            wy: WY,
            origin,
            w,
            h,
            chunk_blocks,
            chunk_top,
            ground,
            water,
        })
    }

    pub fn wy(&self) -> i32 {
        self.wy
    }

    /// Where to stand when teleporting: by the gate tower on the south side
    /// of the old town, looking north across the rooftops at the cathedral
    /// spires.
    pub fn spawn_target(&self) -> [f32; 2] {
        // On the open square at the west end of the old town, looking
        // east-north-east at the cathedral spires across the roofs.
        [self.center[0] as f32 - 321.5, self.center[1] as f32 + 94.5]
    }

    /// Initial view (yaw, pitch) at the spawn target.
    pub fn spawn_look() -> (f32, f32) {
        (1.85, 0.30)
    }

    /// True inside the crop rectangle (the imported map overwrites terrain).
    pub fn contains(&self, wx: i32, wz: i32) -> bool {
        let lx = wx - self.origin[0];
        let lz = wz - self.origin[1];
        lx >= 0 && lx < self.w && lz >= 0 && lz < self.h
    }

    /// The original Minecraft bay waters: everything east of the harbour wall
    /// (crop x > 480) or south of the town/headland (crop z > 470). The
    /// exported crop is all land there; these cells become sea out to the
    /// blend band.
    fn bay_water(lx: f32, lz: f32) -> bool {
        lx > 480.0 || lz > 470.0
    }

    /// Natural (un-blended) column of the town at world (x, z): (ground top
    /// height, water surface top [0 if dry], top block of the ground).
    fn cell(&self, lx: f32, lz: f32) -> (f32, i32, Block) {
        let cx = lx.floor() as i32;
        let cz = lz.floor() as i32;
        // Outside the crop the map continues as open bay to the east/south
        // and as continental land elsewhere.
        let inside = cx >= 0 && cx < self.w && cz >= 0 && cz < self.h;
        if !inside {
            if Self::bay_water(lx, lz) {
                let bed = SEA_LEVEL - 12;
                return (bed as f32, SEA_LEVEL, Block::Sand);
            }
            let (eh, ew, _) = crate::europe::sample(self.origin[0] + cx, self.origin[1] + cz);
            if ew {
                return ((SEA_LEVEL - 12) as f32, SEA_LEVEL, Block::Sand);
            }
            return (
                eh as f32,
                0,
                crate::europe::top_block(eh as f32, self.origin[0] + cx, self.origin[1] + cz),
            );
        }
        let ci = (cz * self.w + cx) as usize;
        let wtop = self.water[ci] as i32;
        let g = self.ground[ci] as i32;
        if wtop > 0 && g < 0 {
            // Open sea / harbour water column (only water exported): water
            // surface and a sand bed.
            let bed = (wtop - 9).max(8);
            (bed as f32, wtop, Block::Sand)
        } else if wtop > 0 && g >= 0 && g >= wtop {
            // Solid structure standing at/above the water (quay, ship, dock).
            (g as f32, 0, Block::StoneBricks)
        } else if wtop > 0 && g >= 0 {
            // Floor with water on top: a sea-level dock floor or a canal /
            // basin in the built town.
            let gt = if wtop <= SEA_LEVEL { g.min(WY) } else { g.min(WY).max(WY - 2) };
            (gt as f32, wtop, Block::StoneBricks)
        } else if g >= 0 {
            (g as f32, 0, Block::Grass)
        } else if Self::bay_water(lx, lz) {
            // Empty column inside the crop: bay south/east.
            let bed = SEA_LEVEL - 12;
            (bed as f32, SEA_LEVEL, Block::Sand)
        } else {
            (WY as f32, 0, Block::Grass)
        }
    }

    /// Region column at world (x, z) with the outer blend to the continental
    /// terrain. Returns (ground top height, water surface top [0 if dry],
    /// ground top block, blend weight of the imported town 0..1).
    fn sample(&self, x: f32, z: f32) -> Option<(f32, i32, Block, f32)> {
        let lx = x - self.origin[0] as f32;
        let lz = z - self.origin[1] as f32;
        // distance outside the crop rectangle
        let ox = if lx < 0.0 { -lx } else if lx > self.w as f32 { lx - self.w as f32 } else { 0.0 };
        let oz = if lz < 0.0 { -lz } else if lz > self.h as f32 { lz - self.h as f32 } else { 0.0 };
        let outside = (ox * ox + oz * oz).sqrt();
        if outside >= MERGE {
            return None;
        }
        let (rh, wt, top) = self.cell(lx, lz);
        if outside <= 0.0 {
            return Some((rh, wt, top, 1.0));
        }
        // Blend to the surrounding terrain: land rising out of the bay.
        let eh = crate::europe::height(x, z);
        let bw = smooth(0.0, MERGE, outside);
        // The outlying bay is sea all through the band; everything else rises
        // towards the continental land height.
        let bay = Self::bay_water(lx, lz);
        let eh = if bay {
            // keep it sea, deepening slightly away from the town
            SEA_LEVEL as f32 - 8.0 - 10.0 * bw
        } else {
            eh
        };
        let h = rh + (eh - rh) * bw;
        let wt_final = if bay {
            SEA_LEVEL
        } else if wt > 0 && h >= wt as f32 - 0.5 {
            // The ground rose above the imported water top: dry land.
            0
        } else {
            wt
        };
        let top = if bay { Block::Sand } else if h <= SEA_LEVEL as f32 + 1.0 && wt_final == 0 && eh < SEA_LEVEL as f32 + 3.0 {
            Block::Sand
        } else {
            top
        };
        Some((h, wt_final, top, 1.0 - bw))
    }

    pub fn far_info(&self, x: f32, z: f32) -> Option<f32> {
        self.sample(x, z).map(|(h, _, _, _)| h)
    }

    /// Far-LOD override: true if the column should render as water.
    pub fn far_is_water(&self, x: f32, z: f32) -> bool {
        self.sample(x, z).map_or(false, |(_, wt, _, _)| wt > 0)
    }

    /// Highest imported block in a chunk (for the far skyline), if any.
    pub fn chunk_skyline(&self, cx: i32, cz: i32) -> Option<i16> {
        self.chunk_top.get(&(cx, cz)).copied()
    }

    pub fn chunk_touched(&self, cx: i32, cz: i32) -> bool {
        let x0 = cx * CHUNK_SIZE as i32;
        let z0 = cz * CHUNK_SIZE as i32;
        let x1 = x0 + 15;
        let z1 = z0 + 15;
        let ox0 = self.origin[0];
        let oz0 = self.origin[1];
        let dx = if x1 < ox0 {
            ox0 - x1
        } else if x0 > ox0 + self.w {
            x0 - (ox0 + self.w)
        } else {
            0
        };
        let dz = if z1 < oz0 {
            oz0 - z1
        } else if z0 > oz0 + self.h {
            z0 - (oz0 + self.h)
        } else {
            0
        };
        (dx as f32).hypot(dz as f32) < MERGE + 16.0
    }

    /// Rewrite a chunk with the imported Medieval City.
    pub fn apply(&self, d: &mut [u8], cx: i32, cz: i32) {
        let cs = CHUNK_SIZE as i32;
        let layer = (cs * cs) as usize;
        for lx in 0..cs {
            for lz in 0..cs {
                let wx = cx * cs + lx;
                let wz = cz * cs + lz;
                let Some((hf, wtop, top, wt)) = self.sample(wx as f32, wz as f32) else {
                    continue;
                };
                let h = hf.round().clamp(1.0, WORLD_HEIGHT as f32 - 1.0) as i32;
                let under = wtop > 0 && h < wtop;
                let top_b = if under && h >= wtop - 2 {
                    Block::Sand
                } else {
                    top
                };
                for y in 1..WORLD_HEIGHT as i32 {
                    let idx = lx as usize + lz as usize * cs as usize + y as usize * layer;
                    let nb = if y > h {
                        if under && y <= wtop {
                            Block::Water
                        } else {
                            Block::Air
                        }
                    } else if y == h {
                        top_b
                    } else if y >= h - 3 {
                        if h < SEA_LEVEL + 1 {
                            Block::Sand
                        } else if top_b == Block::StoneBricks {
                            Block::Stone
                        } else {
                            Block::Dirt
                        }
                    } else {
                        Block::Stone
                    };
                    d[idx] = nb as u8;
                }
                // Decorative grass tufts / flowers on the imported ground away
                // from the town floor (wild meadow).
                if !under && wt > 0.5 && top_b == Block::Grass && h > SEA_LEVEL + 1 && h < WY - 1 {
                    let rv = (hash2(wx, wz, 0x6C1) & 0xFF) as u32;
                    if rv < 28 {
                        let iy = (h + 1) as usize;
                        if iy < WORLD_HEIGHT as usize {
                            d[lx as usize + lz as usize * cs as usize + iy * layer] = Block::TallGrass as u8;
                        }
                    } else if rv < 36 {
                        let iy = (h + 1) as usize;
                        if iy < WORLD_HEIGHT as usize {
                            d[lx as usize + lz as usize * cs as usize + iy * layer] = Block::Poppy as u8;
                        }
                    }
                }
            }
        }
        // Place the shell blocks of the city (stored in chunk-local x/z).
        if let Some(list) = self.chunk_blocks.get(&(cx, cz)) {
            for &(bx, bz, by, block) in list {
                let lx = bx as usize & 15;
                let lz = bz as usize & 15;
                let mut y = by as usize;
                // Shift the shell with the ground blend near the crop edge so
                // the town sits on the rising/falling terrain.
                let wx = cx * cs + lx as i32;
                let wz = cz * cs + lz as i32;
                if !self.contains(wx, wz) {
                    let Some((h, _, _, _)) = self.sample(wx as f32, wz as f32) else {
                        continue;
                    };
                    let base = self
                        .cell((wx - self.origin[0]) as f32, (wz - self.origin[1]) as f32)
                        .0;
                    y = (y as f32 + (h - base)).round() as usize;
                }
                if y == 0 || y >= WORLD_HEIGHT {
                    continue;
                }
                d[lx + lz * cs as usize + y * layer] = block;
            }
        }
    }
}


