//! Block texture atlas built from the Stratum 128x resource pack.
//!
//! The real 128x128 block textures (grass, dirt, stone, sand, bedrock) are
//! decoded from `assets/blocks/*.png` and packed into a single atlas that the
//! scene shader samples. Normal maps are packed into a second atlas for PBR
//! lighting. No procedural fallback is used — if a texture is missing we panic
//! loudly so the asset pipeline is never silently wrong.

pub const TILE: u32 = 128;
/// Padding (gutter) around each tile so border extrusion and mip filtering
/// never bleed a neighbouring tile into this one. Wide enough that the mip
/// chain can go several levels deep before the gutter collapses.
pub const PAD: u32 = 8;
/// Pitch between tile origins (tile size + gutter on both sides).
pub const PITCH: u32 = TILE + PAD * 2;
pub const COLS: u32 = 4;
pub const ROWS: u32 = 4;
pub const ATLAS_W: u32 = PITCH * COLS;
pub const ATLAS_H: u32 = PITCH * ROWS;

// Tile indices in the atlas (column, row).
pub const TILE_GRASS_TOP: u32 = 0;
pub const TILE_GRASS_SIDE: u32 = 1;
pub const TILE_DIRT: u32 = 2;
pub const TILE_STONE: u32 = 3;
pub const TILE_SAND: u32 = 4;
pub const TILE_BEDROCK: u32 = 5;
pub const TILE_COBBLESTONE: u32 = 6;
pub const TILE_WOOD_SIDE: u32 = 7;
pub const TILE_WOOD_TOP: u32 = 8;
pub const TILE_LEAVES: u32 = 9;
pub const TILE_PLANKS: u32 = 10;
pub const TILE_GLASS: u32 = 11;
pub const TILE_TALL_GRASS: u32 = 12;
pub const TILE_DANDELION: u32 = 13;
pub const TILE_POPPY: u32 = 14;
pub const TILE_CORNFLOWER: u32 = 15;

const TEX_GRASS_TOP: &[u8] = include_bytes!("../assets/blocks/grass_block_top.png");
const TEX_GRASS_OVERLAY: &[u8] = include_bytes!("../assets/blocks/grass_block_side_overlay.png");
const TEX_DIRT: &[u8] = include_bytes!("../assets/blocks/dirt.png");
const TEX_STONE: &[u8] = include_bytes!("../assets/blocks/stone.png");
const TEX_SAND: &[u8] = include_bytes!("../assets/blocks/sand.png");
const TEX_BEDROCK: &[u8] = include_bytes!("../assets/blocks/bedrock.png");
const TEX_COBBLESTONE: &[u8] = include_bytes!("../assets/blocks/cobblestone.png");
const TEX_WOOD_SIDE: &[u8] = include_bytes!("../assets/blocks/oak_log.png");
const TEX_WOOD_TOP: &[u8] = include_bytes!("../assets/blocks/oak_log_top.png");
const TEX_LEAVES: &[u8] = include_bytes!("../assets/blocks/oak_leaves.png");
const TEX_PLANKS: &[u8] = include_bytes!("../assets/blocks/oak_planks.png");
const TEX_GLASS: &[u8] = include_bytes!("../assets/blocks/glass.png");
const TEX_TALL_GRASS: &[u8] = include_bytes!("../assets/blocks/grass.png");
const TEX_DANDELION: &[u8] = include_bytes!("../assets/blocks/dandelion.png");
const TEX_POPPY: &[u8] = include_bytes!("../assets/blocks/poppy.png");
const TEX_CORNFLOWER: &[u8] = include_bytes!("../assets/blocks/cornflower.png");

const TEX_GRASS_TOP_N: &[u8] = include_bytes!("../assets/blocks/grass_block_top_n.png");
const TEX_DIRT_N: &[u8] = include_bytes!("../assets/blocks/dirt_n.png");
const TEX_STONE_N: &[u8] = include_bytes!("../assets/blocks/stone_n.png");
const TEX_SAND_N: &[u8] = include_bytes!("../assets/blocks/sand_n.png");
const TEX_BEDROCK_N: &[u8] = include_bytes!("../assets/blocks/bedrock_n.png");
const TEX_COBBLESTONE_N: &[u8] = include_bytes!("../assets/blocks/cobblestone_n.png");
const TEX_WOOD_SIDE_N: &[u8] = include_bytes!("../assets/blocks/oak_log_n.png");
const TEX_WOOD_TOP_N: &[u8] = include_bytes!("../assets/blocks/oak_log_top_n.png");
const TEX_LEAVES_N: &[u8] = include_bytes!("../assets/blocks/oak_leaves_n.png");
const TEX_PLANKS_N: &[u8] = include_bytes!("../assets/blocks/oak_planks_n.png");
const TEX_GLASS_N: &[u8] = include_bytes!("../assets/blocks/glass_n.png");

/// Decode a PNG into (width, height, RGBA8 bytes).
fn decode_png(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let decoder = png::Decoder::new(bytes);
    let mut reader = decoder.read_info().expect("png header");
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).expect("png frame");
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(info.width as usize * info.height as usize * 4);
            for px in buf.chunks_exact(3) {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity(info.width as usize * info.height as usize * 4);
            for &g in &buf {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity(info.width as usize * info.height as usize * 4);
            for px in buf.chunks_exact(2) {
                out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
            out
        }
        png::ColorType::Indexed => {
            let palette = reader.info().palette.clone().expect("indexed png palette");
            let trns = reader.info().trns.clone();
            let mut out = Vec::with_capacity(info.width as usize * info.height as usize * 4);
            for &idx in &buf {
                let i = idx as usize * 3;
                let a = trns.as_ref().and_then(|t| t.get(idx as usize).copied()).unwrap_or(255);
                out.extend_from_slice(&[palette[i], palette[i + 1], palette[i + 2], a]);
            }
            out
        }
    };
    (info.width, info.height, rgba)
}

fn tile_origin(tile: u32) -> (u32, u32) {
    let col = tile % COLS;
    let row = tile / COLS;
    (col * PITCH + PAD, row * PITCH + PAD)
}

/// Blit a decoded RGBA image into the atlas at the given tile slot, then
/// extrude its border pixels outward by a few texels. The extrusion means
/// bilinear filtering and coarse mip levels never sample a *neighbouring*
/// tile across the atlas border (which showed up as bright seam lines along
/// block edges). The extruded region is never sampled by the UVs themselves.
fn blit(atlas: &mut [u8], tile: u32, src: &[u8], sw: u32, sh: u32) {
    let (ox, oy) = tile_origin(tile);
    let tw = TILE.min(sw);
    let th = TILE.min(sh);
    for y in 0..th {
        for x in 0..tw {
            let si = ((y * sw + x) * 4) as usize;
            let di = (((oy + y) * ATLAS_W + (ox + x)) * 4) as usize;
            atlas[di..di + 4].copy_from_slice(&src[si..si + 4]);
        }
    }
    // Extrude edges into the surrounding atlas gutter (up to PAD texels).
    for y in 0..th {
        let row = (oy + y) * ATLAS_W;
        // Left edge.
        let li = ((row + ox) * 4) as usize;
        for p in 1..=PAD {
            if ox >= p {
                let di = ((row + ox - p) * 4) as usize;
                let px = [atlas[li], atlas[li + 1], atlas[li + 2], atlas[li + 3]];
                atlas[di..di + 4].copy_from_slice(&px);
            }
        }
        // Right edge.
        let ri = ((row + ox + tw - 1) * 4) as usize;
        for p in 1..=PAD {
            if ox + tw - 1 + p < ATLAS_W {
                let di = ((row + ox + tw - 1 + p) * 4) as usize;
                let px = [atlas[ri], atlas[ri + 1], atlas[ri + 2], atlas[ri + 3]];
                atlas[di..di + 4].copy_from_slice(&px);
            }
        }
    }
    // Top and bottom edges (including the corners already extruded above).
    for x in 0..tw {
        let col = ox + x;
        let ti = ((oy * ATLAS_W + col) * 4) as usize;
        for p in 1..=PAD {
            if oy >= p {
                let di = (((oy - p) * ATLAS_W + col) * 4) as usize;
                let px = [atlas[ti], atlas[ti + 1], atlas[ti + 2], atlas[ti + 3]];
                atlas[di..di + 4].copy_from_slice(&px);
            }
        }
        let bi = (((oy + th - 1) * ATLAS_W + col) * 4) as usize;
        for p in 1..=PAD {
            if oy + th - 1 + p < ATLAS_H {
                let di = (((oy + th - 1 + p) * ATLAS_W + col) * 4) as usize;
                let px = [atlas[bi], atlas[bi + 1], atlas[bi + 2], atlas[bi + 3]];
                atlas[di..di + 4].copy_from_slice(&px);
            }
        }
    }
}

/// Brighten and slightly desaturate a decoded RGBA texture. The Stratum dirt
/// texture is much darker than Minecraft's, so it renders near-black under
/// realistic lighting; this lifts it to a natural soil tone.
fn brighten(src: &mut [u8], gain: f32, desat: f32) {
    for px in src.chunks_exact_mut(4) {
        let r = px[0] as f32;
        let g = px[1] as f32;
        let b = px[2] as f32;
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        for (c, v) in [r, g, b].iter().enumerate() {
            let mixed = v * (1.0 - desat) + luma * desat;
            px[c] = (mixed * gain).clamp(0.0, 255.0) as u8;
        }
    }
}

/// Composite the grass side = dirt base + grass overlay (alpha blended).
fn build_grass_side() -> Vec<u8> {
    let (dw, dh, mut dirt) = decode_png(TEX_DIRT);
    brighten(&mut dirt, 1.5, 0.15);
    let (ow, oh, overlay) = decode_png(TEX_GRASS_OVERLAY);
    let mut out = dirt.clone();
    let w = dw.min(ow);
    let h = dh.min(oh);
    for y in 0..h {
        for x in 0..w {
            let di = ((y * dw + x) * 4) as usize;
            let oi = ((y * ow + x) * 4) as usize;
            let a = overlay[oi + 3] as f32 / 255.0;
            for c in 0..3 {
                out[di + c] = (dirt[di + c] as f32 * (1.0 - a) + overlay[oi + c] as f32 * a) as u8;
            }
        }
    }
    out
}

/// Build the full RGBA colour atlas.
pub fn build_atlas() -> Vec<u8> {
    let mut atlas = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];

    let (w, h, grass_top) = decode_png(TEX_GRASS_TOP);
    blit(&mut atlas, TILE_GRASS_TOP, &grass_top, w, h);

    let grass_side = build_grass_side();
    blit(&mut atlas, TILE_GRASS_SIDE, &grass_side, TILE, TILE);

    let (w, h, mut dirt) = decode_png(TEX_DIRT);
    brighten(&mut dirt, 1.5, 0.15);
    blit(&mut atlas, TILE_DIRT, &dirt, w, h);

    let (w, h, stone) = decode_png(TEX_STONE);
    blit(&mut atlas, TILE_STONE, &stone, w, h);

    let (w, h, sand) = decode_png(TEX_SAND);
    blit(&mut atlas, TILE_SAND, &sand, w, h);

    let (w, h, bedrock) = decode_png(TEX_BEDROCK);
    blit(&mut atlas, TILE_BEDROCK, &bedrock, w, h);

    let (w, h, cobble) = decode_png(TEX_COBBLESTONE);
    blit(&mut atlas, TILE_COBBLESTONE, &cobble, w, h);

    let (w, h, wood) = decode_png(TEX_WOOD_SIDE);
    blit(&mut atlas, TILE_WOOD_SIDE, &wood, w, h);

    let (w, h, wood_top) = decode_png(TEX_WOOD_TOP);
    blit(&mut atlas, TILE_WOOD_TOP, &wood_top, w, h);

    let (w, h, leaves) = decode_png(TEX_LEAVES);
    blit(&mut atlas, TILE_LEAVES, &leaves, w, h);

    let (w, h, planks) = decode_png(TEX_PLANKS);
    blit(&mut atlas, TILE_PLANKS, &planks, w, h);

    let (w, h, glass) = decode_png(TEX_GLASS);
    blit(&mut atlas, TILE_GLASS, &glass, w, h);

    let (w, h, tall_grass) = decode_png(TEX_TALL_GRASS);
    blit(&mut atlas, TILE_TALL_GRASS, &tall_grass, w, h);

    let (w, h, dandelion) = decode_png(TEX_DANDELION);
    blit(&mut atlas, TILE_DANDELION, &dandelion, w, h);

    let (w, h, poppy) = decode_png(TEX_POPPY);
    blit(&mut atlas, TILE_POPPY, &poppy, w, h);

    let (w, h, cornflower) = decode_png(TEX_CORNFLOWER);
    blit(&mut atlas, TILE_CORNFLOWER, &cornflower, w, h);

    atlas
}

const TEX_WATER_NORMAL: &[u8] = include_bytes!("../assets/plume/water-normal.png");
const TEX_CLOUD_NOISE: &[u8] = include_bytes!("../assets/plume/cloud-noise.png");

/// Decode Plume's water normal map into RGBA8 bytes (256x256).
pub fn decode_plume_normal() -> Vec<u8> {
    let (_w, _h, rgba) = decode_png(TEX_WATER_NORMAL);
    rgba
}

/// Decode Plume's cloud noise texture into RGBA8 bytes (512x512).
pub fn decode_plume_cloud_noise() -> Vec<u8> {
    let (_w, _h, rgba) = decode_png(TEX_CLOUD_NOISE);
    rgba
}

/// Build the normal-map atlas (RGB normals, alpha unused).
pub fn build_normal_atlas() -> Vec<u8> {
    let mut atlas = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];

    let (w, h, grass_top) = decode_png(TEX_GRASS_TOP_N);
    blit(&mut atlas, TILE_GRASS_TOP, &grass_top, w, h);
    // Grass side uses the dirt normal as a stand-in.
    let (w, h, dirt) = decode_png(TEX_DIRT_N);
    blit(&mut atlas, TILE_GRASS_SIDE, &dirt, w, h);
    blit(&mut atlas, TILE_DIRT, &dirt, w, h);

    let (w, h, stone) = decode_png(TEX_STONE_N);
    blit(&mut atlas, TILE_STONE, &stone, w, h);

    let (w, h, sand) = decode_png(TEX_SAND_N);
    blit(&mut atlas, TILE_SAND, &sand, w, h);

    let (w, h, bedrock) = decode_png(TEX_BEDROCK_N);
    blit(&mut atlas, TILE_BEDROCK, &bedrock, w, h);

    let (w, h, cobble) = decode_png(TEX_COBBLESTONE_N);
    blit(&mut atlas, TILE_COBBLESTONE, &cobble, w, h);

    let (w, h, wood) = decode_png(TEX_WOOD_SIDE_N);
    blit(&mut atlas, TILE_WOOD_SIDE, &wood, w, h);

    let (w, h, wood_top) = decode_png(TEX_WOOD_TOP_N);
    blit(&mut atlas, TILE_WOOD_TOP, &wood_top, w, h);

    let (w, h, leaves) = decode_png(TEX_LEAVES_N);
    blit(&mut atlas, TILE_LEAVES, &leaves, w, h);

    let (w, h, planks) = decode_png(TEX_PLANKS_N);
    blit(&mut atlas, TILE_PLANKS, &planks, w, h);

    let (w, h, glass) = decode_png(TEX_GLASS_N);
    blit(&mut atlas, TILE_GLASS, &glass, w, h);

    // Plants are flat cutout billboards — give them a flat (0,0,1) normal so
    // they don't pick up spurious normal-mapped shading.
    let flat = flat_normal_tile();
    blit(&mut atlas, TILE_TALL_GRASS, &flat, TILE, TILE);
    blit(&mut atlas, TILE_DANDELION, &flat, TILE, TILE);
    blit(&mut atlas, TILE_POPPY, &flat, TILE, TILE);
    blit(&mut atlas, TILE_CORNFLOWER, &flat, TILE, TILE);

    atlas
}

/// A tile filled with the flat normal (128,128,255) = (0,0,1) in tangent space.
fn flat_normal_tile() -> Vec<u8> {
    let mut v = vec![0u8; (TILE * TILE * 4) as usize];
    for px in v.chunks_exact_mut(4) {
        px[0] = 128;
        px[1] = 128;
        px[2] = 255;
        px[3] = 255;
    }
    v
}

/// UV rect (u0, v0, u1, v1) for a tile, with an inset to avoid mipmap
/// bleeding between neighbouring atlas tiles (thin seam lines appeared at
/// tile borders with a half-texel inset).
pub fn tile_uv(tile: u32) -> [f32; 4] {
    let (ox, oy) = tile_origin(tile);
    // The gutter around each tile is filled with extruded edge pixels, so we can
    // sample right up to the tile edge without bleeding a neighbouring tile.
    let inset = 0.5 / ATLAS_W as f32;
    let u0 = ox as f32 / ATLAS_W as f32 + inset;
    let v0 = oy as f32 / ATLAS_H as f32 + inset;
    let u1 = (ox + TILE) as f32 / ATLAS_W as f32 - inset;
    let v1 = (oy + TILE) as f32 / ATLAS_H as f32 - inset;
    [u0, v0, u1, v1]
}

/// Number of mip levels for the atlas. We stop before the per-tile gutter
/// collapses (which would let neighbouring tiles bleed into each other), so the
/// declared mip count must exactly match `generate_mips`'s output.
pub fn mip_levels() -> u32 {
    let mut levels = 1u32;
    let mut tile = TILE;
    // Stop once a tile would be smaller than 16px; below that the 8px gutter
    // is too thin to keep tiles isolated at the next level.
    while tile > 16 {
        tile /= 2;
        levels += 1;
    }
    levels
}

/// Generate a full mip chain for the atlas by box-downsampling the whole image.
/// Each tile is surrounded by an extruded gutter of its own edge pixels, so
/// downsampling never mixes a neighbouring tile's colours into this one.
/// Returns one Vec per level, each `w*h*4` bytes.
pub fn generate_mips(base: &[u8], width: u32, height: u32) -> Vec<Vec<u8>> {
    let mut levels = Vec::new();
    levels.push(base.to_vec());
    let mut w = width;
    let mut h = height;
    let mut cur = base.to_vec();
    let max_levels = mip_levels();
    while w > 1 && h > 1 && (levels.len() as u32) < max_levels {
        let nw = w / 2;
        let nh = h / 2;
        let mut next = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                let mut acc = [0u32; 4];
                for dy in 0..2 {
                    for dx in 0..2 {
                        let sx = x * 2 + dx;
                        let sy = y * 2 + dy;
                        let si = ((sy * w + sx) * 4) as usize;
                        for c in 0..4 {
                            acc[c] += cur[si + c] as u32;
                        }
                    }
                }
                let di = ((y * nw + x) * 4) as usize;
                for c in 0..4 {
                    next[di + c] = (acc[c] / 4) as u8;
                }
            }
        }
        levels.push(next.clone());
        cur = next;
        w = nw;
        h = nh;
    }
    levels
}

/// Generate a 64x64 tileable noise texture like SEUS's `noisetex`, used to build
/// organic, non-repeating water waves. Each channel is an independent fractal
/// value-noise field (R/G/B), tileable so it can be scrolled seamlessly.
pub fn build_noise_texture() -> Vec<u8> {
    const N: u32 = 64;
    let mut out = vec![0u8; (N * N * 4) as usize];
    for y in 0..N {
        for x in 0..N {
            let fx = x as f64 / N as f64;
            let fy = y as f64 / N as f64;
            // Three independent high-contrast noise fields for R, G, B.
            let r = fractal_tileable(fx, fy, 0x1234_5678);
            let g = fractal_tileable(fx, fy, 0x9E37_79B9);
            let b = fractal_tileable(fx, fy, 0xC2B2_AE3D);
            let i = ((y * N + x) * 4) as usize;
            out[i] = (r * 255.0) as u8;
            out[i + 1] = (g * 255.0) as u8;
            out[i + 2] = (b * 255.0) as u8;
            out[i + 3] = 255;
        }
    }
    out
}

/// Tileable fractal value noise in [0,1] at normalized coords (fx, fy in 0..1).
/// Uses a high-frequency base and strong contrast so the gradient is large
/// enough to visibly perturb water normals.
fn fractal_tileable(fx: f64, fy: f64, seed: u64) -> f64 {
    let mut sum = 0.0;
    let mut amp = 1.0;
    let mut norm = 0.0;
    let mut freq = 8.0;
    for octave in 0..4 {
        let s = seed ^ (octave as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        sum += tileable_value_noise(fx, fy, freq, s) * amp;
        norm += amp;
        amp *= 0.6;
        freq *= 2.0;
    }
    // Normalize to [0,1], then apply contrast around 0.5.
    let v = sum / norm;
    let c = (v - 0.5) * 2.2 + 0.5;
    c.clamp(0.0, 1.0)
}

/// Tileable value noise: lattice wraps at `freq` so the field repeats seamlessly.
fn tileable_value_noise(fx: f64, fy: f64, freq: f64, seed: u64) -> f64 {
    let x = fx * freq;
    let y = fy * freq;
    let xi = x.floor() as i64;
    let yi = y.floor() as i64;
    let xf = x - xi as f64;
    let yf = y - yi as f64;
    let u = xf * xf * (3.0 - 2.0 * xf);
    let v = yf * yf * (3.0 - 2.0 * yf);
    let f = freq as i64;
    let wrap = |a: i64| ((a % f) + f) % f;
    let h = |a: i64, b: i64| -> f64 {
        let mut hh = (wrap(a) as u64)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (wrap(b) as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB2F)
            ^ seed.wrapping_mul(0xD1B5_4A32_D192_ED83);
        hh ^= hh >> 33;
        hh = hh.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
        hh ^= hh >> 33;
        (hh as f64) / (u64::MAX as f64)
    };
    let n00 = h(xi, yi);
    let n10 = h(xi + 1, yi);
    let n01 = h(xi, yi + 1);
    let n11 = h(xi + 1, yi + 1);
    let nx0 = n00 * (1.0 - u) + n10 * u;
    let nx1 = n01 * (1.0 - u) + n11 * u;
    nx0 * (1.0 - v) + nx1 * v
}