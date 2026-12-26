//! Vanilla Minecraft world generation via the vendored Soulshale crates
//! (https://github.com/hthoene/soulshale, Apache-2.0).
//!
//! Soulshale implements Minecraft's real noise/density terrain, biomes, surface
//! rules, aquifers, carvers and feature decoration. This module runs that
//! generator and converts the generated chunks into this game's compact block
//! set so the renderer draws real Minecraft terrain (plains, forests, oceans,
//! hills, caves, trees, flowers) instead of procedural noise.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use serde_json::json;
use soulshale_base::ChunkPos;
use soulshale_chunk::facts;
use soulshale_data::block::{BlockState, STATE_COUNT};
use soulshale_datapack::LoadedPacks;
use soulshale_worldgen::{
    DimensionSpec, NeighbourBiomes, ProtoChunk, ReferencedStarts, TerrainGenerator, TerrainJob,
};

use crate::world::{Block, CHUNK_SIZE, VANILLA_Y_OFFSET, WORLD_HEIGHT};

/// Directory of the extracted Vanilla data pack (copied from Soulshale's
/// per-machine cache into the repository so the game is self-contained).
const PACK_DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/vendor/soulshale/data/vanilla-pack/61082a6d523bb729ae1e775a0c3c74bdee576c27"
);

/// Install Soulshale's per-state chunk facts (required by the generator and
/// feature decoration). Mirrors Soulshale's own test support.
fn install_facts(packs: &LoadedPacks) {
    let motion =
        soulshale_worldgen::blocks::BlockSet::from_tag(packs, "minecraft:blocks_motion_in_heightmap");
    let motion_no_leaves = soulshale_worldgen::blocks::BlockSet::from_tag(
        packs,
        "minecraft:blocks_motion_in_heightmap_no_leaves",
    );
    let flags: Vec<u8> = (0..STATE_COUNT)
        .map(|id| {
            let state = BlockState(id as u16);
            let mut f = 0;
            if state.is_air() {
                f |= facts::AIR;
            }
            if state.random_ticks() {
                f |= facts::RANDOM_TICKING;
            }
            if !state.fluid_state().is_empty() {
                f |= facts::FLUID;
            }
            if motion.contains(state) {
                f |= facts::BLOCKS_MOTION;
            }
            if motion_no_leaves.contains(state) {
                f |= facts::BLOCKS_MOTION_NO_LEAVES;
            }
            f
        })
        .collect();
    let biome_count = packs
        .registry("minecraft:worldgen/biome")
        .map_or(0, |r| r.entries().len() as u32);
    facts::install(facts::Tables {
        block_flags: Box::leak(flags.into_boxed_slice()),
        biome_count,
    });
}

/// Map a Vanilla block name to this game's block palette. Anything not in the
/// palette falls back to a closest-looking block so terrain stays solid.
fn map_block(name: &str) -> Block {
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    match n {
        "air" | "cave_air" | "void_air" => Block::Air,
        "water" | "bubble_column" => Block::Water,
        "bedrock" => Block::Bedrock,
        "grass_block" => Block::Grass,
        "dirt" | "coarse_dirt" | "podzol" | "rooted_dirt" | "mud" | "mycelium" | "packed_mud" => {
            Block::Dirt
        }
        "moss_block" => Block::MossBlock,
        "clay" => Block::Clay,
        "sand" | "red_sand" | "suspicious_sand" => Block::Sand,
        "gravel" | "suspicious_gravel" => Block::Gravel,
        "stone" | "granite" | "diorite" | "andesite" | "tuff" | "calcite" | "basalt"
        | "smooth_basalt" | "dripstone_block" | "pointed_dripstone" | "lava" | "magma_block" => {
            Block::Stone
        }
        "deepslate" | "cobbled_deepslate" => Block::Deepslate,
        "sandstone" | "smooth_sandstone" => Block::Sandstone,
        "red_sandstone" => Block::Sand,
        "snow_block" | "snow" | "powder_snow" => Block::Snow,
        "ice" | "packed_ice" | "blue_ice" | "frosted_ice" => Block::Ice,
        "cobblestone" => Block::Cobblestone,
        "mossy_cobblestone" => Block::MossyCobblestone,
        "stone_bricks" | "mossy_stone_bricks" | "cracked_stone_bricks"
        | "chiseled_stone_bricks" => Block::StoneBricks,
        "obsidian" | "crying_obsidian" => Block::Obsidian,
        "bricks" => Block::Bricks,
        "glass" | "tinted_glass" | "glass_pane" => Block::Glass,
        "pumpkin" | "carved_pumpkin" | "jack_o_lantern" => Block::Pumpkin,
        "hay_block" => Block::Hay,
        "bookshelf" => Block::Bookshelf,
        "dandelion" => Block::Dandelion,
        "poppy" => Block::Poppy,
        "blue_orchid" => Block::BlueOrchid,
        "allium" => Block::Allium,
        "azure_bluet" => Block::AzureBluet,
        "red_tulip" => Block::RedTulip,
        "orange_tulip" => Block::OrangeTulip,
        "white_tulip" => Block::WhiteTulip,
        "pink_tulip" => Block::PinkTulip,
        "oxeye_daisy" => Block::OxeyeDaisy,
        "cornflower" => Block::Cornflower,
        "lily_of_the_valley" => Block::LilyOfTheValley,
        "red_mushroom" => Block::RedMushroom,
        "brown_mushroom" => Block::BrownMushroom,
        "torchflower" | "sunflower" | "lilac" | "rose_bush" | "peony" | "wildflowers"
        | "pitcher_plant" => Block::Poppy,
        "short_grass" | "grass" | "tall_grass" => Block::TallGrass,
        "fern" | "large_fern" => Block::Fern,
        "dead_bush" | "bush" | "firefly_bush" | "sweet_berry_bush" => Block::DeadBush,
        "seagrass" | "tall_seagrass" => Block::Seagrass,
        "kelp" | "kelp_plant" => Block::Kelp,
        "lily_pad" => Block::LilyPad,
        "sugar_cane" => Block::SugarCane,
        other => {
            if other.contains("birch") && other.ends_with("_leaves") {
                Block::BirchLeaves
            } else if other.contains("spruce") && other.ends_with("_leaves") {
                Block::SpruceLeaves
            } else if other.ends_with("_leaves") || other.ends_with("_wart_block") {
                Block::Leaves
            } else if other.contains("birch") && (other.ends_with("_log") || other.ends_with("_wood"))
            {
                Block::BirchWood
            } else if other.contains("spruce")
                && (other.ends_with("_log") || other.ends_with("_wood"))
            {
                Block::SpruceWood
            } else if other.ends_with("_log") || other.ends_with("_wood") || other.ends_with("_stem")
            {
                Block::Wood
            } else if other.ends_with("_planks") {
                Block::Planks
            } else {
                Block::Stone
            }
        }
    }
}

/// Cached terrain for recently generated chunks; chunks stay in the cache so
/// edits and later feature spills keep working as the player roams.
struct CachedChunk {
    proto: ProtoChunk,
    terrain: bool,
    decorated: bool,
    /// The chunk has been returned to the game at least once.
    sent: bool,
    /// Modified by a neighbour's feature spill since it was last returned.
    dirty: bool,
    /// Hash of the block array last delivered to the game (to skip resending
    /// unchanged chunks after a neighbour's decoration pass).
    delivered_hash: u64,
}

/// Fast non-cryptographic hash of a block array (FNV-1a style mixing).
fn hash_blocks(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for chunk in data.chunks(8) {
        let mut buf = [0u8; 8];
        buf[..chunk.len()].copy_from_slice(chunk);
        h ^= u64::from_le_bytes(buf);
        h = h.wrapping_mul(0x100_0000_01b3);
        h ^= h >> 29;
    }
    h
}

pub struct VanillaWorld {
    generator: std::sync::Arc<TerrainGenerator>,
    cache: HashMap<(i32, i32), CachedChunk>,
}

impl VanillaWorld {
    pub fn new(seed: i64) -> Option<Self> {
        if !std::path::Path::new(PACK_DIR).exists() {
            eprintln!("[vanilla] data pack missing at {PACK_DIR}; using procedural terrain");
            return None;
        }
        let pack_path = PathBuf::from(PACK_DIR);
        let packs = soulshale_datapack::load(&[pack_path.as_path()]).ok()?;
        install_facts(&packs);
        let source = json!({"type": "minecraft:multi_noise", "preset": "minecraft:overworld"});
        let spec = DimensionSpec {
            noise_settings: "minecraft:overworld",
            biome_source: &source,
            // Full Vanilla overworld dimension (-64..320); extraction below
            // takes the slice starting at `VANILLA_Y_OFFSET` that fits the
            // game's world height.
            min_y: -64,
            height: 384,
            has_sky_light: true,
        };
        let generator = TerrainGenerator::new(&packs, spec, seed).ok()?;
        eprintln!(
            "[vanilla] Soulshale terrain generator ready (seed {seed}, sea level {})",
            generator.sea_level()
        );
        Some(Self {
            generator: std::sync::Arc::new(generator),
            cache: HashMap::new(),
        })
    }

    /// Shared handle to the same generator (safe to call from other threads;
    /// used by the far-LOD height queries).
    pub fn handle(&self) -> Self {
        Self {
            generator: std::sync::Arc::clone(&self.generator),
            cache: HashMap::new(),
        }
    }

    /// Approximate terrain surface height at a world column (no surface rules
    /// or carvers): the noise column's top, in game y coordinates. Used for the
    /// distant far-LOD heightmap. Returns `None` if the column is empty.
    pub fn height_at(&self, x: i32, z: i32) -> Option<i32> {
        // Sample the motion-blocking heightmap in the full generator dimension.
        let level = soulshale_worldgen::structure::LevelHeight { min_y: -64, height: 384 };
        let h = self
            .generator
            .base_height(x, z, soulshale_chunk::HeightmapKind::MotionBlocking, level);
        // base_height returns the first free y above the topmost solid; the
        // generator dimension starts at -64, game y 0 corresponds to -64.
        Some(h - VANILLA_Y_OFFSET)
    }

    /// Number of chunks currently held in the generator cache.
    pub fn cache_len(&self) -> usize {
        self.cache.len()
    }

    /// Generate terrain and features for `targets` (chunks the game wants now).
    ///
    /// Returns block arrays for the requested chunks plus any neighbours in
    /// `existing` that were modified by cross-chunk feature writes (so the
    /// game can remesh them).
    pub fn generate_chunks(
        &mut self,
        targets: &[(i32, i32)],
        existing: &HashSet<(i32, i32)>,
    ) -> HashMap<(i32, i32), Vec<u8>> {
        let mut out = HashMap::new();
        if targets.is_empty() {
            return out;
        }

        // Evict cached chunks far from the area being generated.
        let anchor = targets[0];
        let keep = crate::world::DEFAULT_VIEW_RADIUS_CHUNKS + 7;
        self.cache.retain(|&(cx, cz), e| {
            // Never evict a chunk that has not been delivered to the game yet.
            !e.sent || ((cx - anchor.0).abs() <= keep && (cz - anchor.1).abs() <= keep)
        });

        let todo: Vec<(i32, i32)> = targets
            .iter()
            .copied()
            .filter(|c| !self.cache.get(c).map_or(false, |e| e.decorated))
            .collect();
        if todo.is_empty() {
            for &c in targets {
                if let Some(entry) = self.cache.get_mut(&c) {
                    entry.sent = true;
                    entry.dirty = false;
                    let data = extract_blocks(&entry.proto);
                    entry.delivered_hash = hash_blocks(&data);
                    out.insert(c, data);
                }
            }
            // Existing chunks dirtied by an earlier spill (e.g. queued before
            // the spill arrived) also need refreshing â€” but only resend if the
            // extracted blocks actually changed.
            let dirty: Vec<(i32, i32)> = self
                .cache
                .iter()
                .filter(|(c, e)| e.sent && e.dirty && existing.contains(c))
                .map(|(c, _)| *c)
                .collect();
            for c in dirty {
                if let Some(entry) = self.cache.get_mut(&c) {
                    entry.dirty = false;
                    let data = extract_blocks(&entry.proto);
                    let h = hash_blocks(&data);
                    if h != entry.delivered_hash {
                        entry.delivered_hash = h;
                        out.insert(c, data);
                    }
                }
            }
            return out;
        }

        // Terrain needs a 1-chunk margin of biomes; feature decoration needs a
        // 1-chunk margin of terrain (the features write into a 3x3 area).
        let biome_area = expand_bbox(&todo, 2);
        let terrain_area = expand_bbox(&todo, 1);

        // 1. Biomes for the biome area.
        let mut biome_coords = Vec::new();
        let mut biome_chunks: HashMap<(i32, i32), ProtoChunk> = HashMap::new();
        for cz in biome_area.1..=biome_area.3 {
            for cx in biome_area.0..=biome_area.2 {
                biome_coords.push((cx, cz));
                let ch = self.generator.new_chunk(ChunkPos::new(cx, cz));
                biome_chunks.insert((cx, cz), ch);
            }
        }
        {
            let mut batch: Vec<ProtoChunk> = std::mem::take(&mut biome_coords)
                .into_iter()
                .map(|c| biome_chunks.remove(&c).unwrap())
                .collect();
            self.generator.generate_biomes(&mut batch);
            for (i, chunk) in batch.into_iter().enumerate() {
                let c = (biome_area.0 + (i as i32 % (biome_area.2 - biome_area.0 + 1)),
                         biome_area.1 + (i as i32 / (biome_area.2 - biome_area.0 + 1)));
                biome_chunks.insert(c, chunk);
            }
        }

        // 2. Terrain for uncached chunks in the terrain area.
        let mut job_coords = Vec::new();
        for cz in terrain_area.1..=terrain_area.3 {
            for cx in terrain_area.0..=terrain_area.2 {
                if !self.cache.get(&(cx, cz)).map_or(false, |e| e.terrain) {
                    job_coords.push((cx, cz));
                }
            }
        }
        if !job_coords.is_empty() {
            let mut jobs: Vec<TerrainJob> = Vec::with_capacity(job_coords.len());
            for &(cx, cz) in &job_coords {
                let neighbours = NeighbourBiomes::collect(|ox, oz| {
                    &biome_chunks[&(cx + ox, cz + oz)]
                });
                jobs.push(TerrainJob {
                    chunk: biome_chunks[&(cx, cz)].clone(),
                    neighbours,
                    structures: ReferencedStarts::empty(),
                    blender: None,
                });
            }
            self.generator.generate_terrain(&mut jobs);
            for ((cx, cz), job) in job_coords.into_iter().zip(jobs.into_iter()) {
                self.cache.insert(
                    (cx, cz),
                    CachedChunk {
                        proto: job.chunk,
                        terrain: true,
                        decorated: false,
                        sent: false,
                        dirty: false,
                        delivered_hash: 0,
                    },
                );
            }
        }

        // 3. Decorate each target chunk in its 3x3 terrain area.
        let mut touched: HashSet<(i32, i32)> = HashSet::new();
        for &(tx, tz) in &todo {
            let coords9: Vec<(i32, i32)> = (-1..=1)
                .flat_map(|dz| (-1..=1).map(move |dx| (tx + dx, tz + dz)))
                .collect();
            if coords9
                .iter()
                .any(|c| !self.cache.get(c).map_or(false, |e| e.terrain))
            {
                continue;
            }
            // Remove the 9 chunks, decorate the centre, then put them back.
            let mut taken: Vec<CachedChunk> = coords9
                .iter()
                .map(|c| self.cache.remove(c).unwrap())
                .collect();
            {
                let mut refs: Vec<&mut ProtoChunk> =
                    taken.iter_mut().map(|c| &mut c.proto).collect();
                let area: [&mut ProtoChunk; 9] = refs
                    .drain(..)
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap();
                self.generator
                    .generate_features(area, &ReferencedStarts::empty());
            }
            for (i, mut entry) in taken.into_iter().enumerate() {
                if i == 4 {
                    entry.decorated = true;
                } else if existing.contains(&coords9[i]) && entry.sent {
                    // A neighbour's features may have written into this chunk
                    // (trees/grass spilling over the border); refresh it.
                    entry.dirty = true;
                }
                let c = coords9[i];
                if existing.contains(&c) || targets.contains(&c) {
                    touched.insert(c);
                }
                self.cache.insert(c, entry);
            }
        }

        for c in touched {
            if let Some(entry) = self.cache.get_mut(&c) {
                let was_sent = entry.sent;
                entry.sent = true;
                entry.dirty = false;
                let data = extract_blocks(&entry.proto);
                let h = hash_blocks(&data);
                // A previously delivered chunk only needs resending when the
                // decoration pass actually altered its blocks.
                if !was_sent || h != entry.delivered_hash {
                    entry.delivered_hash = h;
                    out.insert(c, data);
                }
            }
        }
        out
    }
}

/// Bounding box (min_x, min_z, max_x, max_z) expanded by `margin`.
fn expand_bbox(coords: &[(i32, i32)], margin: i32) -> (i32, i32, i32, i32) {
    let mut min_x = i32::MAX;
    let mut min_z = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_z = i32::MIN;
    for &(x, z) in coords {
        min_x = min_x.min(x);
        min_z = min_z.min(z);
        max_x = max_x.max(x);
        max_z = max_z.max(z);
    }
    (
        min_x - margin,
        min_z - margin,
        max_x + margin,
        max_z + margin,
    )
}

/// Convert a generated ProtoChunk into this game's block array layout.
fn extract_blocks(chunk: &ProtoChunk) -> Vec<u8> {
    let cs = CHUNK_SIZE as i32;
    let mut data = vec![Block::Air as u8; CHUNK_SIZE * CHUNK_SIZE * WORLD_HEIGHT];
    let pos = chunk.pos();
    for lz in 0..cs {
        for lx in 0..cs {
            for ly in 0..WORLD_HEIGHT as i32 {
                let wy = VANILLA_Y_OFFSET + ly;
                let state = chunk.block(lx, wy, lz);
                if state.is_air() {
                    continue;
                }
                let block = map_block(state.block().name());
                if block == Block::Air {
                    continue;
                }
                let idx = (lx as usize)
                    + (lz as usize) * CHUNK_SIZE
                    + (ly as usize) * CHUNK_SIZE * CHUNK_SIZE;
                data[idx] = block as u8;
            }
        }
    }
    let _ = pos;
    data
}