//! Voxel world: terrain generation, chunk streaming, block editing and
//! raycasting.
//!
//! The world is *streamed*: chunks are generated on demand around the player and
//! unloaded once they fall far behind, so walking in any direction keeps
//! producing new terrain (the old fixed-radius world stopped at the edge).

/// Far LOD terrain: coarse columns covering this many blocks per sample.
/// Only used beyond the detailed voxel view distance (`VIEW_RADIUS_CHUNKS`)
/// around the player, out to `FAR_LOD_RADIUS_SAMPLES`, so the horizon shows
/// real (if simplified) terrain instead of ending at the detailed chunk
/// window. Disable with `VOXEL_NO_FAR=1`.
pub const FAR_LOD_CELL: i32 = 4;
pub const FAR_LOD_RADIUS_SAMPLES: i32 = 192;
pub const FAR_LOD_VIEW_CHUNKS: i32 = 16;

pub const CHUNK_SIZE: usize = 16;
/// World height in blocks. This covers the whole Vanilla overworld dimension
/// (-64..320) so ocean floors and caves below sea level are never cut off.
/// (The old 128-block slice started at Vanilla y=40, which truncated the deep
/// ocean floor, making the sea look shallow and letting you see through the
/// seabed at deep spots.)
pub const WORLD_HEIGHT: usize = 384;
/// Vanilla sea level (top water block at y=62) mapped to game y=126.
pub const SEA_LEVEL: i32 = 126;

/// Vanilla (Soulshale-generated) terrain is translated up by 64 blocks so
/// Vanilla sea level (63, top water block at 62) lines up with the game's
/// `SEA_LEVEL` (126). Game y=0 is Vanilla y=-64; Vanilla y=319 is game y=383.
pub const VANILLA_Y_OFFSET: i32 = -64;

/// Default number of chunks around the player kept loaded with full voxel
/// detail (12 chunks = 192 blocks in every direction). The real radius is a
/// runtime setting: `World::view_radius_chunks` (set with `/render <n>` or
/// `VOXEL_VIEW_RADIUS` at boot) so the detailed area can be widened or
/// narrowed without rebuilding. Beyond it only the coarse far LOD is drawn.
pub const DEFAULT_VIEW_RADIUS_CHUNKS: i32 = 12;
/// Chunks beyond this radius are unloaded (a little larger than the view
/// radius so chunks don't thrash at the boundary). Use `unload_radius()`.
pub fn unload_radius(view_radius: i32) -> i32 {
    view_radius + 4
}

/// Read an env var, or a URL query parameter on wasm32 (the browser has no
/// process environment). On wasm32, `VOXEL_X=1` maps to `?VOXEL_X=1`.
pub fn env_var(name: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let window = web_sys::window()?;
        let location = window.location();
        let search = location.search().ok()?;
        if let Some(idx) = search.find(name) {
            let rest = &search[idx + name.len()..];
            if rest.starts_with('=') {
                let end = rest.find(['&', '#']).unwrap_or(rest.len());
                let v = &rest[1..end];
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
        None
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var(name).ok()
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Block {
    Air = 0,
    Grass = 1,
    Dirt = 2,
    Stone = 3,
    Sand = 4,
    Water = 5,
    Bedrock = 6,
    Cobblestone = 7,
    Wood = 8,
    Leaves = 9,
    Planks = 10,
    Glass = 11,
    TallGrass = 12,
    Dandelion = 13,
    Poppy = 14,
    Cornflower = 15,
    // Extended palette from the Stratum resource pack.
    Snow = 16,
    Ice = 17,
    Sandstone = 18,
    Gravel = 19,
    Clay = 20,
    MossBlock = 21,
    MossyCobblestone = 22,
    StoneBricks = 23,
    Obsidian = 24,
    Deepslate = 25,
    Bricks = 26,
    BirchWood = 27,
    BirchLeaves = 28,
    SpruceWood = 29,
    SpruceLeaves = 30,
    Pumpkin = 31,
    Hay = 32,
    Bookshelf = 33,
    // Underwater and ground plants.
    Seagrass = 34,
    Kelp = 35,
    LilyPad = 36,
    Fern = 37,
    DeadBush = 38,
    OxeyeDaisy = 39,
    Allium = 40,
    AzureBluet = 41,
    LilyOfTheValley = 42,
    RedTulip = 43,
    OrangeTulip = 44,
    WhiteTulip = 45,
    PinkTulip = 46,
    BlueOrchid = 47,
    RedMushroom = 48,
    BrownMushroom = 49,
    SugarCane = 50,
    // Blocks added for the imported Minecraft "Medieval City" region
    // (harbour town with a Gothic cathedral: timber framing, slate roofs,
    // sails, banners and market awnings).
    DarkOak = 51,
    DarkOakLeaves = 52,
    DarkOakWood = 53,
    Slate = 54,
    WhiteWool = 55,
    RedWool = 56,
    BlueWool = 57,
    YellowWool = 58,
    OrangeWool = 59,
    GreenWool = 60,
    BlackWool = 61,
    LightGrayWool = 62,
}

impl Block {
    pub fn from_u8(v: u8) -> Block {
        match v {
            1 => Block::Grass,
            2 => Block::Dirt,
            3 => Block::Stone,
            4 => Block::Sand,
            5 => Block::Water,
            6 => Block::Bedrock,
            7 => Block::Cobblestone,
            8 => Block::Wood,
            9 => Block::Leaves,
            10 => Block::Planks,
            11 => Block::Glass,
            12 => Block::TallGrass,
            13 => Block::Dandelion,
            14 => Block::Poppy,
            15 => Block::Cornflower,
            16 => Block::Snow,
            17 => Block::Ice,
            18 => Block::Sandstone,
            19 => Block::Gravel,
            20 => Block::Clay,
            21 => Block::MossBlock,
            22 => Block::MossyCobblestone,
            23 => Block::StoneBricks,
            24 => Block::Obsidian,
            25 => Block::Deepslate,
            26 => Block::Bricks,
            27 => Block::BirchWood,
            28 => Block::BirchLeaves,
            29 => Block::SpruceWood,
            30 => Block::SpruceLeaves,
            31 => Block::Pumpkin,
            32 => Block::Hay,
            33 => Block::Bookshelf,
            34 => Block::Seagrass,
            35 => Block::Kelp,
            36 => Block::LilyPad,
            37 => Block::Fern,
            38 => Block::DeadBush,
            39 => Block::OxeyeDaisy,
            40 => Block::Allium,
            41 => Block::AzureBluet,
            42 => Block::LilyOfTheValley,
            43 => Block::RedTulip,
            44 => Block::OrangeTulip,
            45 => Block::WhiteTulip,
            46 => Block::PinkTulip,
            47 => Block::BlueOrchid,
            48 => Block::RedMushroom,
            49 => Block::BrownMushroom,
            50 => Block::SugarCane,
            51 => Block::DarkOak,
            52 => Block::DarkOakLeaves,
            53 => Block::DarkOakWood,
            54 => Block::Slate,
            55 => Block::WhiteWool,
            56 => Block::RedWool,
            57 => Block::BlueWool,
            58 => Block::YellowWool,
            59 => Block::OrangeWool,
            60 => Block::GreenWool,
            61 => Block::BlackWool,
            62 => Block::LightGrayWool,
            _ => Block::Air,
        }
    }

    /// Solid blocks collide with the player and occlude neighbouring faces.
    pub fn is_solid(self) -> bool {
        !matches!(
            self,
            Block::Air
                | Block::Water
                | Block::Glass
                | Block::Leaves
                | Block::BirchLeaves
                | Block::SpruceLeaves
                | Block::TallGrass
                | Block::Dandelion
                | Block::Poppy
                | Block::Cornflower
                | Block::Seagrass
                | Block::Kelp
                | Block::LilyPad
                | Block::Fern
                | Block::DeadBush
                | Block::OxeyeDaisy
                | Block::Allium
                | Block::AzureBluet
                | Block::LilyOfTheValley
                | Block::RedTulip
                | Block::OrangeTulip
                | Block::WhiteTulip
                | Block::PinkTulip
                | Block::BlueOrchid
                | Block::RedMushroom
                | Block::BrownMushroom
                | Block::SugarCane
                | Block::DarkOakLeaves
        )
    }

    /// Blocks that let light/faces through (water, glass, air, leaves, plants).
    pub fn is_transparent(self) -> bool {
        matches!(
            self,
            Block::Air
                | Block::Water
                | Block::Glass
                | Block::Leaves
                | Block::BirchLeaves
                | Block::SpruceLeaves
                | Block::TallGrass
                | Block::Dandelion
                | Block::Poppy
                | Block::Cornflower
                | Block::Seagrass
                | Block::Kelp
                | Block::LilyPad
                | Block::Fern
                | Block::DeadBush
                | Block::OxeyeDaisy
                | Block::Allium
                | Block::AzureBluet
                | Block::LilyOfTheValley
                | Block::RedTulip
                | Block::OrangeTulip
                | Block::WhiteTulip
                | Block::PinkTulip
                | Block::BlueOrchid
                | Block::RedMushroom
                | Block::BrownMushroom
                | Block::SugarCane
                | Block::DarkOakLeaves
        )
    }

    /// Plants are rendered as cross-shaped billboards, not cubes.
    pub fn is_plant(self) -> bool {
        matches!(
            self,
            Block::TallGrass
                | Block::Dandelion
                | Block::Poppy
                | Block::Cornflower
                | Block::Seagrass
                | Block::Kelp
                | Block::Fern
                | Block::DeadBush
                | Block::OxeyeDaisy
                | Block::Allium
                | Block::AzureBluet
                | Block::LilyOfTheValley
                | Block::RedTulip
                | Block::OrangeTulip
                | Block::WhiteTulip
                | Block::PinkTulip
                | Block::BlueOrchid
                | Block::RedMushroom
                | Block::BrownMushroom
                | Block::SugarCane
        )
    }

    /// Leaf blocks (alpha cutout cubes rendered in the transparent pass).
    pub fn is_leaves(self) -> bool {
        matches!(
            self,
            Block::Leaves
                | Block::BirchLeaves
                | Block::SpruceLeaves
                | Block::DarkOakLeaves
        )
    }

    /// Tall plants are rendered taller than a single block.
    pub fn is_tall_plant(self) -> bool {
        matches!(self, Block::Kelp | Block::SugarCane)
    }

    /// Plants that float on the water surface.
    pub fn is_water_plant(self) -> bool {
        matches!(self, Block::LilyPad)
    }

    pub fn is_liquid(self) -> bool {
        matches!(self, Block::Water)
    }

    /// Human-readable name for the hotbar.
    #[allow(dead_code)]
    pub fn name(self) -> &'static str {
        match self {
            Block::Air => "Air",
            Block::Grass => "Grass",
            Block::Dirt => "Dirt",
            Block::Stone => "Stone",
            Block::Sand => "Sand",
            Block::Water => "Water",
            Block::Bedrock => "Bedrock",
            Block::Cobblestone => "Cobblestone",
            Block::Wood => "Wood",
            Block::Leaves => "Leaves",
            Block::Planks => "Planks",
            Block::Glass => "Glass",
            Block::TallGrass => "Tall Grass",
            Block::Dandelion => "Dandelion",
            Block::Poppy => "Poppy",
            Block::Cornflower => "Cornflower",
            Block::Snow => "Snow",
            Block::Ice => "Ice",
            Block::Sandstone => "Sandstone",
            Block::Gravel => "Gravel",
            Block::Clay => "Clay",
            Block::MossBlock => "Moss Block",
            Block::MossyCobblestone => "Mossy Cobblestone",
            Block::StoneBricks => "Stone Bricks",
            Block::Obsidian => "Obsidian",
            Block::Deepslate => "Deepslate",
            Block::Bricks => "Bricks",
            Block::BirchWood => "Birch Log",
            Block::BirchLeaves => "Birch Leaves",
            Block::SpruceWood => "Spruce Log",
            Block::SpruceLeaves => "Spruce Leaves",
            Block::Pumpkin => "Pumpkin",
            Block::Hay => "Hay Bale",
            Block::Bookshelf => "Bookshelf",
            Block::Seagrass => "Seagrass",
            Block::Kelp => "Kelp",
            Block::LilyPad => "Lily Pad",
            Block::Fern => "Fern",
            Block::DeadBush => "Dead Bush",
            Block::OxeyeDaisy => "Oxeye Daisy",
            Block::Allium => "Allium",
            Block::AzureBluet => "Azure Bluet",
            Block::LilyOfTheValley => "Lily of the Valley",
            Block::RedTulip => "Red Tulip",
            Block::OrangeTulip => "Orange Tulip",
            Block::WhiteTulip => "White Tulip",
            Block::PinkTulip => "Pink Tulip",
            Block::BlueOrchid => "Blue Orchid",
            Block::RedMushroom => "Red Mushroom",
            Block::BrownMushroom => "Brown Mushroom",
            Block::SugarCane => "Sugar Cane",
            Block::DarkOak => "Dark Oak Planks",
            Block::DarkOakLeaves => "Dark Oak Leaves",
            Block::DarkOakWood => "Dark Oak Log",
            Block::Slate => "Slate",
            Block::WhiteWool => "White Wool",
            Block::RedWool => "Red Wool",
            Block::BlueWool => "Blue Wool",
            Block::YellowWool => "Yellow Wool",
            Block::OrangeWool => "Orange Wool",
            Block::GreenWool => "Green Wool",
            Block::BlackWool => "Black Wool",
            Block::LightGrayWool => "Light Gray Wool",
        }
    }
}

/// Messages from the worldgen worker thread to the main thread.
pub struct GenMsg {
    /// The generated chunk's block array (new, or an existing chunk touched by
    /// a neighbour's cross-chunk features).
    pub coord: (i32, i32),
    pub data: Vec<u8>,
}

/// Request sent to the worldgen worker: the player's current chunk and the
/// radius to keep filled. The worker derives its own target list and streams
/// chunks back nearest-first.
pub struct GenJob {
    pub center: (i32, i32),
    pub radius: i32,
}

/// Handle to the background worldgen worker. Generation runs on its own
/// thread so the render loop never stalls while huge Vanilla chunks are
/// generated and decorated. On wasm32 there are no threads, so the worker
/// runs synchronously: `tx` is ignored and `rx` drains a queue filled by
/// `run_sync` (see below).
struct GenWorker {
    tx: std::sync::mpsc::Sender<GenJob>,
    rx: std::sync::mpsc::Receiver<GenMsg>,
    /// wasm32-only synchronous generator + delivered set + msg queue.
    #[cfg(target_arch = "wasm32")]
    sync_gen: Option<crate::vanilla::VanillaWorld>,
    #[cfg(target_arch = "wasm32")]
    sync_delivered: std::collections::HashSet<(i32, i32)>,
    #[cfg(target_arch = "wasm32")]
    sync_tx: std::sync::mpsc::Sender<GenMsg>,
}

pub struct World {
    pub chunks: std::collections::HashMap<(i32, i32), Vec<u8>>,
    pub seed: u64,
    /// Real Vanilla world generation via the vendored Soulshale crates (runs
    /// on the worldgen worker thread). `false` falls back to the built-in
    /// procedural heightmap.
    vanilla_enabled: bool,
    /// Shared handle to the Vanilla generator, for far-LOD height queries on
    /// the helper thread (None in the procedural fallback).
    vanilla_gen: Option<std::sync::Arc<crate::vanilla::VanillaWorld>>,
    worker: Option<GenWorker>,
    /// Hand-made Swiss alpine lake scene near spawn (None = pure procedural).
    pond: Option<crate::pond::Pond>,
    /// Hand-built Swiss region #2 (Zermatt / Matterhorn), placed away from
    /// the Interlaken valley. `None` until designed.
    zermatt: Option<crate::zermatt::Zermatt>,
    /// Hand-built region #3 (Paris), placed at its real spot on the world map.
    paris: Option<crate::paris::Paris>,
    /// Imported region #4: the "Medieval City" Minecraft save, rebuilt on a
    /// coastal spot of the whole-Earth map.
    medieval: Option<crate::medieval::Medieval>,
    /// Chunks already rewritten by the pond scene (so chunks are only ever
    /// rewritten from *natural* data, never twice).
    pond_applied: std::collections::HashSet<(i32, i32)>,
    /// Coarse far-LOD terrain heightmap (blocks per cell = `FAR_LOD_CELL`,
    /// origin `(far_ox, far_oz)`). `None` until built; rebuilt around a new
    /// center as the player travels.
    far_lod: Option<FarLod>,
    /// Building the far LOD on a helper thread (avoids a hitch on re-centers).
    far_lod_pending: Option<std::sync::mpsc::Receiver<FarLod>>,
    /// Chunks around the player kept loaded with full voxel detail. Runtime
    /// setting (`/render <n>` chunks, or `VOXEL_VIEW_RADIUS` at boot).
    pub view_radius_chunks: i32,
}

impl World {
    pub fn new() -> Self {
        // Fixed seed for reproducible terrain (change for variety).
        let seed = 0x5EED_1234_ABCD_0001u64;
        // Seed for the Vanilla generator.
        let vanilla_seed = 12345i64;
        let vanilla = crate::vanilla::VanillaWorld::new(vanilla_seed);
        let vanilla_enabled = vanilla.is_some();
        // Keep a shared handle for far-LOD height queries while the worker owns
        // the generating instance.
        let vanilla_gen = vanilla.as_ref().map(|v| std::sync::Arc::new(v.handle()));
        #[cfg(target_arch = "wasm32")]
        let worker = if let Some(gen) = vanilla {
            let (tx_job, _rx_job) = std::sync::mpsc::channel::<GenJob>();
            let (sync_tx, rx_msg) = std::sync::mpsc::channel::<GenMsg>();
            Some(GenWorker {
                tx: tx_job,
                rx: rx_msg,
                sync_gen: Some(gen),
                sync_delivered: std::collections::HashSet::new(),
                sync_tx,
            })
        } else {
            None
        };
        #[cfg(not(target_arch = "wasm32"))]
        let worker = if let Some(mut gen) = vanilla {
            let log = env_var("VOXEL_LOG").is_some();
            let (tx_job, rx_job) = std::sync::mpsc::channel::<GenJob>();
            let (tx_msg, rx_msg) = std::sync::mpsc::channel::<GenMsg>();
            std::thread::Builder::new()
                .name("worldgen".into())
                .spawn(move || {
                    // The worker keeps its own copy of the target list, which it
                    // rebuilds whenever the main thread sends a new center.
                    let mut delivered: std::collections::HashSet<(i32, i32)> =
                        std::collections::HashSet::new();
                    let mut pending: Option<GenJob> = None;
                    loop {
                        let job = match pending.take() {
                            Some(j) => j,
                            None => match rx_job.recv() {
                                Ok(j) => j,
                                Err(_) => break,
                            },
                        };
                        let mut center = job.center;
                        let mut radius = job.radius;
                        loop {
                            // Forget chunks the game has unloaded (mirrors its
                            // unload radius: view radius + 4) so they get
                            // resent if revisited.
                            let keep = crate::world::unload_radius(radius);
                            delivered.retain(|&(cx, cz)| {
                                (cx - center.0).abs() <= keep
                                    && (cz - center.1).abs() <= keep
                            });
                            // Pick the nearest missing targets, in small batches,
                            // so chunks reach the game quickly.
                            let mut missing: Vec<(i32, i32, i32)> = Vec::new();
                            for cx in (center.0 - radius)..=(center.0 + radius) {
                                for cz in (center.1 - radius)..=(center.1 + radius) {
                                    if !delivered.contains(&(cx, cz)) {
                                        let d = (cx - center.0).pow(2) + (cz - center.1).pow(2);
                                        missing.push((d, cx, cz));
                                    }
                                }
                            }
                            if missing.is_empty() {
                                break;
                            }
                            missing.sort_unstable();
                            // Keep each batch spatially contiguous: `generate_chunks`
                            // expands the batch bbox by a 2-chunk margin for biomes and
                            // 1 for terrain, so 8 targets spread around a large view
                            // ring would expand to the whole 65x65 area (at /render 32)
                            // and regenerate thousands of biome chunks per batch. Pick
                            // the nearest target and fill the batch from the missing
                            // chunks within a small window around it instead.
                            let (ax, az) = (missing[0].1, missing[0].2);
                            let batch: Vec<(i32, i32)> = missing
                                .iter()
                                .filter(|m| (m.1 - ax).abs() <= 3 && (m.2 - az).abs() <= 3)
                                .take(8)
                                .map(|m| (m.1, m.2))
                                .collect();
                            let gen_start = crate::time::Instant::now();
                            let gens = gen.generate_chunks(&batch, &delivered);
                            if log {
                                let elapsed_ms = gen_start.elapsed().as_secs_f32() * 1000.0;
                                eprintln!(
                                    "[gen] {} targets -> {} chunks in {:.0} ms ({:.1} ms/chunk) cache={}",
                                    batch.len(),
                                    gens.len(),
                                    elapsed_ms,
                                    elapsed_ms / batch.len().max(1) as f32,
                                    gen.cache_len()
                                );
                            }
                            for (coord, data) in gens {
                                delivered.insert(coord);
                                let _ = tx_msg.send(GenMsg { coord, data });
                            }
                            // Stop early if the main thread moved the view.
                            if let Ok(job) = rx_job.try_recv() {
                                pending = Some(job);
                                break;
                            }
                        }
                    }
                })
                .expect("spawn worldgen thread");
            Some(GenWorker { tx: tx_job, rx: rx_msg })
        } else {
            None
        };
        #[cfg(not(target_arch = "wasm32"))]
        let _ = &worker;
        Self {
            chunks: std::collections::HashMap::new(),
            seed,
            vanilla_enabled,
            vanilla_gen,
            worker,
            pond: None,
            zermatt: None,
            paris: None,
            medieval: None,
            pond_applied: std::collections::HashSet::new(),
            far_lod: None,
            far_lod_pending: None,
            view_radius_chunks: env_var("VOXEL_VIEW_RADIUS")
                .and_then(|v| v.parse::<i32>().ok())
                .map(|r| r.clamp(2, 32))
                .unwrap_or(DEFAULT_VIEW_RADIUS_CHUNKS),
        }
    }

    /// Multi-octave value-noise heightmap. Returns a terrain height in blocks.
    /// Uses integer-lattice hashing so there are no f64 precision artifacts
    /// (a huge float seed would quantise the sine terms into blocky steps).
    fn height_at(&self, x: i32, z: i32) -> i32 {
        let fx = x as f64;
        let fz = z as f64;
        let seed = self.seed;

        // Low-frequency continent shape: big hills and big basins. A second, lower
    // octave creates deep ocean basins far from land.
    let continent = value_noise(fx * 0.007, fz * 0.007, seed) * 14.0
                  + value_noise(fx * 0.018, fz * 0.018, seed ^ 0x9E37) * 5.0;

    // Bias upward so land dominates near spawn, but the deepest basins drop far
    // below sea level to form real oceans with depth.
    let base = SEA_LEVEL as f64 + 6.0 + continent;

    // Only roughen land well above the waterline; keep the lake floor and
    // shoreline smooth so water forms clean, contiguous bodies.
    let landness = ((base - SEA_LEVEL as f64 - 1.0) / 5.0).clamp(0.0, 1.0);
    let detail = value_noise(fx * 0.06, fz * 0.06, seed ^ 0xCDAB) * 2.5 * landness;

    (base + detail) as i32
}

    /// Deterministic per-column hash used to scatter trees.
    fn tree_hash(&self, x: i32, z: i32) -> u64 {
        let mut h = (x as u64)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (z as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB2F)
            ^ self.seed.wrapping_mul(0xD1B5_4A32_D192_ED83);
        h ^= h >> 33;
        h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
        h ^= h >> 33;
        h
    }

    pub fn generate_chunk(&mut self, cx: i32, cz: i32) {
        if self.chunks.contains_key(&(cx, cz)) {
            return;
        }
        let mut data = vec![Block::Air as u8; CHUNK_SIZE * WORLD_HEIGHT * CHUNK_SIZE];
        for lx in 0..CHUNK_SIZE as i32 {
            for lz in 0..CHUNK_SIZE as i32 {
                let wx = cx * CHUNK_SIZE as i32 + lx;
                let wz = cz * CHUNK_SIZE as i32 + lz;
                let h = self.height_at(wx, wz);
                // Inside a hand-built region the height model already has its
                // own sea floor and shoreline; don't dig it further.
                let in_region = self
                    .medieval
                    .as_ref()
                    .map_or(false, |m| m.contains(wx, wz));
                // Carve water beds deeper so oceans have real depth, but keep
                // the shoreline shallow: only dig out water that is already a
                // few blocks below sea level, and scale the extra depth with how
                // far below it is. This gives a clear shallow beach that drops
                // off into a deep ocean, instead of a wall of water at the shore.
                // Oceans get a deeper seabed well below sea level so the water is
                // deep enough to read as sea (turquoise shallows fading to deep
                // blue) instead of a thin sheet over brown ground.
                let h = if h < SEA_LEVEL && !in_region {
                    let below = SEA_LEVEL - h;
                    if below <= 2 {
                        h
                    } else {
                        // Depth = min 3 + 3x the sea depth, floored at y=8.
                        (SEA_LEVEL - (3 + below * 3)).max(8)
                    }
                } else {
                    h
                };
                for y in 0..WORLD_HEIGHT as i32 {
                    let block = if y == 0 {
                        Block::Bedrock
                    } else if y > h {
                        if y <= SEA_LEVEL { Block::Water } else { Block::Air }
                    } else if y == h {
                        if h <= SEA_LEVEL + 1 { Block::Sand } else { Block::Grass }
                    } else if y > h - 4 {
                        Block::Dirt
                    } else {
                        Block::Stone
                    };
                    let idx = (lx + lz * CHUNK_SIZE as i32 + y * CHUNK_SIZE as i32 * CHUNK_SIZE as i32) as usize;
                    data[idx] = block as u8;
                }
            }
        }
        // Continental European terrain (Alpine belt, foothills, distant sea)
        // replaces the Vanilla/procedural shape everywhere; the hand-built
        // Swiss regions blend on top of it below.
        crate::europe::apply_chunk(&mut data, cx, cz);
        crate::europe::decorate(&mut data, cx, cz);
        self.chunks.insert((cx, cz), data);
        // Trees are placed after the base terrain so they can span chunks.
        self.place_trees(cx, cz);
        // Scatter tall grass and flowers on grass surfaces.
        self.place_plants(cx, cz);
        // The Swiss lake scene, if it reaches this chunk.
        if let Some(pond) = self.pond.as_ref() {
            if pond.chunk_touched(cx, cz) {
                if let Some(d) = self.chunks.get_mut(&(cx, cz)) {
                    pond.apply(d, cx, cz);
                }
                self.pond_applied.insert((cx, cz));
            }
        }
        // The Zermatt region, if it reaches this chunk.
        if let Some(z) = self.zermatt.as_ref() {
            if z.chunk_touched(cx, cz) {
                if let Some(d) = self.chunks.get_mut(&(cx, cz)) {
                    z.apply(d, cx, cz);
                }
                self.pond_applied.insert((cx, cz));
            }
        }
        // The Paris region, if it reaches this chunk.
        if let Some(p) = self.paris.as_ref() {
            if p.chunk_touched(cx, cz) {
                if let Some(d) = self.chunks.get_mut(&(cx, cz)) {
                    p.apply(d, cx, cz);
                }
                self.pond_applied.insert((cx, cz));
            }
        }
        // The imported Medieval City, if it reaches this chunk.
        if let Some(m) = self.medieval.as_ref() {
            if m.chunk_touched(cx, cz) {
                if let Some(d) = self.chunks.get_mut(&(cx, cz)) {
                    m.apply(d, cx, cz);
                }
                self.pond_applied.insert((cx, cz));
            }
        }
    }

    /// Design the imported Medieval City region and rewrite any loaded chunks
    /// it touches.
    pub fn design_medieval(&mut self) -> Vec<(i32, i32)> {
        let Some(m) = crate::medieval::Medieval::design([0, 0]) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let keys: Vec<(i32, i32)> = self.chunks.keys().copied().collect();
        for (cx, cz) in keys {
            if m.chunk_touched(cx, cz) {
                if let Some(d) = self.chunks.get_mut(&(cx, cz)) {
                    m.apply(d, cx, cz);
                    out.push((cx, cz));
                }
                self.pond_applied.insert((cx, cz));
            }
        }
        let c = m.center;
        self.medieval = Some(m);
        eprintln!("[region] Medieval City at ({}, {})", c[0], c[1]);
        out
    }

    pub fn medieval(&self) -> Option<&crate::medieval::Medieval> {
        self.medieval.as_ref()
    }

    /// Design the Paris region (fixed at Paris' real spot on the world map)
    /// and rewrite any loaded chunks it touches.
    pub fn design_paris(&mut self) -> Vec<(i32, i32)> {
        let Some(p) = crate::paris::Paris::design([0, 0]) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let keys: Vec<(i32, i32)> = self.chunks.keys().copied().collect();
        for (cx, cz) in keys {
            if p.chunk_touched(cx, cz) {
                if let Some(d) = self.chunks.get_mut(&(cx, cz)) {
                    p.apply(d, cx, cz);
                    out.push((cx, cz));
                }
                self.pond_applied.insert((cx, cz));
            }
        }
        let c = p.center;
        self.paris = Some(p);
        eprintln!("[region] Paris at ({}, {})", c[0], c[1]);
        out
    }

    pub fn paris(&self) -> Option<&crate::paris::Paris> {
        self.paris.as_ref()
    }

    /// Design the Zermatt region relative to the Interlaken valley, rewrite
    /// any loaded chunks it touches and return those chunks' coordinates.
    pub fn design_zermatt(&mut self) -> Vec<(i32, i32)> {
        let Some(c) = self.pond.as_ref().map(|p| p.center) else {
            return Vec::new();
        };
        let Some(z) = crate::zermatt::Zermatt::design(c) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let keys: Vec<(i32, i32)> = self.chunks.keys().copied().collect();
        for (cx, cz) in keys {
            if z.chunk_touched(cx, cz) {
                if let Some(d) = self.chunks.get_mut(&(cx, cz)) {
                    z.apply(d, cx, cz);
                    out.push((cx, cz));
                }
                self.pond_applied.insert((cx, cz));
            }
        }
        self.zermatt = Some(z);
        out
    }

    pub fn zermatt(&self) -> Option<&crate::zermatt::Zermatt> {
        self.zermatt.as_ref()
    }

    /// Scatter tall grass and occasional flowers on exposed grass columns. This
    /// gives the lush, overgrown look of the reference SEUS scene.
    fn place_plants(&mut self, cx: i32, cz: i32) {
        for lx in 0..CHUNK_SIZE as i32 {
            for lz in 0..CHUNK_SIZE as i32 {
                let wx = cx * CHUNK_SIZE as i32 + lx;
                let wz = cz * CHUNK_SIZE as i32 + lz;
                let h = self.surface_height(wx, wz);
                if h <= SEA_LEVEL + 1 {
                    continue; // no plants on beaches / underwater
                }
                // The surface must be grass with air above.
                if self.get(wx, h, wz) != Block::Grass as u8 {
                    continue;
                }
                if self.get(wx, h + 1, wz) != Block::Air as u8 {
                    continue; // occupied by a tree trunk/leaves
                }
                let r = self.tree_hash(wx, wz);
                // Tall grass: moderate density (roughly 1 in 6 grass columns) so
                // it reads as scattered ground cover, not a solid green carpet.
                if r % 6 == 0 {
                    self.set_block_raw(wx, h + 1, wz, Block::TallGrass);
                } else if r % 53 == 1 {
                    // Sparse flowers.
                    let flower = match (r / 53) % 3 {
                        0 => Block::Dandelion,
                        1 => Block::Poppy,
                        _ => Block::Cornflower,
                    };
                    self.set_block_raw(wx, h + 1, wz, flower);
                }
            }
        }
    }

    /// Scatter a few simple trees on grass columns of this chunk.
    fn place_trees(&mut self, cx: i32, cz: i32) {
        for lx in 2..CHUNK_SIZE as i32 - 2 {
            for lz in 2..CHUNK_SIZE as i32 - 2 {
                let wx = cx * CHUNK_SIZE as i32 + lx;
                let wz = cz * CHUNK_SIZE as i32 + lz;
                let h = self.surface_height(wx, wz);
                if h <= SEA_LEVEL + 1 {
                    continue; // no trees on beaches / underwater
                }
                // Sparse: ~1 in 90 columns.
                if self.tree_hash(wx, wz) % 90 != 0 {
                    continue;
                }
                // Require grass on top.
                if self.get(wx, h, wz) != Block::Grass as u8 {
                    continue;
                }
                let trunk = 4 + (self.tree_hash(wx, wz) % 3) as i32;
                for dy in 1..=trunk {
                    self.set_block_raw(wx, h + dy, wz, Block::Wood);
                }
                // Leaf canopy.
                let top = h + trunk;
                for dy in -2..=1 {
                    let r: i32 = if dy >= 0 { 1 } else { 2 };
                    for dx in -r..=r {
                        for dz in -r..=r {
                            if dx == 0 && dz == 0 && dy <= 0 {
                                continue;
                            }
                            if dx.abs() == r && dz.abs() == r && dy == 1 {
                                continue;
                            }
                            self.set_block_raw(wx + dx, top + dy, wz + dz, Block::Leaves);
                        }
                    }
                }
            }
        }
    }

    /// Write a block without triggering mesh rebuilds (used during generation).
    fn set_block_raw(&mut self, x: i32, y: i32, z: i32, block: Block) {
        if y < 0 || y >= WORLD_HEIGHT as i32 {
            return;
        }
        let cx = x >> 4;
        let cz = z >> 4;
        let lx = (x & 15) as usize;
        let lz = (z & 15) as usize;
        if let Some(chunk) = self.chunks.get_mut(&(cx, cz)) {
            let idx = lx + lz * CHUNK_SIZE + (y as usize) * CHUNK_SIZE * CHUNK_SIZE;
            chunk[idx] = block as u8;
        }
    }

    /// Public block edit. Returns true if the block actually changed.
    pub fn set_block(&mut self, x: i32, y: i32, z: i32, block: Block) -> bool {
        if y < 0 || y >= WORLD_HEIGHT as i32 {
            return false;
        }
        let old = self.get(x, y, z);
        if old == block as u8 {
            return false;
        }
        self.set_block_raw(x, y, z, block);
        true
    }

    /// Read-only access to one chunk's block array (None if not loaded).
    /// Layout: `lx + lz * CHUNK_SIZE + y * CHUNK_SIZE * CHUNK_SIZE`.
    #[inline]
    pub fn chunk_data(&self, cx: i32, cz: i32) -> Option<&[u8]> {
        self.chunks.get(&(cx, cz)).map(|v| v.as_slice())
    }

    #[inline]
    pub fn chunk_loaded(&self, cx: i32, cz: i32) -> bool {
        self.chunks.contains_key(&(cx, cz))
    }

    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < 0 || y >= WORLD_HEIGHT as i32 {
            return 0;
        }
        let cx = x >> 4;
        let cz = z >> 4;
        let lx = (x & 15) as usize;
        let lz = (z & 15) as usize;
        let idx = lx + lz * CHUNK_SIZE + (y as usize) * CHUNK_SIZE * CHUNK_SIZE;
        self.chunks
            .get(&(cx, cz))
            .and_then(|c| c.get(idx).copied())
            .unwrap_or(0)
    }

    /// Block until at least `min_chunks` chunks are loaded (or `timeout` elapses),
/// used at startup so spawn selection has real terrain to inspect. Returns the
/// list of chunks received, while draining the worker.
    pub fn wait_for_initial_chunks(
        &mut self,
        min_chunks: usize,
        timeout: crate::time::Duration,
    ) -> Vec<(i32, i32)> {
        let deadline = crate::time::Instant::now() + timeout;
        let mut out = Vec::new();
        loop {
            out.extend(self.poll_worker());
            if self.chunks.len() >= min_chunks || crate::time::Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(crate::time::Duration::from_millis(5));
        }
        out
    }

    /// Drain any chunks finished by the worldgen worker without blocking.
    pub fn poll_worker(&mut self) -> Vec<(i32, i32)> {
        let mut out = Vec::new();
        if let Some(worker) = &self.worker {
            while let Ok(msg) = worker.rx.try_recv() {
                let mut data = msg.data;
                // Continental Europe shape first (Alps -> plains -> sea), then
                // the hand-built Swiss regions blend on top.
                crate::europe::apply_chunk(&mut data, msg.coord.0, msg.coord.1);
                crate::europe::decorate(&mut data, msg.coord.0, msg.coord.1);
                // The Swiss lake scene rewrites its region on delivery, so
                // chunks arriving later (or resent after a neighbour's
                // decoration spill) still get the hand-made terrain.
                if let Some(pond) = &self.pond {
                    if pond.chunk_touched(msg.coord.0, msg.coord.1) {
                        pond.apply(&mut data, msg.coord.0, msg.coord.1);
                        self.pond_applied.insert(msg.coord);
                    }
                }
                if let Some(z) = &self.zermatt {
                    if z.chunk_touched(msg.coord.0, msg.coord.1) {
                        z.apply(&mut data, msg.coord.0, msg.coord.1);
                        self.pond_applied.insert(msg.coord);
                    }
                }
                if let Some(p) = &self.paris {
                    if p.chunk_touched(msg.coord.0, msg.coord.1) {
                        p.apply(&mut data, msg.coord.0, msg.coord.1);
                        self.pond_applied.insert(msg.coord);
                    }
                }
                if let Some(m) = &self.medieval {
                    if m.chunk_touched(msg.coord.0, msg.coord.1) {
                        m.apply(&mut data, msg.coord.0, msg.coord.1);
                        self.pond_applied.insert(msg.coord);
                    }
                }
                self.chunks.insert(msg.coord, data);
                out.push(msg.coord);
            }
        }
        out
    }

    /// Topmost solid block in a world column (0 if none / unloaded).
    pub fn surface_height(&self, x: i32, z: i32) -> i32 {
        for y in (1..WORLD_HEIGHT as i32).rev() {
            if Block::from_u8(self.get(x, y, z)).is_solid() {
                return y;
            }
        }
        0
    }

    /// Mean surface height of a ring of sample points around `c`.
    pub fn ring_average(&self, c: [i32; 2], radius: i32) -> i32 {
        let mut sum = 0i64;
        let mut n = 0i64;
        for i in 0..16 {
            let a = (i as f32) * std::f32::consts::TAU / 16.0;
            let h = self.surface_height(
                c[0] + (a.cos() * radius as f32).round() as i32,
                c[1] + (a.sin() * radius as f32).round() as i32,
            );
            if h > 0 {
                sum += h as i64;
                n += 1;
            }
        }
        if n == 0 {
            0
        } else {
            (sum / n) as i32
        }
    }

    /// Score a candidate pond centre: wants land not too far below or above
    /// the surrounding ring (a lakeside meadow) and a reasonably flat area.
    /// Rejects sites where the lake would touch the ocean or hang off a cliff.
    pub fn score_pond_site(&self, c: [i32; 2]) -> i32 {
        let h = self.surface_height(c[0], c[1]);
        if h == 0 {
            return -1000; // chunk not loaded
        }
        if h <= SEA_LEVEL || h > SEA_LEVEL + 40 {
            return -1000;
        }
        let top = Block::from_u8(self.get(c[0], h, c[1]));
        let top_bonus = match top {
            Block::Grass | Block::MossBlock => 600,
            Block::Snow => 250,
            Block::Sand | Block::Dirt => 0,
            _ => return -300,
        };
        // Inner sample ring (lake body): every column must be land above sea
        // level so the carven basin never opens into the ocean.
        let mut land_ok = 0;
        let mut sum = 0i64;
        let mut n = 0i64;
        let mut hmin = i32::MAX;
        let mut hmax = i32::MIN;
        for i in 0..16 {
            let a = (i as f32) * std::f32::consts::TAU / 16.0;
            for &rad in &[10.0f32, 22.0, 34.0] {
                let hx = c[0] + (a.cos() * rad).round() as i32;
                let hz = c[1] + (a.sin() * rad).round() as i32;
                let hh = self.surface_height(hx, hz);
                if hh > SEA_LEVEL + 1 {
                    land_ok += 1;
                }
                let t = Block::from_u8(self.get(hx, hh, hz));
                if matches!(t, Block::Grass | Block::MossBlock | Block::Dirt | Block::Snow) {
                    sum += hh as i64;
                    n += 1;
                }
                hmin = hmin.min(hh);
                hmax = hmax.max(hh);
            }
        }
        if land_ok < 44 {
            return -800; // touches ocean / low ground
        }
        if n < 30 {
            return -400;
        }
        let ring = (sum / n) as i32;
        let diff = (h as i64 - ring as i64).abs() as i32;
        if diff > 16 {
            return -700;
        }
        let _ = (hmin, hmax);
        // Flatness of the 7x7 around the centre.
        let mut flat = 0i32;
        for ox in -3..=3 {
            for oz in -3..=3 {
                let hh = self.surface_height(c[0] + ox, c[1] + oz);
                if hh != 0 && (hh - h).abs() <= 4 {
                    flat += 1;
                }
            }
        }
        if flat < 28 {
            return -500;
        }
        500 - diff * 8 + flat * 6 + top_bonus
    }

    /// Design the Swiss alpine lake near the spawn, rewrite every loaded chunk
    /// it touches, and return the shore spawn point (position, yaw, pitch)
    /// looking across the lake. Later chunks get the scene applied on delivery.
    pub fn design_pond(
        &mut self,
        spawn: [f32; 3],
    ) -> Option<(crate::pond::Pond, Vec<(i32, i32)>, ([f32; 3], f32, f32))> {
        use std::f32::consts::TAU;
        let pond = crate::pond::Pond::design(self, spawn)?;
        let touched = self.apply_pond_loaded(&pond);
        self.pond = Some(pond.clone());
        // Spawn on the shore on the side nearest to the original spawn that has
        // an open view (low ground behind the camera) so the mountain cliff
        // doesn't wall off the view.
        let dx0 = spawn[0] - pond.center[0] as f32;
        let dz0 = spawn[2] - pond.center[1] as f32;
        let spawn_ang = if dx0.abs() + dz0.abs() < 1.0 {
            0.6
        } else {
            dz0.atan2(dx0)
        };
        let spawn_ang = spawn_ang + 0.14;
        let shore_d = pond.lake_r(spawn_ang) + 1.9;
        let mut best: Option<(i32, f32, i32, i32)> = None; // score, ang, px, pz
        for k in 0..32u32 {
            let a = spawn_ang + (k as f32) * TAU / 32.0;
            let shore_a = pond.lake_r(a) + 1.9;
            let _ = shore_d;
            let px = pond.center[0] + (a.cos() * shore_a).round() as i32;
            let pz = pond.center[1] + (a.sin() * shore_a).round() as i32;
            // Surrounding terrain height around the viewpoint (sides and back,
            // excluding the direction toward the lake): prefer an open
            // lakeside meadow over a cliff hugging the camera.
            let mut surround_h = 0i32;
            let mut n = 0i32;
            for s in 0..12u32 {
                let a2 = a + 0.6 + s as f32 * (TAU - 1.2) / 11.0;
                for &r in &[10.0f32, 18.0] {
                    let hx = px + (a2.cos() * r).round() as i32;
                    let hz = pz + (a2.sin() * r).round() as i32;
                    let h = self.surface_height(hx, hz);
                    if h > 0 {
                        surround_h += h;
                        n += 1;
                    }
                }
            }
            let avg_h = if n > 0 { surround_h / n } else { 0 };
            let behind_me = self.surface_height(
                px + (a.cos() * 12.0).round() as i32,
                pz + (a.sin() * 12.0).round() as i32,
            );
            let gy = self.surface_height(px, pz);
            if gy <= pond.wy {
                continue;
            }
            // Want the bank beside/behind to be a low meadow (â‰ˆ bank height,
            // not a mountain wall), with the mountain behind the far shore.
            let excess = (avg_h - (pond.wy + 6)).max(0) + (behind_me - (pond.wy + 6)).max(0);
            let ang_delta = (k.min(32 - k) as f32) * (TAU / 32.0);
            let score = -excess * 10 - (ang_delta * 15.0) as i32;
            if best.as_ref().map_or(true, |b| score > b.0) {
                best = Some((score, a, px, pz));
            }
        }
        let (_, ang, px, pz) = best.unwrap_or_else(|| {
            let sd = pond.lake_r(spawn_ang) + 1.9;
            (
                0,
                spawn_ang,
                pond.center[0] + (spawn_ang.cos() * sd).round() as i32,
                pond.center[1] + (spawn_ang.sin() * sd).round() as i32,
            )
        });
        let gy = self.surface_height(px, pz);
        if gy == 0 {
            return None;
        }
        // `gy` is the ground block's index; its top surface is at gy + 1.
        // Stand the player's feet on that surface (eye height 1.62).
        let pos = [px as f32 + 0.5, gy as f32 + 1.0 + 1.62, pz as f32 + 0.5];
        // Camera forward is (sin(yaw), _, cos(yaw)); aim at the lake centre,
        // tilted slightly down to frame the water.
        let to_x = pond.center[0] as f32 - pos[0];
        let to_z = pond.center[1] as f32 - pos[2];
        let yaw = to_x.atan2(to_z);
        let _ = ang;
        // Tilt slightly up so the shore, village and snow-capped peaks are
        // all in frame.
        Some((pond, touched, (pos, yaw, 0.07)))
    }

    /// Apply the pond scene to loaded chunks that fall inside its region
    /// (each chunk at most once, tracked in `pond_applied`).
    fn apply_pond_loaded(&mut self, pond: &crate::pond::Pond) -> Vec<(i32, i32)> {
        let mut out = Vec::new();
        let coords: Vec<(i32, i32)> = self.chunks.keys().copied().collect();
        for (cx, cz) in coords {
            if self.pond_applied.contains(&(cx, cz)) {
                continue;
            }
            if pond.chunk_touched(cx, cz) {
                if let Some(d) = self.chunks.get_mut(&(cx, cz)) {
                    pond.apply(d, cx, cz);
                }
                self.pond_applied.insert((cx, cz));
                out.push((cx, cz));
            }
        }
        out
    }

    /// Generate any missing chunks within `view_radius_chunks` of the
    /// player's chunk, and unload chunks beyond the unload radius. Returns
    /// the list of chunks that were newly generated (so the caller can
    /// mesh them).
    pub fn stream_around(&mut self, player_x: f32, player_z: f32) -> Vec<(i32, i32)> {
        let pcx = (player_x / CHUNK_SIZE as f32).floor() as i32;
        let pcz = (player_z / CHUNK_SIZE as f32).floor() as i32;
        let radius = self.view_radius_chunks;

        let mut generated = Vec::new();
        if self.vanilla_enabled {
            // Tell the background worldgen worker where the player is; it
            // streams needed chunks back nearest-first (never blocking here).
            // On wasm32 the worker runs synchronously instead.
            #[cfg(target_arch = "wasm32")]
            if let Some(worker) = &mut self.worker {
                // Generate a batch of nearest missing chunks inline, then
                // drain them through the same poll path.
                let center = (pcx, pcz);
                if let Some(gen) = &mut worker.sync_gen {
                    let keep = unload_radius(radius);
                    worker.sync_delivered.retain(|&(cx, cz)| {
                        (cx - center.0).abs() <= keep && (cz - center.1).abs() <= keep
                    });
                    let mut missing: Vec<(i32, i32, i32)> = Vec::new();
                    for cx in (center.0 - radius)..=(center.0 + radius) {
                        for cz in (center.1 - radius)..=(center.1 + radius) {
                            if !worker.sync_delivered.contains(&(cx, cz)) {
                                let d = (cx - center.0).pow(2) + (cz - center.1).pow(2);
                                missing.push((d, cx, cz));
                            }
                        }
                    }
                    if !missing.is_empty() {
                        missing.sort_unstable();
                        // Spatially contiguous batch (see the native worker):
                        // generate_chunks expands the batch bbox for biomes.
                        let (ax, az) = (missing[0].1, missing[0].2);
                        let batch: Vec<(i32, i32)> = missing
                            .iter()
                            .filter(|m| (m.1 - ax).abs() <= 3 && (m.2 - az).abs() <= 3)
                            .take(8)
                            .map(|m| (m.1, m.2))
                            .collect();
                        let gens = gen.generate_chunks(&batch, &worker.sync_delivered);
                        for (coord, data) in gens {
                            worker.sync_delivered.insert(coord);
                            let _ = worker.sync_tx.send(GenMsg { coord, data });
                        }
                    }
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(worker) = &self.worker {
                let _ = worker.tx.send(GenJob {
                    center: (pcx, pcz),
                    radius,
                });
            }
            generated.extend(self.poll_worker());
        } else {
            for cx in (pcx - radius)..=(pcx + radius) {
                for cz in (pcz - radius)..=(pcz + radius) {
                    if !self.chunks.contains_key(&(cx, cz)) {
                        self.generate_chunk(cx, cz);
                        generated.push((cx, cz));
                    }
                }
            }
        }

        // Unload far chunks to bound memory.
        let keep = unload_radius(radius);
        let unload: Vec<(i32, i32)> = self
            .chunks
            .keys()
            .copied()
            .filter(|&(cx, cz)| {
                (cx - pcx).abs() > keep || (cz - pcz).abs() > keep
            })
            .collect();
        for key in unload {
            self.chunks.remove(&key);
        }

        generated
    }

    /// Voxel raycast (Amanatides & Woo DDA). Returns the first solid block hit
    /// along the ray, its coordinates, and the face normal that was entered.
    pub fn raycast(
        &self,
        origin: [f32; 3],
        dir: [f32; 3],
        max_dist: f32,
    ) -> Option<([i32; 3], [i32; 3])> {
        let mut x = origin[0].floor() as i32;
        let mut y = origin[1].floor() as i32;
        let mut z = origin[2].floor() as i32;

        let step_x = if dir[0] > 0.0 { 1 } else { -1 };
        let step_y = if dir[1] > 0.0 { 1 } else { -1 };
        let step_z = if dir[2] > 0.0 { 1 } else { -1 };

        let inv = |d: f32| if d.abs() < 1e-8 { f32::INFINITY } else { 1.0 / d };
        let t_delta_x = (inv(dir[0])).abs();
        let t_delta_y = (inv(dir[1])).abs();
        let t_delta_z = (inv(dir[2])).abs();

        let frac = |v: f32| v - v.floor();
        let t_max_x = if dir[0] > 0.0 { (1.0 - frac(origin[0])) * t_delta_x } else { frac(origin[0]) * t_delta_x };
        let t_max_y = if dir[1] > 0.0 { (1.0 - frac(origin[1])) * t_delta_y } else { frac(origin[1]) * t_delta_y };
        let t_max_z = if dir[2] > 0.0 { (1.0 - frac(origin[2])) * t_delta_z } else { frac(origin[2]) * t_delta_z };

        let mut t = 0.0f32;
        let mut normal = [0i32; 3];

        // Step until we hit a solid block or exceed the range.
        while t <= max_dist {
            let b = Block::from_u8(self.get(x, y, z));
            if b.is_solid() {
                return Some(([x, y, z], normal));
            }
            if t_max_x < t_max_y && t_max_x < t_max_z {
                x += step_x;
                t = t_max_x;
                normal = [-step_x, 0, 0];
            } else if t_max_y < t_max_z {
                y += step_y;
                t = t_max_y;
                normal = [0, -step_y, 0];
            } else {
                z += step_z;
                t = t_max_z;
                normal = [0, 0, -step_z];
            }
        }
        None
    }

    /// Find a point above a water surface to spawn the camera at.
    /// Kept for a future "spawn over water" option; the default spawn is inland.
    #[allow(dead_code)]
    pub fn find_water_spawn(&self) -> ([f32; 3], f32) {
        let mut best: Option<([f32; 3], f32)> = None;
        let mut best_score = 0i32;
        let radius = self.view_radius_chunks * CHUNK_SIZE as i32;

        for x in -radius..radius {
            for z in -radius..radius {
                let mut water_y = None;
                for y in (1..WORLD_HEIGHT as i32).rev() {
                    if self.get(x, y, z) == Block::Water as u8 {
                        water_y = Some(y);
                        break;
                    }
                }
                let Some(wy) = water_y else { continue };
                if self.get(x, wy + 1, z) != Block::Air as u8 {
                    continue;
                }
                let mut score = 0i32;
                for ox in -6..6 {
                    for oz in -6..6 {
                        let wx = x + ox;
                        let wz = z + oz;
                        for y in (wy - 2)..(wy + 3) {
                            if self.get(wx, y, wz) == Block::Water as u8 {
                                score += 1;
                            }
                        }
                    }
                }
                if score > best_score {
                    best_score = score;
                    best = Some(([x as f32 + 0.5, wy as f32 + 8.0, z as f32 + 0.5], -0.55));
                }
            }
        }
        best.unwrap_or(([8.0, SEA_LEVEL as f32 + 10.0, 8.0], -0.35))
    }
}

/// Coarse far-distance terrain heightmap used for the horizon LOD and the
/// minimap. Built from the loaded detailed chunks (where present) and the
/// generator's height field beyond them (+ the hand-made valley scene), so it
/// covers a much larger area than the loaded chunk window.
pub struct FarLod {
    /// World block coordinate of cell (0, 0) (top-left corner of the grid).
    pub origin: [i32; 2],
    /// Grid width/height in cells.
    pub size: usize,
    /// Width of one cell in blocks.
    pub cell: i32,
    /// Terrain surface height (block y) per cell; `i16::MIN` = unknown/unloaded.
    pub heights: Vec<i16>,
    /// Water surface flag per cell (top block is water).
    pub water: Vec<bool>,
    /// Block id of the top non-air block per cell (0 = unknown/air) for colors.
    pub top: Vec<u8>,
}

impl FarLod {
    #[inline]
    pub fn cell_at(&self, x: i32, z: i32) -> Option<(usize, usize)> {
        let cx = (x - self.origin[0]).div_euclid(self.cell);
        let cz = (z - self.origin[1]).div_euclid(self.cell);
        if cx < 0 || cz < 0 || cx as usize >= self.size || cz as usize >= self.size {
            return None;
        }
        Some((cx as usize, cz as usize))
    }
    #[inline]
    pub fn idx(&self, cx: usize, cz: usize) -> usize {
        cx + cz * self.size
    }
    /// Surface height at a world column (bilinear from the nearest cells' max
    /// height is overkill; take the cell containing the column).
    pub fn height_at(&self, x: i32, z: i32) -> Option<f32> {
        let (cx, cz) = self.cell_at(x, z)?;
        let i = self.idx(cx, cz);
        let h = self.heights[i];
        if h == i16::MIN {
            None
        } else {
            Some(h as f32)
        }
    }
    pub fn is_water_at(&self, x: i32, z: i32) -> bool {
        self.cell_at(x, z).map_or(false, |(cx, cz)| self.water[self.idx(cx, cz)])
    }
}

impl World {
    /// Generate the coarse height field for the far LOD covering the area
    /// around `center` (world block coords). Runs on a helper thread: the
    /// result arrives via `poll_far_lod`. Uses the loaded chunks where they
    /// exist and the terrain generator (or procedural heightmap) elsewhere.
    pub fn request_far_lod(&mut self, center: [i32; 2]) {
        if env_var("VOXEL_NO_FAR").is_some() {
            return;
        }
        const R: i32 = FAR_LOD_RADIUS_SAMPLES;
        let want_origin = [
            (center[0] - R * FAR_LOD_CELL).div_euclid(FAR_LOD_CELL) * FAR_LOD_CELL,
            (center[1] - R * FAR_LOD_CELL).div_euclid(FAR_LOD_CELL) * FAR_LOD_CELL,
        ];
        if let Some(l) = &self.far_lod {
            let dx = (want_origin[0] - l.origin[0]).abs();
            let dz = (want_origin[1] - l.origin[1]).abs();
            // Rebuild only once the player has moved a meaningful distance.
            if dx < R * FAR_LOD_CELL && dz < R * FAR_LOD_CELL {
                return;
            }
        }
        if self.far_lod_pending.is_some() {
            return;
        }
        // Snapshot the loaded chunk heights for the area.
        let loaded: Vec<((i32, i32), Vec<u8>)> = self
            .chunks
            .iter()
            .map(|(k, v)| (*k, v.clone()))
            .collect();
        let pond = self.pond.clone();
        let zermatt = self.zermatt.clone();
        let paris = self.paris.clone();
        let medieval = self.medieval.clone();
        let seed = self.seed;
        let vanilla = self.vanilla_handle();
        let t0 = crate::time::Instant::now();
        let origin = want_origin;
        let build = move || -> FarLod {
                let size = (R * 2) as usize;
                let mut heights = vec![i16::MIN; size * size];
                let mut water = vec![false; size * size];
                let mut top = vec![0u8; size * size];
                // Detailed chunks first.
                let mut chunk_top: std::collections::HashMap<(i32, i32), Vec<i16>> =
                    std::collections::HashMap::new();
                let mut chunk_water: std::collections::HashMap<(i32, i32), Vec<bool>> =
                    std::collections::HashMap::new();
                let mut chunk_topb: std::collections::HashMap<(i32, i32), Vec<u8>> =
                    std::collections::HashMap::new();
                for ((cx, cz), data) in loaded {
                    let mut h = vec![i16::MIN; 256];
                    let mut w = vec![false; 256];
                    let mut tb = vec![0u8; 256];
                    for lx in 0..16usize {
                        for lz in 0..16usize {
                            let i = lx + lz * 16;
                            for y in (1..WORLD_HEIGHT).rev() {
                                let b = data[i + y * 256];
                                if b == 0 {
                                    continue;
                                }
                                let bb = Block::from_u8(b);
                                if bb.is_plant() || bb.is_leaves() || bb == Block::Water {
                                    if bb == Block::Water && w[i] == false && h[i] == i16::MIN {
                                        w[i] = true;
                                        tb[i] = b;
                                        h[i] = y as i16;
                                    }
                                    continue;
                                }
                                if !bb.is_solid() {
                                    continue;
                                }
                                h[i] = y as i16;
                                tb[i] = b;
                                break;
                            }
                        }
                    }
                    chunk_top.insert((cx, cz), h);
                    chunk_water.insert((cx, cz), w);
                    chunk_topb.insert((cx, cz), tb);
                }
                // Parallelise the height sampling across cores: sampling the
                // generator's density column is expensive (~0.2 ms each).
                let nthreads = if cfg!(target_arch = "wasm32") {
                    1
                } else {
                    std::thread::available_parallelism()
                        .map(|n| n.get())
                        .unwrap_or(4)
                        .clamp(1, 16)
                };
                let rows_per = (size + nthreads - 1) / nthreads;
                let pond_ref = pond.as_ref();
                let zermatt_ref = zermatt.as_ref();
                let paris_ref = paris.as_ref();
                let medieval_ref = medieval.as_ref();
                let van_ref = vanilla.as_ref();
                {
                    let chunk_top = &chunk_top;
                    let chunk_water = &chunk_water;
                    let chunk_topb = &chunk_topb;
                    let detailed = |wx: i32, wz: i32| -> Option<(i16, bool, u8)> {
                        let ccx = wx >> 4;
                        let ccz = wz >> 4;
                        let h = chunk_top.get(&(ccx, ccz))?;
                        let lx = (wx & 15) as usize;
                        let lz = (wz & 15) as usize;
                        let hv = h[lx + lz * 16];
                        if hv == i16::MIN {
                            return None;
                        }
                        Some((
                            hv,
                            chunk_water[&(ccx, ccz)][lx + lz * 16],
                            chunk_topb[&(ccx, ccz)][lx + lz * 16],
                        ))
                    };
                    let mut h_rows: Vec<&mut [i16]> = Vec::with_capacity(size);
                    let mut w_rows: Vec<&mut [bool]> = Vec::with_capacity(size);
                    let mut t_rows: Vec<&mut [u8]> = Vec::with_capacity(size);
                    let mut h_rest: &mut [i16] = &mut heights;
                    let mut w_rest: &mut [bool] = &mut water;
                    let mut t_rest: &mut [u8] = &mut top;
                    for _ in 0..size {
                        let (a, r) = h_rest.split_at_mut(size);
                        h_rest = r;
                        h_rows.push(a);
                        let (a, r) = w_rest.split_at_mut(size);
                        w_rest = r;
                        w_rows.push(a);
                        let (a, r) = t_rest.split_at_mut(size);
                        t_rest = r;
                        t_rows.push(a);
                    }
                    let mut batches: Vec<(usize, Vec<&mut [i16]>, Vec<&mut [bool]>, Vec<&mut [u8]>)> =
                        Vec::new();
                    let mut hr = h_rows.into_iter();
                    let mut wr = w_rows.into_iter();
                    let mut tr = t_rows.into_iter();
                    let mut r0 = 0usize;
                    while r0 < size {
                        let r1 = (r0 + rows_per).min(size);
                        batches.push((
                            r0,
                            hr.by_ref().take(r1 - r0).collect(),
                            wr.by_ref().take(r1 - r0).collect(),
                            tr.by_ref().take(r1 - r0).collect(),
                        ));
                        r0 = r1;
                    }
                    // Process one batch inline. Native spawns one scoped thread
                    // per batch; wasm has no threads and runs them sequentially.
                    let run_batch = |r0: usize, hb: &mut [&mut [i16]], wb: &mut [&mut [bool]], tb: &mut [&mut [u8]]| {
                                for (ri, ((hr, wr), tr)) in hb
                                    .iter_mut()
                                    .zip(wb.iter_mut())
                                    .zip(tb.iter_mut())
                                    .enumerate()
                                {
                                    let cz = (r0 + ri) as i32;
                                    for cx in 0..size {
                                        let wx = origin[0] + cx as i32 * FAR_LOD_CELL;
                                        let wz = origin[1] + cz * FAR_LOD_CELL;
                                        if let Some((h, w, t)) = detailed(wx, wz) {
                                            hr[cx] = h;
                                            wr[cx] = w;
                                            tr[cx] = t;
                                            continue;
                                        }
                                        if let Some(p) = pond_ref {
                                            if let Some(h) = p.far_info(wx as f32 + 2.0, wz as f32 + 2.0) {
                                                let wy = p.wy;
                                                if h <= wy as f32 + 0.01 {
                                                    hr[cx] = wy as i16;
                                                    wr[cx] = true;
                                                    tr[cx] = Block::Water as u8;
                                                } else {
                                                    hr[cx] = h.round() as i16;
                                                    wr[cx] = false;
                                                    tr[cx] = if h > wy as f32 + 42.0 {
                                                        Block::Snow as u8
                                                    } else {
                                                        Block::Grass as u8
                                                    };
                                                }
                                                continue;
                                            }
                                        }
                                        if let Some(p) = zermatt_ref {
                                            if let Some(h) = p.far_info(wx as f32 + 2.0, wz as f32 + 2.0) {
                                                let wy = p.wy();
                                                if h <= wy as f32 - 1.0 {
                                                    hr[cx] = wy as i16;
                                                    wr[cx] = true;
                                                    tr[cx] = Block::Water as u8;
                                                } else {
                                                    hr[cx] = h.round() as i16;
                                                    wr[cx] = false;
                                                    tr[cx] = if h > wy as f32 + 36.0 {
                                                        Block::Snow as u8
                                                    } else if h > wy as f32 + 22.0 {
                                                        Block::Stone as u8
                                                    } else {
                                                        Block::Grass as u8
                                                    };
                                                }
                                                continue;
                                            }
                                        }
                                        if let Some(p) = paris_ref {
                                            if let Some(h) = p.far_info(wx as f32 + 2.0, wz as f32 + 2.0) {
                                                let wy = p.wy();
                                                if h <= wy as f32 - 1.0 {
                                                    hr[cx] = (wy as i16).saturating_sub(1);
                                                    wr[cx] = true;
                                                    tr[cx] = Block::Water as u8;
                                                } else {
                                                    hr[cx] = h.round() as i16;
                                                    wr[cx] = false;
                                                    tr[cx] = Block::Grass as u8;
                                                }
                                                continue;
                                            }
                                        }
                                        if let Some(m) = medieval_ref {
                                            if m.chunk_touched(wx >> 4, wz >> 4) {
                                                if let Some(h) = m.far_info(wx as f32 + 2.0, wz as f32 + 2.0) {
                                                    if m.far_is_water(wx as f32 + 2.0, wz as f32 + 2.0) {
                                                        hr[cx] = (h.round() as i16).min(SEA_LEVEL as i16 - 2);
                                                        wr[cx] = true;
                                                        tr[cx] = Block::Water as u8;
                                                    } else {
                                                        hr[cx] = h.round() as i16;
                                                        wr[cx] = false;
                                                        tr[cx] = Block::Grass as u8;
                                                    }
                                                    continue;
                                                }
                                            }
                                        }
                                        let _ = (seed, van_ref);
                                        let (hh, ww, tt) = crate::europe::sample(wx, wz);
                                        hr[cx] = hh;
                                        wr[cx] = ww;
                                        tr[cx] = tt;
                                    }
                                }
                    };
                    #[cfg(not(target_arch = "wasm32"))]
                    std::thread::scope(|scope| {
                        for (r0, mut hb, mut wb, mut tb) in batches {
                            let run_batch = &run_batch;
                            scope.spawn(move || run_batch(r0, &mut hb, &mut wb, &mut tb));
                        }
                    });
                    #[cfg(target_arch = "wasm32")]
                    for (r0, mut hb, mut wb, mut tb) in batches {
                        run_batch(r0, &mut hb, &mut wb, &mut tb);
                    }
                }
                eprintln!(
                    "[farlod] built {}x{} cells in {:.0} ms",
                    size,
                    size,
                    t0.elapsed().as_secs_f32() * 1000.0
                );
                FarLod {
                    origin,
                    size,
                    cell: FAR_LOD_CELL,
                    heights,
                    water,
                    top,
                }
            };
        #[cfg(target_arch = "wasm32")]
        {
            // No threads on wasm: build synchronously and deliver directly.
            self.far_lod = Some(build());
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (tx, rx) = std::sync::mpsc::channel();
            let _ = std::thread::Builder::new()
                .name("farlod".into())
                .spawn(move || {
                    let _ = tx.send(build());
                });
            self.far_lod_pending = Some(rx);
        }
    }

    /// Collect a finished far-LOD build. Returns true when a new far LOD became
    /// available (so the caller can re-upload the far terrain mesh).
    pub fn poll_far_lod(&mut self) -> bool {
        let Some(rx) = &self.far_lod_pending else { return false };
        match rx.try_recv() {
            Ok(lod) => {
                self.far_lod = Some(lod);
                self.far_lod_pending = None;
                true
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => false,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.far_lod_pending = None;
                false
            }
        }
    }

    pub fn far_lod(&self) -> Option<&FarLod> {
        self.far_lod.as_ref()
    }

    /// Drop a pending far-LOD build and force a fresh request at the next
    /// `request_far_lod` (used after teleports, including long world-map jumps).
    pub fn cancel_far_lod(&mut self) {
        // Drop any in-flight build; keep the existing LOD visible until the
        // replacement arrives so long teleports don't flash an empty horizon.
        self.far_lod_pending = None;
    }

    /// Fresh far-LOD heights around a point shortly after a teleport, so the
    /// minimap and far terrain don't show stale terrain while the new area
    /// loads. Samples only the hand-made scene or the procedural heightmap
    /// (cheap, no generator column sampling), so it completes in a few ms.
    /// Returns true on success.
    pub fn patch_far_lod_fast(&mut self, center: [i32; 2]) -> bool {
        let Some(lod) = self.far_lod.as_mut() else { return false };
        let n = lod.size;
        let cell = lod.cell;
        let pond = self.pond.clone();
        let zermatt = self.zermatt.clone();
        let paris = self.paris.clone();
        let medieval = self.medieval.clone();
        let seed = self.seed;
        // Fill only cells beyond the detailed chunk window around the player;
        // loaded detailed columns are picked up on the next full rebuild.
        let r_loaded = (self.view_radius_chunks + 1) * 16;
        for cz in 0..n {
            let wz = lod.origin[1] + cz as i32 * cell;
            if (wz - center[1]).abs() <= r_loaded {
                // still check x for the margin? skip the whole row only if all
                // cells are inside the loaded square
            }
            for cx in 0..n {
                let wx = lod.origin[0] + cx as i32 * cell;
                if (wx - center[0]).abs() <= r_loaded && (wz - center[1]).abs() <= r_loaded {
                    continue;
                }
                let i = cx + cz * n;
                let med_here = medieval
                    .as_ref()
                    .map(|m| m.chunk_touched(wx >> 4, wz >> 4))
                    .unwrap_or(false);
                let (h, w, t) = if med_here {
                    let m = medieval.as_ref().unwrap();
                    match m.far_info(wx as f32 + 2.0, wz as f32 + 2.0) {
                        Some(h) => {
                            let water = m.far_is_water(wx as f32 + 2.0, wz as f32 + 2.0);
                            if water {
                                ((h.round() as i16).min(SEA_LEVEL as i16 - 2), true, Block::Water as u8)
                            } else {
                                (h.round() as i16, false, Block::Grass as u8)
                            }
                        }
                        None => crate::europe::sample(wx, wz),
                    }
                } else if let Some(p) = &pond {
                    match p.far_info(wx as f32 + 2.0, wz as f32 + 2.0) {
                        Some(h) => {
                            let wy = p.wy;
                            if h <= wy as f32 + 0.01 {
                                (wy as i16, true, Block::Water as u8)
                            } else {
                                let hh = h.round() as i16;
                                (
                                    hh,
                                    false,
                                    if h > wy as f32 + 42.0 {
                                        Block::Snow as u8
                                    } else {
                                        Block::Grass as u8
                                    },
                                )
                            }
                        }
                        None => crate::europe::sample(wx, wz),
                    }
                } else if let Some(z) = &zermatt {
                    match z.far_info(wx as f32 + 2.0, wz as f32 + 2.0) {
                        Some(h) => {
                            let wy = z.wy();
                            if h <= wy as f32 - 1.0 {
                                (wy as i16, true, Block::Water as u8)
                            } else {
                                let hh = h.round() as i16;
                                (
                                    hh,
                                    false,
                                    if h > wy as f32 + 36.0 {
                                        Block::Snow as u8
                                    } else if h > wy as f32 + 22.0 {
                                        Block::Stone as u8
                                    } else {
                                        Block::Grass as u8
                                    },
                                )
                            }
                        }
                        None => crate::europe::sample(wx, wz),
                    }
                } else if let Some(p) = &paris {
                    match p.far_info(wx as f32 + 2.0, wz as f32 + 2.0) {
                        Some(h) => {
                            let wy = p.wy();
                            if h <= wy as f32 - 1.0 {
                                ((wy as i16).saturating_sub(1), true, Block::Water as u8)
                            } else {
                                (h.round() as i16, false, Block::Grass as u8)
                            }
                        }
                        None => crate::europe::sample(wx, wz),
                    }
                } else {
                    crate::europe::sample(wx, wz)
                };
                lod.heights[i] = h;
                lod.water[i] = w;
                lod.top[i] = t;
            }
        }
        true
    }
    fn vanilla_handle(&self) -> Option<std::sync::Arc<crate::vanilla::VanillaWorld>> {
        self.vanilla_gen.clone()
    }
}

/// Procedural terrain height (mirror of `World::height_at` for the far LOD
/// helper thread when the Vanilla generator isn't available).
fn procedural_height(seed: u64, x: i32, z: i32) -> i32 {
    let fx = x as f64;
    let fz = z as f64;
    let continent = value_noise(fx * 0.007, fz * 0.007, seed) * 14.0
        + value_noise(fx * 0.018, fz * 0.018, seed ^ 0x9E37) * 5.0;
    let base = SEA_LEVEL as f64 + 6.0 + continent;
    let landness = ((base - SEA_LEVEL as f64 - 1.0) / 5.0).clamp(0.0, 1.0);
    let detail = value_noise(fx * 0.06, fz * 0.06, seed ^ 0xCDAB) * 2.5 * landness;
    (base + detail) as i32
}

/// Integer-lattice hash -> float in [-1, 1]. Deterministic, no float precision
/// issues (unlike feeding a huge seed into sin()).
fn hash2(x: i64, z: i64, seed: u64) -> f64 {
    let mut h = (x as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (z as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB2F)
        ^ seed.wrapping_mul(0xD1B5_4A32_D192_ED83);
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^= h >> 33;
    (h as f64) / (u64::MAX as f64) * 2.0 - 1.0
}

/// Smooth 2D value noise with bilinear + smoothstep interpolation.
fn value_noise(x: f64, z: f64, seed: u64) -> f64 {
    let xi = x.floor() as i64;
    let zi = z.floor() as i64;
    let xf = x - xi as f64;
    let zf = z - zi as f64;
    let u = xf * xf * (3.0 - 2.0 * xf);
    let v = zf * zf * (3.0 - 2.0 * zf);
    let n00 = hash2(xi, zi, seed);
    let n10 = hash2(xi + 1, zi, seed);
    let n01 = hash2(xi, zi + 1, seed);
    let n11 = hash2(xi + 1, zi + 1, seed);
    let nx0 = n00 * (1.0 - u) + n10 * u;
    let nx1 = n01 * (1.0 - u) + n11 * u;
    nx0 * (1.0 - v) + nx1 * v
}