//! Block texture atlas built from the Stratum 128x resource pack.
//!
//! The real 128x128 block textures (grass, dirt, stone, sand, bedrock) are
//! decoded from `assets/blocks/*.png` and packed into a single atlas that the
//! scene shader samples. Normal maps are packed into a second atlas for PBR
//! lighting. No procedural fallback is used — if a texture is missing we panic
//! loudly so the asset pipeline is never silently wrong.

pub const TILE: u32 = 128;
pub const COLS: u32 = 4;
pub const ROWS: u32 = 4;
pub const ATLAS_W: u32 = TILE * COLS;
pub const ATLAS_H: u32 = TILE * ROWS;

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
    (col * TILE, row * TILE)
}

/// Blit a decoded RGBA image into the atlas at the given tile slot.
fn blit(atlas: &mut [u8], tile: u32, src: &[u8], sw: u32, sh: u32) {
    let (ox, oy) = tile_origin(tile);
    for y in 0..TILE.min(sh) {
        for x in 0..TILE.min(sw) {
            let si = ((y * sw + x) * 4) as usize;
            let di = (((oy + y) * ATLAS_W + (ox + x)) * 4) as usize;
            atlas[di..di + 4].copy_from_slice(&src[si..si + 4]);
        }
    }
}

/// Composite the grass side = dirt base + grass overlay (alpha blended).
fn build_grass_side() -> Vec<u8> {
    let (dw, dh, dirt) = decode_png(TEX_DIRT);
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

    let (w, h, dirt) = decode_png(TEX_DIRT);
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

    atlas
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

    atlas
}

/// UV rect (u0, v0, u1, v1) for a tile, with an inset to avoid mipmap
/// bleeding between neighbouring atlas tiles (thin seam lines appeared at
/// tile borders with a half-texel inset).
pub fn tile_uv(tile: u32) -> [f32; 4] {
    let (ox, oy) = tile_origin(tile);
    let inset = 2.0 / ATLAS_W as f32;
    let u0 = ox as f32 / ATLAS_W as f32 + inset;
    let v0 = oy as f32 / ATLAS_H as f32 + inset;
    let u1 = (ox + TILE) as f32 / ATLAS_W as f32 - inset;
    let v1 = (oy + TILE) as f32 / ATLAS_H as f32 - inset;
    [u0, v0, u1, v1]
}

/// Number of mip levels for the atlas. We stop downsampling once a single tile
/// would be smaller than 2px (per-tile mip generation can't go further), so the
/// declared mip count must exactly match `generate_mips`'s output.
pub fn mip_levels() -> u32 {
    let mut levels = 1u32;
    let mut w = ATLAS_W;
    let mut h = ATLAS_H;
    while w > 1 && h > 1 {
        let tile_w = TILE >> (levels - 1);
        if tile_w < 2 {
            break;
        }
        w /= 2;
        h /= 2;
        levels += 1;
    }
    levels
}

/// Generate a full mip chain for the atlas, downsampling **each tile
/// independently** so neighbouring tiles never bleed into one another (which
/// produced thin seam lines at tile borders at coarse mip levels).
/// Returns one Vec per level, each `w*h*4` bytes.
pub fn generate_mips(base: &[u8], width: u32, height: u32) -> Vec<Vec<u8>> {
    let mut levels = Vec::new();
    levels.push(base.to_vec());
    let mut w = width;
    let mut h = height;
    let mut cur = base.to_vec();
    while w > 1 && h > 1 {
        // Stop once a single tile would be smaller than 2px (can't downsample).
        let tile_w = TILE >> (levels.len() as u32 - 1);
        if tile_w < 2 {
            break;
        }
        let nw = w / 2;
        let nh = h / 2;
        let mut next = vec![0u8; (nw * nh * 4) as usize];
        // Tile dimensions at this level (each tile is TILE>>level).
        let tile_h = tile_w;
        let ntiles_x = (w / tile_w).max(1);
        let ntiles_y = (h / tile_h).max(1);
        for ty in 0..ntiles_y {
            for tx in 0..ntiles_x {
                // Source tile origin at this level.
                let sx0 = tx * tile_w;
                let sy0 = ty * tile_h;
                // Destination tile origin at the next level.
                let dx0 = tx * (tile_w / 2);
                let dy0 = ty * (tile_h / 2);
                for y in 0..(tile_h / 2) {
                    for x in 0..(tile_w / 2) {
                        let mut acc = [0u32; 4];
                        for dy in 0..2 {
                            for dx in 0..2 {
                                let sx = sx0 + x * 2 + dx;
                                let sy = sy0 + y * 2 + dy;
                                let si = ((sy * w + sx) * 4) as usize;
                                for c in 0..4 {
                                    acc[c] += cur[si + c] as u32;
                                }
                            }
                        }
                        let di = (((dy0 + y) * nw + (dx0 + x)) * 4) as usize;
                        for c in 0..4 {
                            next[di + c] = (acc[c] / 4) as u8;
                        }
                    }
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