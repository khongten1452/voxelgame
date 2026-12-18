//! Voxel world: terrain generation, chunk streaming, block editing and
//! raycasting.
//!
//! The world is *streamed*: chunks are generated on demand around the player and
//! unloaded once they fall far behind, so walking in any direction keeps
//! producing new terrain (the old fixed-radius world stopped at the edge).

pub const CHUNK_SIZE: usize = 16;
pub const WORLD_HEIGHT: usize = 128;
pub const SEA_LEVEL: i32 = 22;

/// Vanilla (Soulshale-generated) terrain is translated down by this many blocks
/// so Vanilla sea level (63, top water block at 62) lines up with the game's
/// `SEA_LEVEL` (22). Game y=0 is Vanilla y=40; Vanilla y=167 is game y=127.
pub const VANILLA_Y_OFFSET: i32 = 40;

/// How many chunks around the player are kept loaded.
pub const VIEW_RADIUS_CHUNKS: i32 = 8;
/// Chunks beyond this radius are unloaded (a little larger than the view radius
/// so chunks don't thrash at the boundary).
pub const UNLOAD_RADIUS_CHUNKS: i32 = VIEW_RADIUS_CHUNKS + 3;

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
            Block::Leaves | Block::BirchLeaves | Block::SpruceLeaves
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
        }
    }
}

pub struct World {
    pub chunks: std::collections::HashMap<(i32, i32), Vec<u8>>,
    pub seed: u64,
    /// Real Vanilla world generation via the vendored Soulshale crates.
    /// `None` falls back to the built-in procedural heightmap.
    vanilla: Option<crate::vanilla::VanillaWorld>,
}

impl World {
    pub fn new() -> Self {
        // Fixed seed for reproducible terrain (change for variety).
        let seed = 0x5EED_1234_ABCD_0001u64;
        // Seed for the Vanilla generator.
        let vanilla_seed = 12345i64;
        let vanilla = crate::vanilla::VanillaWorld::new(vanilla_seed);
        Self {
            chunks: std::collections::HashMap::new(),
            seed,
            vanilla,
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
                // Carve water beds deeper so oceans have real depth, but keep
                // the shoreline shallow: only dig out water that is already a
                // few blocks below sea level, and scale the extra depth with how
                // far below it is. This gives a clear shallow beach that drops
                // off into a deep ocean, instead of a wall of water at the shore.
                let h = if h < SEA_LEVEL {
                    let below = SEA_LEVEL - h;
                    if below <= 2 {
                        // Shoreline: keep it shallow (1-2 blocks of water).
                        h
                    } else {
                        // Deeper water: carve a basin that grows with depth.
                        (h - (below - 2) / 2 - 2).max(2)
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
        self.chunks.insert((cx, cz), data);
        // Trees are placed after the base terrain so they can span chunks.
        self.place_trees(cx, cz);
        // Scatter tall grass and flowers on grass surfaces.
        self.place_plants(cx, cz);
    }

    /// Scatter tall grass and occasional flowers on exposed grass columns. This
    /// gives the lush, overgrown look of the reference SEUS scene.
    fn place_plants(&mut self, cx: i32, cz: i32) {
        for lx in 0..CHUNK_SIZE as i32 {
            for lz in 0..CHUNK_SIZE as i32 {
                let wx = cx * CHUNK_SIZE as i32 + lx;
                let wz = cz * CHUNK_SIZE as i32 + lz;
                let h = self.height_at(wx, wz);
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
                let h = self.height_at(wx, wz);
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
        let cx = (x as f64 / CHUNK_SIZE as f64).floor() as i32;
        let cz = (z as f64 / CHUNK_SIZE as f64).floor() as i32;
        let lx = x - cx * CHUNK_SIZE as i32;
        let lz = z - cz * CHUNK_SIZE as i32;
        if let Some(chunk) = self.chunks.get_mut(&(cx, cz)) {
            let idx = (lx as usize) + (lz as usize) * CHUNK_SIZE + (y as usize) * CHUNK_SIZE * CHUNK_SIZE;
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

    pub fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < 0 || y >= WORLD_HEIGHT as i32 {
            return 0;
        }
        let cx = (x as f64 / CHUNK_SIZE as f64).floor() as i32;
        let cz = (z as f64 / CHUNK_SIZE as f64).floor() as i32;
        let lx = x - cx * CHUNK_SIZE as i32;
        let lz = z - cz * CHUNK_SIZE as i32;
        let idx = (lx as usize) + (lz as usize) * CHUNK_SIZE + (y as usize) * CHUNK_SIZE * CHUNK_SIZE;
        self.chunks
            .get(&(cx, cz))
            .and_then(|c| c.get(idx).copied())
            .unwrap_or(0)
    }

    /// Generate any missing chunks within `radius` of the player's chunk, and
    /// unload chunks beyond `UNLOAD_RADIUS_CHUNKS`. Returns the list of chunks
    /// that were newly generated (so the caller can mesh them).
    pub fn stream_around(&mut self, player_x: f32, player_z: f32) -> Vec<(i32, i32)> {
        let pcx = (player_x / CHUNK_SIZE as f32).floor() as i32;
        let pcz = (player_z / CHUNK_SIZE as f32).floor() as i32;

        let mut generated = Vec::new();
        if self.vanilla.is_some() {
            // Collect every missing chunk in the view radius and generate them
            // together with Vanilla terrain + features.
            let existing: std::collections::HashSet<(i32, i32)> =
                self.chunks.keys().copied().collect();
            let mut missing = Vec::new();
            for cx in (pcx - VIEW_RADIUS_CHUNKS)..=(pcx + VIEW_RADIUS_CHUNKS) {
                for cz in (pcz - VIEW_RADIUS_CHUNKS)..=(pcz + VIEW_RADIUS_CHUNKS) {
                    if !self.chunks.contains_key(&(cx, cz)) {
                        missing.push((cx, cz));
                    }
                }
            }
            if !missing.is_empty() {
                let gens = self
                    .vanilla
                    .as_mut()
                    .unwrap()
                    .generate_chunks(&missing, &existing);
                for (coord, data) in gens {
                    let is_new = !self.chunks.contains_key(&coord);
                    self.chunks.insert(coord, data);
                    if is_new {
                        generated.push(coord);
                    } else {
                        // An existing chunk was modified by a neighbour's
                        // features (tree/grass spilling over a border); it needs
                        // a remesh too.
                        generated.push(coord);
                    }
                }
            }
        } else {
            for cx in (pcx - VIEW_RADIUS_CHUNKS)..=(pcx + VIEW_RADIUS_CHUNKS) {
                for cz in (pcz - VIEW_RADIUS_CHUNKS)..=(pcz + VIEW_RADIUS_CHUNKS) {
                    if !self.chunks.contains_key(&(cx, cz)) {
                        self.generate_chunk(cx, cz);
                        generated.push((cx, cz));
                    }
                }
            }
        }

        // Unload far chunks to bound memory.
        let unload: Vec<(i32, i32)> = self
            .chunks
            .keys()
            .copied()
            .filter(|&(cx, cz)| {
                (cx - pcx).abs() > UNLOAD_RADIUS_CHUNKS
                    || (cz - pcz).abs() > UNLOAD_RADIUS_CHUNKS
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
        let radius = VIEW_RADIUS_CHUNKS * CHUNK_SIZE as i32;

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
        best.unwrap_or(([8.0, 40.0, 8.0], -0.35))
    }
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