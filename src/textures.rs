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
pub const COLS: u32 = 8;
pub const ROWS: u32 = 10;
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
pub const TILE_SNOW: u32 = 16;
pub const TILE_SANDSTONE: u32 = 17;
pub const TILE_SANDSTONE_TOP: u32 = 18;
pub const TILE_GRAVEL: u32 = 19;
pub const TILE_CLAY: u32 = 20;
pub const TILE_ICE: u32 = 21;
pub const TILE_MOSS_BLOCK: u32 = 22;
pub const TILE_MOSSY_COBBLESTONE: u32 = 23;
pub const TILE_STONE_BRICKS: u32 = 24;
pub const TILE_OBSIDIAN: u32 = 25;
pub const TILE_DEEPSLATE: u32 = 26;
pub const TILE_BRICKS: u32 = 27;
pub const TILE_BIRCH_WOOD_SIDE: u32 = 28;
pub const TILE_BIRCH_WOOD_TOP: u32 = 29;
pub const TILE_BIRCH_LEAVES: u32 = 30;
pub const TILE_SPRUCE_WOOD_SIDE: u32 = 31;
pub const TILE_SPRUCE_WOOD_TOP: u32 = 32;
pub const TILE_SPRUCE_LEAVES: u32 = 33;
pub const TILE_PUMPKIN_SIDE: u32 = 34;
pub const TILE_PUMPKIN_TOP: u32 = 35;
pub const TILE_HAY_SIDE: u32 = 36;
pub const TILE_HAY_TOP: u32 = 37;
pub const TILE_BOOKSHELF: u32 = 38;
pub const TILE_SEAGRASS: u32 = 39;
pub const TILE_KELP: u32 = 40;
pub const TILE_LILY_PAD: u32 = 41;
pub const TILE_FERN: u32 = 42;
pub const TILE_DEAD_BUSH: u32 = 43;
pub const TILE_OXEYE_DAISY: u32 = 44;
pub const TILE_ALLIUM: u32 = 45;
pub const TILE_AZURE_BLUET: u32 = 46;
pub const TILE_LILY_OF_THE_VALLEY: u32 = 47;
pub const TILE_RED_TULIP: u32 = 48;
pub const TILE_ORANGE_TULIP: u32 = 49;
pub const TILE_WHITE_TULIP: u32 = 50;
pub const TILE_PINK_TULIP: u32 = 51;
pub const TILE_BLUE_ORCHID: u32 = 52;
pub const TILE_RED_MUSHROOM: u32 = 53;
pub const TILE_BROWN_MUSHROOM: u32 = 54;
pub const TILE_SUGAR_CANE: u32 = 55;
// Procedurally generated animal skins (2x2 layout inside each tile:
// top-left body, top-right face, bottom-left leg, bottom-right accent).
pub const TILE_ANIMAL_COW: u32 = 56;
pub const TILE_ANIMAL_SHEEP: u32 = 57;
pub const TILE_ANIMAL_PIG: u32 = 58;
pub const TILE_ANIMAL_CHICKEN: u32 = 59;
pub const TILE_ANIMAL_RABBIT: u32 = 60;
// Blocks for the imported Medieval City (Stratum dark oak, slate, wool).
pub const TILE_DARK_OAK_PLANKS: u32 = 61;
pub const TILE_DARK_OAK_LOG_SIDE: u32 = 62;
pub const TILE_DARK_OAK_LOG_TOP: u32 = 63;
pub const TILE_DARK_OAK_LEAVES: u32 = 64;
pub const TILE_SLATE: u32 = 65;
pub const TILE_WHITE_WOOL: u32 = 66;
pub const TILE_RED_WOOL: u32 = 67;
pub const TILE_BLUE_WOOL: u32 = 68;
pub const TILE_YELLOW_WOOL: u32 = 69;
pub const TILE_ORANGE_WOOL: u32 = 70;
pub const TILE_GREEN_WOOL: u32 = 71;
pub const TILE_BLACK_WOOL: u32 = 72;
pub const TILE_LIGHT_GRAY_WOOL: u32 = 73;

// Grass top: the lush green Stratum moss/grass texture (the old
// grass_block_top.png was an olive tint-mask that rendered as dull brown).
const TEX_GRASS_TOP: &[u8] = include_bytes!("../assets/blocks/moss_block.png");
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
// The Stratum "tall_grass" pack is split into bottom (dense, full clump) and
// top (sparse tips only, ~2% coverage). Using the top tile alone rendered a
// thin, pale straw-colored tuft; the bottom tile is the full grass clump.
const TEX_TALL_GRASS: &[u8] = include_bytes!("../assets/blocks/tall_grass_bottom.png");
const TEX_DANDELION: &[u8] = include_bytes!("../assets/blocks/dandelion.png");
const TEX_POPPY: &[u8] = include_bytes!("../assets/blocks/poppy.png");
const TEX_CORNFLOWER: &[u8] = include_bytes!("../assets/blocks/cornflower.png");

const TEX_GRASS_TOP_N: &[u8] = include_bytes!("../assets/blocks/moss_block_n.png");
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

// Extra Stratum textures added for the extended block palette.
const TEX_SNOW: &[u8] = include_bytes!("../assets/blocks/snow.png");
const TEX_SNOW_N: &[u8] = include_bytes!("../assets/blocks/snow_n.png");
const TEX_SANDSTONE: &[u8] = include_bytes!("../assets/blocks/sandstone.png");
const TEX_SANDSTONE_N: &[u8] = include_bytes!("../assets/blocks/sandstone_n.png");
const TEX_SANDSTONE_TOP: &[u8] = include_bytes!("../assets/blocks/sandstone_top.png");
const TEX_SANDSTONE_TOP_N: &[u8] = include_bytes!("../assets/blocks/sandstone_top_n.png");
const TEX_GRAVEL: &[u8] = include_bytes!("../assets/blocks/gravel.png");
const TEX_GRAVEL_N: &[u8] = include_bytes!("../assets/blocks/gravel_n.png");
const TEX_CLAY: &[u8] = include_bytes!("../assets/blocks/clay.png");
const TEX_CLAY_N: &[u8] = include_bytes!("../assets/blocks/clay_n.png");
const TEX_ICE: &[u8] = include_bytes!("../assets/blocks/ice.png");
const TEX_ICE_N: &[u8] = include_bytes!("../assets/blocks/ice_n.png");
const TEX_MOSS_BLOCK: &[u8] = include_bytes!("../assets/blocks/moss_block.png");
const TEX_MOSS_BLOCK_N: &[u8] = include_bytes!("../assets/blocks/moss_block_n.png");
const TEX_MOSSY_COBBLESTONE: &[u8] = include_bytes!("../assets/blocks/mossy_cobblestone.png");
const TEX_MOSSY_COBBLESTONE_N: &[u8] = include_bytes!("../assets/blocks/mossy_cobblestone_n.png");
const TEX_STONE_BRICKS: &[u8] = include_bytes!("../assets/blocks/stone_bricks.png");
const TEX_STONE_BRICKS_N: &[u8] = include_bytes!("../assets/blocks/stone_bricks_n.png");
const TEX_OBSIDIAN: &[u8] = include_bytes!("../assets/blocks/obsidian.png");
const TEX_OBSIDIAN_N: &[u8] = include_bytes!("../assets/blocks/obsidian_n.png");
const TEX_DEEPSLATE: &[u8] = include_bytes!("../assets/blocks/deepslate.png");
const TEX_DEEPSLATE_N: &[u8] = include_bytes!("../assets/blocks/deepslate_n.png");
const TEX_BRICKS: &[u8] = include_bytes!("../assets/blocks/bricks.png");
const TEX_BRICKS_N: &[u8] = include_bytes!("../assets/blocks/bricks_n.png");
const TEX_BIRCH_WOOD_SIDE: &[u8] = include_bytes!("../assets/blocks/birch_log.png");
const TEX_BIRCH_WOOD_SIDE_N: &[u8] = include_bytes!("../assets/blocks/birch_log_n.png");
const TEX_BIRCH_WOOD_TOP: &[u8] = include_bytes!("../assets/blocks/birch_log_top.png");
const TEX_BIRCH_WOOD_TOP_N: &[u8] = include_bytes!("../assets/blocks/birch_log_top_n.png");
const TEX_BIRCH_LEAVES: &[u8] = include_bytes!("../assets/blocks/birch_leaves.png");
const TEX_BIRCH_LEAVES_N: &[u8] = include_bytes!("../assets/blocks/birch_leaves_n.png");
const TEX_SPRUCE_WOOD_SIDE: &[u8] = include_bytes!("../assets/blocks/spruce_log.png");
const TEX_SPRUCE_WOOD_SIDE_N: &[u8] = include_bytes!("../assets/blocks/spruce_log_n.png");
const TEX_SPRUCE_WOOD_TOP: &[u8] = include_bytes!("../assets/blocks/spruce_log_top.png");
const TEX_SPRUCE_WOOD_TOP_N: &[u8] = include_bytes!("../assets/blocks/spruce_log_top_n.png");
const TEX_SPRUCE_LEAVES: &[u8] = include_bytes!("../assets/blocks/spruce_leaves.png");
const TEX_SPRUCE_LEAVES_N: &[u8] = include_bytes!("../assets/blocks/spruce_leaves_n.png");
const TEX_PUMPKIN_SIDE: &[u8] = include_bytes!("../assets/blocks/pumpkin_side.png");
const TEX_PUMPKIN_SIDE_N: &[u8] = include_bytes!("../assets/blocks/pumpkin_side_n.png");
const TEX_PUMPKIN_TOP: &[u8] = include_bytes!("../assets/blocks/pumpkin_top.png");
const TEX_PUMPKIN_TOP_N: &[u8] = include_bytes!("../assets/blocks/pumpkin_top_n.png");
const TEX_HAY_SIDE: &[u8] = include_bytes!("../assets/blocks/hay_block_side.png");
const TEX_HAY_SIDE_N: &[u8] = include_bytes!("../assets/blocks/hay_block_side_n.png");
const TEX_HAY_TOP: &[u8] = include_bytes!("../assets/blocks/hay_block_top.png");
const TEX_HAY_TOP_N: &[u8] = include_bytes!("../assets/blocks/hay_block_top_n.png");
const TEX_BOOKSHELF: &[u8] = include_bytes!("../assets/blocks/bookshelf.png");
const TEX_BOOKSHELF_N: &[u8] = include_bytes!("../assets/blocks/bookshelf_n.png");
const TEX_SEAGRASS: &[u8] = include_bytes!("../assets/blocks/seagrass.png");
const TEX_KELP: &[u8] = include_bytes!("../assets/blocks/kelp.png");
const TEX_LILY_PAD: &[u8] = include_bytes!("../assets/blocks/lily_pad.png");
const TEX_FERN: &[u8] = include_bytes!("../assets/blocks/fern.png");
const TEX_DEAD_BUSH: &[u8] = include_bytes!("../assets/blocks/dead_bush.png");
const TEX_OXEYE_DAISY: &[u8] = include_bytes!("../assets/blocks/oxeye_daisy.png");
const TEX_ALLIUM: &[u8] = include_bytes!("../assets/blocks/allium.png");
const TEX_AZURE_BLUET: &[u8] = include_bytes!("../assets/blocks/azure_bluet.png");
const TEX_LILY_OF_THE_VALLEY: &[u8] = include_bytes!("../assets/blocks/lily_of_the_valley.png");
const TEX_RED_TULIP: &[u8] = include_bytes!("../assets/blocks/red_tulip.png");
const TEX_ORANGE_TULIP: &[u8] = include_bytes!("../assets/blocks/orange_tulip.png");
const TEX_WHITE_TULIP: &[u8] = include_bytes!("../assets/blocks/white_tulip.png");
const TEX_PINK_TULIP: &[u8] = include_bytes!("../assets/blocks/pink_tulip.png");
const TEX_BLUE_ORCHID: &[u8] = include_bytes!("../assets/blocks/blue_orchid.png");
const TEX_RED_MUSHROOM: &[u8] = include_bytes!("../assets/blocks/red_mushroom.png");
const TEX_BROWN_MUSHROOM: &[u8] = include_bytes!("../assets/blocks/brown_mushroom.png");
const TEX_SUGAR_CANE: &[u8] = include_bytes!("../assets/blocks/sugar_cane.png");

// Stratum textures for the imported Medieval City palette.
const TEX_DARK_OAK_PLANKS: &[u8] = include_bytes!("../assets/blocks/dark_oak_planks.png");
const TEX_DARK_OAK_PLANKS_N: &[u8] = include_bytes!("../assets/blocks/dark_oak_planks_n.png");
const TEX_DARK_OAK_LOG_SIDE: &[u8] = include_bytes!("../assets/blocks/dark_oak_log.png");
const TEX_DARK_OAK_LOG_SIDE_N: &[u8] = include_bytes!("../assets/blocks/dark_oak_log_n.png");
const TEX_DARK_OAK_LOG_TOP: &[u8] = include_bytes!("../assets/blocks/dark_oak_log_top.png");
const TEX_DARK_OAK_LOG_TOP_N: &[u8] = include_bytes!("../assets/blocks/dark_oak_log_top_n.png");
const TEX_DARK_OAK_LEAVES: &[u8] = include_bytes!("../assets/blocks/dark_oak_leaves.png");
const TEX_DARK_OAK_LEAVES_N: &[u8] = include_bytes!("../assets/blocks/dark_oak_leaves_n.png");
const TEX_SLATE: &[u8] = include_bytes!("../assets/blocks/slate.png");
const TEX_SLATE_N: &[u8] = include_bytes!("../assets/blocks/slate_n.png");
const TEX_WHITE_WOOL: &[u8] = include_bytes!("../assets/blocks/white_wool.png");
const TEX_WHITE_WOOL_N: &[u8] = include_bytes!("../assets/blocks/white_wool_n.png");
const TEX_RED_WOOL: &[u8] = include_bytes!("../assets/blocks/red_wool.png");
const TEX_RED_WOOL_N: &[u8] = include_bytes!("../assets/blocks/red_wool_n.png");
const TEX_BLUE_WOOL: &[u8] = include_bytes!("../assets/blocks/blue_wool.png");
const TEX_BLUE_WOOL_N: &[u8] = include_bytes!("../assets/blocks/blue_wool_n.png");
const TEX_YELLOW_WOOL: &[u8] = include_bytes!("../assets/blocks/yellow_wool.png");
const TEX_YELLOW_WOOL_N: &[u8] = include_bytes!("../assets/blocks/yellow_wool_n.png");
const TEX_ORANGE_WOOL: &[u8] = include_bytes!("../assets/blocks/orange_wool.png");
const TEX_ORANGE_WOOL_N: &[u8] = include_bytes!("../assets/blocks/orange_wool_n.png");
const TEX_GREEN_WOOL: &[u8] = include_bytes!("../assets/blocks/green_wool.png");
const TEX_GREEN_WOOL_N: &[u8] = include_bytes!("../assets/blocks/green_wool_n.png");
const TEX_BLACK_WOOL: &[u8] = include_bytes!("../assets/blocks/black_wool.png");
const TEX_BLACK_WOOL_N: &[u8] = include_bytes!("../assets/blocks/black_wool_n.png");
const TEX_LIGHT_GRAY_WOOL: &[u8] = include_bytes!("../assets/blocks/light_gray_wool.png");
const TEX_LIGHT_GRAY_WOOL_N: &[u8] = include_bytes!("../assets/blocks/light_gray_wool_n.png");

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
    // Recolour the olive side overlay to the lush green of the grass top so
    // the edge band on block sides matches the top texture.
    let mut sum = [0.0f32; 3];
    let mut cnt = 0.0f32;
    for y in 0..h {
        for x in 0..w {
            let oi = ((y * ow + x) * 4) as usize;
            if overlay[oi + 3] > 128 {
                for c in 0..3 {
                    sum[c] += overlay[oi + c] as f32;
                }
                cnt += 1.0;
            }
        }
    }
    let oavg = [sum[0] / cnt.max(1.0), sum[1] / cnt.max(1.0), sum[2] / cnt.max(1.0)];
    let tavg = [73.7f32, 86.3, 25.0]; // mean of moss_block.png
    let tint = [tavg[0] / oavg[0].max(1.0), tavg[1] / oavg[1].max(1.0), tavg[2] / oavg[2].max(1.0)];
    for y in 0..h {
        for x in 0..w {
            let di = ((y * dw + x) * 4) as usize;
            let oi = ((y * ow + x) * 4) as usize;
            let a = overlay[oi + 3] as f32 / 255.0;
            for c in 0..3 {
                let ov = (overlay[oi + c] as f32 * tint[c]).clamp(0.0, 255.0);
                out[di + c] = (dirt[di + c] as f32 * (1.0 - a) + ov * a) as u8;
            }
        }
    }
    out
}

/// Copy a raw 128x128 tile into the atlas.
fn blit_png(atlas: &mut [u8], tile: u32, bytes: &[u8]) {
    let (w, h, data) = decode_png(bytes);
    blit(atlas, tile, &data, w, h);
}

/// Build the full RGBA colour atlas.
pub fn build_atlas() -> Vec<u8> {
    let mut atlas = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];

    let (w, h, mut grass_top) = decode_png(TEX_GRASS_TOP);
    // The moss/grass texture is deliberately dark; lift it so the grass tops
    // match the vivid green of the foliage under realistic sunlight.
    brighten(&mut grass_top, 1.30, 0.0);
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

    blit_png(&mut atlas, TILE_TALL_GRASS, TEX_TALL_GRASS);
    blit_png(&mut atlas, TILE_DANDELION, TEX_DANDELION);
    blit_png(&mut atlas, TILE_POPPY, TEX_POPPY);
    blit_png(&mut atlas, TILE_CORNFLOWER, TEX_CORNFLOWER);

    // Extended Stratum block palette.
    blit_png(&mut atlas, TILE_SNOW, TEX_SNOW);
    blit_png(&mut atlas, TILE_SANDSTONE, TEX_SANDSTONE);
    blit_png(&mut atlas, TILE_SANDSTONE_TOP, TEX_SANDSTONE_TOP);
    blit_png(&mut atlas, TILE_GRAVEL, TEX_GRAVEL);
    blit_png(&mut atlas, TILE_CLAY, TEX_CLAY);
    blit_png(&mut atlas, TILE_ICE, TEX_ICE);
    blit_png(&mut atlas, TILE_MOSS_BLOCK, TEX_MOSS_BLOCK);
    blit_png(&mut atlas, TILE_MOSSY_COBBLESTONE, TEX_MOSSY_COBBLESTONE);
    blit_png(&mut atlas, TILE_STONE_BRICKS, TEX_STONE_BRICKS);
    blit_png(&mut atlas, TILE_OBSIDIAN, TEX_OBSIDIAN);
    blit_png(&mut atlas, TILE_DEEPSLATE, TEX_DEEPSLATE);
    blit_png(&mut atlas, TILE_BRICKS, TEX_BRICKS);
    blit_png(&mut atlas, TILE_BIRCH_WOOD_SIDE, TEX_BIRCH_WOOD_SIDE);
    blit_png(&mut atlas, TILE_BIRCH_WOOD_TOP, TEX_BIRCH_WOOD_TOP);
    blit_png(&mut atlas, TILE_BIRCH_LEAVES, TEX_BIRCH_LEAVES);
    blit_png(&mut atlas, TILE_SPRUCE_WOOD_SIDE, TEX_SPRUCE_WOOD_SIDE);
    blit_png(&mut atlas, TILE_SPRUCE_WOOD_TOP, TEX_SPRUCE_WOOD_TOP);
    blit_png(&mut atlas, TILE_SPRUCE_LEAVES, TEX_SPRUCE_LEAVES);
    blit_png(&mut atlas, TILE_PUMPKIN_SIDE, TEX_PUMPKIN_SIDE);
    blit_png(&mut atlas, TILE_PUMPKIN_TOP, TEX_PUMPKIN_TOP);
    blit_png(&mut atlas, TILE_HAY_SIDE, TEX_HAY_SIDE);
    blit_png(&mut atlas, TILE_HAY_TOP, TEX_HAY_TOP);
    blit_png(&mut atlas, TILE_BOOKSHELF, TEX_BOOKSHELF);
    blit_png(&mut atlas, TILE_SEAGRASS, TEX_SEAGRASS);
    blit_png(&mut atlas, TILE_KELP, TEX_KELP);
    blit_png(&mut atlas, TILE_LILY_PAD, TEX_LILY_PAD);
    blit_png(&mut atlas, TILE_FERN, TEX_FERN);
    blit_png(&mut atlas, TILE_DEAD_BUSH, TEX_DEAD_BUSH);
    blit_png(&mut atlas, TILE_OXEYE_DAISY, TEX_OXEYE_DAISY);
    blit_png(&mut atlas, TILE_ALLIUM, TEX_ALLIUM);
    blit_png(&mut atlas, TILE_AZURE_BLUET, TEX_AZURE_BLUET);
    blit_png(&mut atlas, TILE_LILY_OF_THE_VALLEY, TEX_LILY_OF_THE_VALLEY);
    blit_png(&mut atlas, TILE_RED_TULIP, TEX_RED_TULIP);
    blit_png(&mut atlas, TILE_ORANGE_TULIP, TEX_ORANGE_TULIP);
    blit_png(&mut atlas, TILE_WHITE_TULIP, TEX_WHITE_TULIP);
    blit_png(&mut atlas, TILE_PINK_TULIP, TEX_PINK_TULIP);
    blit_png(&mut atlas, TILE_BLUE_ORCHID, TEX_BLUE_ORCHID);
    blit_png(&mut atlas, TILE_RED_MUSHROOM, TEX_RED_MUSHROOM);
    blit_png(&mut atlas, TILE_BROWN_MUSHROOM, TEX_BROWN_MUSHROOM);
    blit_png(&mut atlas, TILE_SUGAR_CANE, TEX_SUGAR_CANE);

    // Imported Medieval City palette (Stratum dark oak, slate, wool).
    let tile_bright = |atlas: &mut [u8], tile: u32, bytes: &[u8], gain: f32| {
        let (w, h, mut data) = decode_png(bytes);
        brighten(&mut data, gain, 0.0);
        blit(atlas, tile, &data, w, h);
    };
    tile_bright(&mut atlas, TILE_DARK_OAK_PLANKS, TEX_DARK_OAK_PLANKS, 1.55);
    tile_bright(&mut atlas, TILE_DARK_OAK_LOG_SIDE, TEX_DARK_OAK_LOG_SIDE, 1.55);
    blit_png(&mut atlas, TILE_DARK_OAK_LOG_TOP, TEX_DARK_OAK_LOG_TOP);
    blit_png(&mut atlas, TILE_DARK_OAK_LEAVES, TEX_DARK_OAK_LEAVES);
    tile_bright(&mut atlas, TILE_SLATE, TEX_SLATE, 1.15);
    tile_bright(&mut atlas, TILE_WHITE_WOOL, TEX_WHITE_WOOL, 1.0);
    tile_bright(&mut atlas, TILE_RED_WOOL, TEX_RED_WOOL, 1.12);
    tile_bright(&mut atlas, TILE_BLUE_WOOL, TEX_BLUE_WOOL, 1.2);
    tile_bright(&mut atlas, TILE_YELLOW_WOOL, TEX_YELLOW_WOOL, 1.0);
    tile_bright(&mut atlas, TILE_ORANGE_WOOL, TEX_ORANGE_WOOL, 1.0);
    tile_bright(&mut atlas, TILE_GREEN_WOOL, TEX_GREEN_WOOL, 1.15);
    tile_bright(&mut atlas, TILE_BLACK_WOOL, TEX_BLACK_WOOL, 2.0);
    tile_bright(&mut atlas, TILE_LIGHT_GRAY_WOOL, TEX_LIGHT_GRAY_WOOL, 1.05);

    // Procedural animal skins (no entity textures in the Stratum pack).
    for (tile, kind) in [
        (TILE_ANIMAL_COW, AnimalKind::Cow),
        (TILE_ANIMAL_SHEEP, AnimalKind::Sheep),
        (TILE_ANIMAL_PIG, AnimalKind::Pig),
        (TILE_ANIMAL_CHICKEN, AnimalKind::Chicken),
        (TILE_ANIMAL_RABBIT, AnimalKind::Rabbit),
    ] {
        let skin = build_animal_tile(kind);
        blit(&mut atlas, tile, &skin, TILE, TILE);
    }

    atlas
}

/// Animal skin species for the procedural skin tiles.
#[derive(Copy, Clone)]
pub enum AnimalKind {
    Cow,
    Sheep,
    Pig,
    Chicken,
    Rabbit,
}

/// Deterministic value-noise style speckle used to give the animal skins a
/// fur/feather texture instead of flat colour.
fn fur_noise(x: u32, y: u32, seed: u32) -> i32 {
    let mut h = x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263) ^ seed.wrapping_mul(2246822519);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 31) as i32 - 16
}

fn paint_fur(buf: &mut [u8], x0: u32, y0: u32, x1: u32, y1: u32, rgb: [i32; 3], seed: u32, amp: i32) {
    for y in y0..y1.min(TILE) {
        for x in x0..x1.min(TILE) {
            let n = fur_noise(x, y, seed) * amp / 16;
            let i = ((y * TILE + x) * 4) as usize;
            buf[i] = (rgb[0] + n).clamp(0, 255) as u8;
            buf[i + 1] = (rgb[1] + n).clamp(0, 255) as u8;
            buf[i + 2] = (rgb[2] + n).clamp(0, 255) as u8;
            buf[i + 3] = 255;
        }
    }
}

fn paint_disc(buf: &mut [u8], cx: i32, cy: i32, r: i32, rgb: [u8; 3]) {
    for y in (cy - r)..=(cy + r) {
        for x in (cx - r)..=(cx + r) {
            if x < 0 || y < 0 || x >= TILE as i32 || y >= TILE as i32 {
                continue;
            }
            let dx = x - cx;
            let dy = y - cy;
            if dx * dx + dy * dy <= r * r {
                let i = ((y as u32 * TILE + x as u32) * 4) as usize;
                buf[i] = rgb[0];
                buf[i + 1] = rgb[1];
                buf[i + 2] = rgb[2];
                buf[i + 3] = 255;
            }
        }
    }
}

/// Build a 128x128 skin tile in a 2x2 quadrant layout:
/// top-left = body, top-right = face, bottom-left = leg, bottom-right = accent.
fn build_animal_tile(kind: AnimalKind) -> Vec<u8> {
    let mut buf = vec![0u8; (TILE * TILE * 4) as usize];
    const Q: u32 = 64;
    let (body, face, leg, accent, seed) = match kind {
        AnimalKind::Cow => ([62, 44, 30], [236, 230, 220], [48, 36, 28], [230, 224, 210], 11),
        AnimalKind::Sheep => ([236, 228, 208], [74, 62, 52], [70, 58, 48], [244, 238, 222], 22),
        AnimalKind::Pig => ([238, 160, 166], [244, 176, 182], [220, 140, 148], [252, 206, 208], 33),
        AnimalKind::Chicken => ([244, 240, 232], [248, 244, 236], [222, 168, 46], [206, 54, 44], 44),
        AnimalKind::Rabbit => ([158, 126, 94], [170, 138, 104], [140, 110, 82], [240, 236, 228], 55),
    };
    // Body quadrant: fur base.
    paint_fur(&mut buf, 0, 0, Q, Q, body, seed, 46);
    // Face quadrant: fur base.
    paint_fur(&mut buf, Q, 0, 2 * Q, Q, face, seed + 1, 34);
    // Leg quadrant: fur base + darker hoof.
    paint_fur(&mut buf, 0, Q, Q, 2 * Q, leg, seed + 2, 30);
    // Accent quadrant: solid-ish.
    paint_fur(&mut buf, Q, Q, 2 * Q, 2 * Q, accent, seed + 3, 22);

    match kind {
        AnimalKind::Cow => {
            // Dark patches on the white body.
            paint_disc(&mut buf, 18, 20, 14, [38, 28, 20]);
            paint_disc(&mut buf, 48, 42, 12, [38, 28, 20]);
            paint_disc(&mut buf, 26, 54, 9, [38, 28, 20]);
            // Face: dark eye patches, eyes, pink muzzle.
            paint_disc(&mut buf, Q as i32 + 18, 22, 9, [40, 32, 26]);
            paint_disc(&mut buf, Q as i32 + 46, 22, 9, [40, 32, 26]);
            paint_disc(&mut buf, Q as i32 + 18, 22, 4, [16, 12, 10]);
            paint_disc(&mut buf, Q as i32 + 46, 22, 4, [16, 12, 10]);
            paint_disc(&mut buf, Q as i32 + 32, 46, 14, [226, 154, 156]);
            paint_disc(&mut buf, Q as i32 + 26, 44, 3, [90, 50, 52]);
            paint_disc(&mut buf, Q as i32 + 38, 44, 3, [90, 50, 52]);
            // Hooves.
            paint_fur(&mut buf, 0, 2 * Q - 12, Q, 2 * Q, [26, 20, 16], seed + 9, 12);
        }
        AnimalKind::Sheep => {
            // Woolly clumps on the body.
            for &(x, y, r) in &[(16, 18, 12), (44, 14, 11), (30, 44, 13), (52, 46, 10)] {
                paint_disc(&mut buf, x, y, r, [250, 246, 234]);
            }
            // Face: eyes and nose.
            paint_disc(&mut buf, Q as i32 + 20, 24, 4, [16, 12, 10]);
            paint_disc(&mut buf, Q as i32 + 44, 24, 4, [16, 12, 10]);
            paint_disc(&mut buf, Q as i32 + 32, 46, 8, [120, 96, 88]);
            // Hooves.
            paint_fur(&mut buf, 0, 2 * Q - 10, Q, 2 * Q, [30, 24, 20], seed + 9, 10);
        }
        AnimalKind::Pig => {
            // Snout, eyes.
            paint_disc(&mut buf, Q as i32 + 32, 42, 12, [232, 128, 140]);
            paint_disc(&mut buf, Q as i32 + 27, 41, 3, [120, 56, 66]);
            paint_disc(&mut buf, Q as i32 + 37, 41, 3, [120, 56, 66]);
            paint_disc(&mut buf, Q as i32 + 18, 22, 4, [24, 18, 16]);
            paint_disc(&mut buf, Q as i32 + 46, 22, 4, [24, 18, 16]);
        }
        AnimalKind::Chicken => {
            // Beak, eyes, wattle.
            paint_disc(&mut buf, Q as i32 + 32, 44, 7, [230, 170, 50]);
            paint_disc(&mut buf, Q as i32 + 19, 22, 3, [20, 16, 14]);
            paint_disc(&mut buf, Q as i32 + 45, 22, 3, [20, 16, 14]);
            paint_disc(&mut buf, Q as i32 + 32, 54, 5, [206, 54, 44]);
            // Wing tint on the body.
            paint_disc(&mut buf, 30, 32, 18, [226, 220, 210]);
        }
        AnimalKind::Rabbit => {
            // White cheeks and belly.
            paint_disc(&mut buf, Q as i32 + 16, 44, 9, [240, 236, 226]);
            paint_disc(&mut buf, Q as i32 + 48, 44, 9, [240, 236, 226]);
            paint_disc(&mut buf, Q as i32 + 32, 46, 5, [214, 140, 146]);
            paint_disc(&mut buf, Q as i32 + 20, 22, 4, [20, 14, 12]);
            paint_disc(&mut buf, Q as i32 + 44, 22, 4, [20, 14, 12]);
        }
    }
    buf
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

    // Extended Stratum normal maps.
    blit_png(&mut atlas, TILE_SNOW, TEX_SNOW_N);
    blit_png(&mut atlas, TILE_SANDSTONE, TEX_SANDSTONE_N);
    blit_png(&mut atlas, TILE_SANDSTONE_TOP, TEX_SANDSTONE_TOP_N);
    blit_png(&mut atlas, TILE_GRAVEL, TEX_GRAVEL_N);
    blit_png(&mut atlas, TILE_CLAY, TEX_CLAY_N);
    blit_png(&mut atlas, TILE_ICE, TEX_ICE_N);
    blit_png(&mut atlas, TILE_MOSS_BLOCK, TEX_MOSS_BLOCK_N);
    blit_png(&mut atlas, TILE_MOSSY_COBBLESTONE, TEX_MOSSY_COBBLESTONE_N);
    blit_png(&mut atlas, TILE_STONE_BRICKS, TEX_STONE_BRICKS_N);
    blit_png(&mut atlas, TILE_OBSIDIAN, TEX_OBSIDIAN_N);
    blit_png(&mut atlas, TILE_DEEPSLATE, TEX_DEEPSLATE_N);
    blit_png(&mut atlas, TILE_BRICKS, TEX_BRICKS_N);
    blit_png(&mut atlas, TILE_BIRCH_WOOD_SIDE, TEX_BIRCH_WOOD_SIDE_N);
    blit_png(&mut atlas, TILE_BIRCH_WOOD_TOP, TEX_BIRCH_WOOD_TOP_N);
    blit_png(&mut atlas, TILE_BIRCH_LEAVES, TEX_BIRCH_LEAVES_N);
    blit_png(&mut atlas, TILE_SPRUCE_WOOD_SIDE, TEX_SPRUCE_WOOD_SIDE_N);
    blit_png(&mut atlas, TILE_SPRUCE_WOOD_TOP, TEX_SPRUCE_WOOD_TOP_N);
    blit_png(&mut atlas, TILE_SPRUCE_LEAVES, TEX_SPRUCE_LEAVES_N);
    blit_png(&mut atlas, TILE_PUMPKIN_SIDE, TEX_PUMPKIN_SIDE_N);
    blit_png(&mut atlas, TILE_PUMPKIN_TOP, TEX_PUMPKIN_TOP_N);
    blit_png(&mut atlas, TILE_HAY_SIDE, TEX_HAY_SIDE_N);
    blit_png(&mut atlas, TILE_HAY_TOP, TEX_HAY_TOP_N);
    blit_png(&mut atlas, TILE_BOOKSHELF, TEX_BOOKSHELF_N);

    // Imported Medieval City normal maps.
    blit_png(&mut atlas, TILE_DARK_OAK_PLANKS, TEX_DARK_OAK_PLANKS_N);
    blit_png(&mut atlas, TILE_DARK_OAK_LOG_SIDE, TEX_DARK_OAK_LOG_SIDE_N);
    blit_png(&mut atlas, TILE_DARK_OAK_LOG_TOP, TEX_DARK_OAK_LOG_TOP_N);
    blit_png(&mut atlas, TILE_DARK_OAK_LEAVES, TEX_DARK_OAK_LEAVES_N);
    blit_png(&mut atlas, TILE_SLATE, TEX_SLATE_N);
    blit_png(&mut atlas, TILE_WHITE_WOOL, TEX_WHITE_WOOL_N);
    blit_png(&mut atlas, TILE_RED_WOOL, TEX_RED_WOOL_N);
    blit_png(&mut atlas, TILE_BLUE_WOOL, TEX_BLUE_WOOL_N);
    blit_png(&mut atlas, TILE_YELLOW_WOOL, TEX_YELLOW_WOOL_N);
    blit_png(&mut atlas, TILE_ORANGE_WOOL, TEX_ORANGE_WOOL_N);
    blit_png(&mut atlas, TILE_GREEN_WOOL, TEX_GREEN_WOOL_N);
    blit_png(&mut atlas, TILE_BLACK_WOOL, TEX_BLACK_WOOL_N);
    blit_png(&mut atlas, TILE_LIGHT_GRAY_WOOL, TEX_LIGHT_GRAY_WOOL_N);

    // Plants are flat cutout billboards — give them a flat (0,0,1) normal so
    // they don't pick up spurious normal-mapped shading. Animal skin tiles
    // get the same flat normal.
    let flat = flat_normal_tile();
    for tile in [
        TILE_TALL_GRASS,
        TILE_DANDELION,
        TILE_POPPY,
        TILE_CORNFLOWER,
        TILE_SEAGRASS,
        TILE_KELP,
        TILE_LILY_PAD,
        TILE_FERN,
        TILE_DEAD_BUSH,
        TILE_OXEYE_DAISY,
        TILE_ALLIUM,
        TILE_AZURE_BLUET,
        TILE_LILY_OF_THE_VALLEY,
        TILE_RED_TULIP,
        TILE_ORANGE_TULIP,
        TILE_WHITE_TULIP,
        TILE_PINK_TULIP,
        TILE_BLUE_ORCHID,
        TILE_RED_MUSHROOM,
        TILE_BROWN_MUSHROOM,
        TILE_SUGAR_CANE,
        TILE_ANIMAL_COW,
        TILE_ANIMAL_SHEEP,
        TILE_ANIMAL_PIG,
        TILE_ANIMAL_CHICKEN,
        TILE_ANIMAL_RABBIT,
    ] {
        blit(&mut atlas, tile, &flat, TILE, TILE);
    }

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
                // Alpha-weighted box downsample: leaf textures are mostly
                // semi-transparent pixels, so a plain average dilutes the
                // alpha (and colour) toward 0 at each mip level — distant
                // canopies then fall below the cutout threshold and vanish.
                // Weighting by alpha keeps the opaque pixels dominant.
                let mut acc = [0u32; 4];
                let mut wsum = 0u32;
                for dy in 0..2 {
                    for dx in 0..2 {
                        let sx = x * 2 + dx;
                        let sy = y * 2 + dy;
                        let si = ((sy * w + sx) * 4) as usize;
                        let a = cur[si + 3] as u32;
                        let wgt = if a == 0 { 1 } else { a };
                        for c in 0..4 {
                            acc[c] += cur[si + c] as u32 * wgt;
                        }
                        wsum += wgt;
                    }
                }
                let di = ((y * nw + x) * 4) as usize;
                for c in 0..4 {
                    next[di + c] = (acc[c] / wsum) as u8;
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