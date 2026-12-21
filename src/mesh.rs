use crate::textures;
use crate::world::{World, Block, CHUNK_SIZE, WORLD_HEIGHT};

#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub block_type: f32,
    /// Per-vertex ambient occlusion (0 = fully occluded corner, 1 = open).
    /// Computed from neighbouring solid blocks so block edges/corners darken
    /// realistically instead of reading as a flat, evenly-lit surface.
    pub ao: f32,
}

/// A chunk is split into three meshes so each can be drawn in the correct pass:
/// opaque geometry, the water surface, and alpha-blended cutouts (leaves/glass).
pub struct ChunkMesh {
    pub opaque: MeshBuffers,
    pub water: MeshBuffers,
    pub transparent: MeshBuffers,
}

#[derive(Default)]
pub struct MeshBuffers {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl MeshBuffers {
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
}

/// Pick the atlas tile for a block face. `up` is true for the +Y face.
fn tile_for(block: u8, up: bool, down: bool) -> u32 {
    match block {
        x if x == Block::Grass as u8 => {
            if up { textures::TILE_GRASS_TOP }
            else if down { textures::TILE_DIRT }
            else { textures::TILE_GRASS_SIDE }
        }
        x if x == Block::Dirt as u8 => textures::TILE_DIRT,
        x if x == Block::Stone as u8 => textures::TILE_STONE,
        x if x == Block::Sand as u8 => textures::TILE_SAND,
        x if x == Block::Bedrock as u8 => textures::TILE_BEDROCK,
        x if x == Block::Cobblestone as u8 => textures::TILE_COBBLESTONE,
        x if x == Block::Wood as u8 => {
            if up || down { textures::TILE_WOOD_TOP } else { textures::TILE_WOOD_SIDE }
        }
        x if x == Block::Leaves as u8 => textures::TILE_LEAVES,
        x if x == Block::Planks as u8 => textures::TILE_PLANKS,
        x if x == Block::Glass as u8 => textures::TILE_GLASS,
        x if x == Block::TallGrass as u8 => textures::TILE_TALL_GRASS,
        x if x == Block::Dandelion as u8 => textures::TILE_DANDELION,
        x if x == Block::Poppy as u8 => textures::TILE_POPPY,
        x if x == Block::Cornflower as u8 => textures::TILE_CORNFLOWER,
        x if x == Block::Water as u8 => textures::TILE_STONE,
        // Extended palette.
        x if x == Block::Snow as u8 => textures::TILE_SNOW,
        x if x == Block::Ice as u8 => textures::TILE_ICE,
        x if x == Block::Sandstone as u8 => {
            if up || down { textures::TILE_SANDSTONE_TOP } else { textures::TILE_SANDSTONE }
        }
        x if x == Block::Gravel as u8 => textures::TILE_GRAVEL,
        x if x == Block::Clay as u8 => textures::TILE_CLAY,
        x if x == Block::MossBlock as u8 => textures::TILE_MOSS_BLOCK,
        x if x == Block::MossyCobblestone as u8 => textures::TILE_MOSSY_COBBLESTONE,
        x if x == Block::StoneBricks as u8 => textures::TILE_STONE_BRICKS,
        x if x == Block::Obsidian as u8 => textures::TILE_OBSIDIAN,
        x if x == Block::Deepslate as u8 => textures::TILE_DEEPSLATE,
        x if x == Block::Bricks as u8 => textures::TILE_BRICKS,
        x if x == Block::BirchWood as u8 => {
            if up || down { textures::TILE_BIRCH_WOOD_TOP } else { textures::TILE_BIRCH_WOOD_SIDE }
        }
        x if x == Block::BirchLeaves as u8 => textures::TILE_BIRCH_LEAVES,
        x if x == Block::SpruceWood as u8 => {
            if up || down { textures::TILE_SPRUCE_WOOD_TOP } else { textures::TILE_SPRUCE_WOOD_SIDE }
        }
        x if x == Block::SpruceLeaves as u8 => textures::TILE_SPRUCE_LEAVES,
        x if x == Block::Pumpkin as u8 => {
            if up || down { textures::TILE_PUMPKIN_TOP } else { textures::TILE_PUMPKIN_SIDE }
        }
        x if x == Block::Hay as u8 => {
            if up || down { textures::TILE_HAY_TOP } else { textures::TILE_HAY_SIDE }
        }
        x if x == Block::Bookshelf as u8 => {
            if up || down { textures::TILE_PLANKS } else { textures::TILE_BOOKSHELF }
        }
        // Plants.
        x if x == Block::Seagrass as u8 => textures::TILE_SEAGRASS,
        x if x == Block::Kelp as u8 => textures::TILE_KELP,
        x if x == Block::LilyPad as u8 => textures::TILE_LILY_PAD,
        x if x == Block::Fern as u8 => textures::TILE_FERN,
        x if x == Block::DeadBush as u8 => textures::TILE_DEAD_BUSH,
        x if x == Block::OxeyeDaisy as u8 => textures::TILE_OXEYE_DAISY,
        x if x == Block::Allium as u8 => textures::TILE_ALLIUM,
        x if x == Block::AzureBluet as u8 => textures::TILE_AZURE_BLUET,
        x if x == Block::LilyOfTheValley as u8 => textures::TILE_LILY_OF_THE_VALLEY,
        x if x == Block::RedTulip as u8 => textures::TILE_RED_TULIP,
        x if x == Block::OrangeTulip as u8 => textures::TILE_ORANGE_TULIP,
        x if x == Block::WhiteTulip as u8 => textures::TILE_WHITE_TULIP,
        x if x == Block::PinkTulip as u8 => textures::TILE_PINK_TULIP,
        x if x == Block::BlueOrchid as u8 => textures::TILE_BLUE_ORCHID,
        x if x == Block::RedMushroom as u8 => textures::TILE_RED_MUSHROOM,
        x if x == Block::BrownMushroom as u8 => textures::TILE_BROWN_MUSHROOM,
        x if x == Block::SugarCane as u8 => textures::TILE_SUGAR_CANE,
        // Imported Medieval City palette.
        x if x == Block::DarkOak as u8 => textures::TILE_DARK_OAK_PLANKS,
        x if x == Block::DarkOakLeaves as u8 => textures::TILE_DARK_OAK_LEAVES,
        x if x == Block::DarkOakWood as u8 => {
            if up || down { textures::TILE_DARK_OAK_LOG_TOP } else { textures::TILE_DARK_OAK_LOG_SIDE }
        }
        x if x == Block::Slate as u8 => textures::TILE_SLATE,
        x if x == Block::WhiteWool as u8 => textures::TILE_WHITE_WOOL,
        x if x == Block::RedWool as u8 => textures::TILE_RED_WOOL,
        x if x == Block::BlueWool as u8 => textures::TILE_BLUE_WOOL,
        x if x == Block::YellowWool as u8 => textures::TILE_YELLOW_WOOL,
        x if x == Block::OrangeWool as u8 => textures::TILE_ORANGE_WOOL,
        x if x == Block::GreenWool as u8 => textures::TILE_GREEN_WOOL,
        x if x == Block::BlackWool as u8 => textures::TILE_BLACK_WOOL,
        x if x == Block::LightGrayWool as u8 => textures::TILE_LIGHT_GRAY_WOOL,
        _ => textures::TILE_STONE,
    }
}

/// Map a face corner to texture (u, v) in 0..1 so the texture's vertical axis
/// aligns with world-up on side faces. This keeps the grass-side top band at the
/// top of the block instead of rotated into a vertical stripe.
fn face_uv(offset: &[i32; 3], corner: &[f32; 3]) -> (f32, f32) {
    if offset[1] != 0 {
        // Top/bottom faces: map X->u, Z->v directly.
        (corner[0], corner[2])
    } else if offset[0] != 0 {
        // East/west faces: horizontal is Z, vertical is Y (world-up).
        (corner[2], 1.0 - corner[1])
    } else {
        // North/south faces: horizontal is X, vertical is Y (world-up).
        (corner[0], 1.0 - corner[1])
    }
}

/// Compute per-vertex ambient occlusion for a face corner. `side1`/`side2` are
/// the two edge-adjacent neighbours of the corner and `corner` is the diagonal
/// neighbour. Following Minecraft's smooth-lighting model, a corner is fully
/// dark if both sides are solid, and partially dark if one side or the diagonal
/// is solid.
fn vertex_ao(side1: bool, side2: bool, corner: bool) -> f32 {
    if side1 && side2 {
        0.0
    } else {
        let occluders = side1 as i32 + side2 as i32 + corner as i32;
        1.0 - occluders as f32 * 0.25
    }
}

/// Compute ambient occlusion for one corner of a block face. `offset` is the
/// face normal direction and `corner` is the corner position (0..1 per axis).
/// We look at the three blocks that touch this corner on the outward side of the
/// face (two edge neighbours and the diagonal) and darken the corner when they
/// are solid.
fn face_ao(
    world: &World,
    wx: i32,
    wy: i32,
    wz: i32,
    offset: &[i32; 3],
    corner: &[f32; 3],
) -> f32 {
    // The face lies on the block boundary in the `offset` direction. The two
    // in-plane axes are the ones where `offset` is zero.
    let solid = |x: i32, y: i32, z: i32| -> bool {
        Block::from_u8(world.get(x, y, z)).is_solid()
    };

    // Outward neighbour cell (just outside the face).
    let ox = wx + offset[0];
    let oy = wy + offset[1];
    let oz = wz + offset[2];

    // Determine the two in-plane axes and the corner's sign along each.
    let mut axes: [usize; 2] = [0, 0];
    let mut ai = 0;
    for a in 0..3 {
        if offset[a] == 0 {
            axes[ai] = a;
            ai += 1;
        }
    }
    // Sign of the corner along each in-plane axis (corner is 0 or 1).
    let s0 = if corner[axes[0]] > 0.5 { 1 } else { -1 };
    let s1 = if corner[axes[1]] > 0.5 { 1 } else { -1 };

    // Build the three neighbour positions: side1, side2, diagonal.
    let mut side1 = [ox, oy, oz];
    side1[axes[0]] += s0;
    let mut side2 = [ox, oy, oz];
    side2[axes[1]] += s1;
    let mut diag = [ox, oy, oz];
    diag[axes[0]] += s0;
    diag[axes[1]] += s1;

    vertex_ao(
        solid(side1[0], side1[1], side1[2]),
        solid(side2[0], side2[1], side2[2]),
        solid(diag[0], diag[1], diag[2]),
    )
}

pub fn build_chunk_mesh(world: &World, cx: i32, cz: i32) -> ChunkMesh {
    let mut opaque = MeshBuffers::default();
    let mut water = MeshBuffers::default();
    let mut transparent = MeshBuffers::default();

    let faces: [([i32; 3], [f32; 3]); 6] = [
        ([1, 0, 0], [1.0, 0.0, 0.0]),
        ([-1, 0, 0], [-1.0, 0.0, 0.0]),
        ([0, 1, 0], [0.0, 1.0, 0.0]),
        ([0, -1, 0], [0.0, -1.0, 0.0]),
        ([0, 0, 1], [0.0, 0.0, 1.0]),
        ([0, 0, -1], [0.0, 0.0, -1.0]),
    ];

    let base_x = cx * CHUNK_SIZE as i32;
    let base_z = cz * CHUNK_SIZE as i32;

    // Fast path for the chunk's own blocks: read the chunk slice directly
    // (values outside the chunk fall back to `world.get`). Also find the
    // highest non-air layer so the empty sky above the terrain is skipped.
    let own = world.chunk_data(cx, cz);
    let layer = CHUNK_SIZE * CHUNK_SIZE;
    let mut max_y = 0usize;
    if let Some(data) = own {
        'scan: for y in (0..WORLD_HEIGHT).rev() {
            let start = y * layer;
            for &b in &data[start..start + layer] {
                if b != Block::Air as u8 {
                    max_y = y;
                    break 'scan;
                }
            }
        }
    }
    let get_own = |lx: usize, y: usize, lz: usize| -> u8 {
        match own {
            Some(data) => data[lx + lz * CHUNK_SIZE + y * layer],
            None => world.get(base_x + lx as i32, y as i32, base_z + lz as i32),
        }
    };

    for y in 0..=max_y {
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let wx = base_x + lx as i32;
                let wz = base_z + lz as i32;
                let block = get_own(lx, y, lz);
                if block == Block::Air as u8 { continue; }

                let block_b = Block::from_u8(block);
                let is_water = block_b == Block::Water;
                let is_cutout = block_b.is_leaves() || block_b == Block::Glass;

                // Plants render as two crossed billboard quads (an X shape), not
                // as a cube. They go in the transparent/cutout pass so their
                // alpha-tested texture shows the grass/flower silhouette.
                if block_b.is_plant() {
                    emit_plant(&mut transparent, wx, y as i32, wz, block);
                    continue;
                }
                if block_b.is_water_plant() {
                    emit_lily_pad(&mut transparent, wx, y as i32, wz, block);
                    continue;
                }

                for (offset, normal) in faces.iter() {
                    let nx = wx + offset[0];
                    let ny = y as i32 + offset[1];
                    let nz = wz + offset[2];
                    let neighbor = world.get(nx, ny, nz);
                    let neighbor_block = Block::from_u8(neighbor);

                    // Water: only draw the top surface, and only when exposed to air
                    // (or to a floating plant like a lily pad sitting on it).
                    if is_water {
                        if offset[1] != 1 { continue; }
                        if neighbor == Block::Air as u8 {
                            emit_water_grid(&mut water, wx, y as i32, wz);
                        } else if neighbor_block.is_water_plant() {
                            // The plant occupies the water block above this
                            // one, so draw the surface at that block's level
                            // to keep it flush with the neighbouring water.
                            emit_water_grid(&mut water, wx, y as i32 + 1, wz);
                        }
                        continue;
                    }

                    // Face culling: skip a face when the neighbour is an opaque
                    // solid, or when two adjacent same-type transparent blocks
                    // (glass-glass) would hide the shared face anyway.
                    let cull = if neighbor_block.is_solid() {
                        true
                    } else if neighbor == block && block_b.is_transparent() {
                        true
                    } else {
                        false
                    };
                    if cull {
                        continue;
                    }

                    let target = if is_cutout { &mut transparent } else { &mut opaque };
                    let up = offset[1] == 1;
                    let down = offset[1] == -1;
                    let tile = tile_for(block, up, down);
                    let [u0, v0, u1, v1] = textures::tile_uv(tile);
                    let corners = quad_corners(offset);

                    // Per-vertex ambient occlusion from the neighbouring solid
                    // blocks around each face corner (Minecraft smooth lighting).
                    let mut aos = [1.0f32; 4];
                    if !is_cutout {
                        for (idx, corner) in corners.iter().enumerate() {
                            aos[idx] = face_ao(world, wx, y as i32, wz, offset, corner);
                        }
                    }

                    let vi = target.vertices.len() as u32;
                    for (idx, corner) in corners.iter().enumerate() {
                        // Geometry-aware UVs: the texture's vertical axis must
                        // align with world-up on side faces (otherwise the
                        // grass-side top band renders as a vertical stripe).
                        let (fu, fv) = face_uv(offset, corner);
                        let u = u0 + fu * (u1 - u0);
                        let v = v0 + fv * (v1 - v0);
                        target.vertices.push(Vertex {
                            pos: [wx as f32 + corner[0], y as f32 + corner[1], wz as f32 + corner[2]],
                            normal: *normal,
                            uv: [u, v],
                            block_type: block as f32,
                            ao: aos[idx],
                        });
                    }
                    target.indices.extend_from_slice(&[vi, vi + 1, vi + 2, vi, vi + 2, vi + 3]);
                }
            }
        }
    }

    ChunkMesh { opaque, water, transparent }
}

/// Deterministic per-position hash used to vary plant placement/rotation.
fn plant_hash(x: i32, y: i32, z: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B9)
        ^ (z as u32).wrapping_mul(0x85EB_CA6B)
        ^ (y as u32).wrapping_mul(0xC2B2_AE35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h
}

/// Emit a plant as two crossed billboard quads (an X shape). The texture is
/// alpha-tested in the shader so only the grass/flower silhouette shows.
/// Plants are lit as if facing up (they're foliage), so they get the bright
/// ambient/sun of a top surface. Each plant gets a slight random rotation and
/// inset (like Minecraft's `LilyPad`-style plant models) so a field of grass
/// doesn't read as a repeating lattice of identical X planes.
fn emit_plant(mesh: &mut MeshBuffers, wx: i32, y: i32, wz: i32, block: u8) {
    let tile = tile_for(block, true, false);
    let [u0, v0, u1, v1] = textures::tile_uv(tile);
    let block_b = Block::from_u8(block);
    let h = plant_hash(wx, y, wz);
    // Slight random inset and yaw so the field looks organic.
    let inset = 0.06 + ((h & 7) as f32) * 0.012;
    let angle = ((h >> 8) & 255) as f32 / 255.0 * std::f32::consts::PI;
    let cx = wx as f32 + 0.5;
    let cz = wz as f32 + 0.5;
    let half = 0.5 - inset;
    // A tall plant's texture needs to reach near the top of the block; a
    // short flower/mushroom sits lower so it reads as delicate ground cover.
    let height = match block_b {
        Block::SugarCane | Block::Kelp => 1.0,
        Block::TallGrass | Block::Fern | Block::Seagrass => 0.95,
        Block::DeadBush => 0.8,
        Block::RedMushroom | Block::BrownMushroom => 0.55,
        _ => 0.85,
    };
    let y0 = y as f32;
    // Two planes rotated around the vertical axis through the block centre.
    for k in 0..2 {
        let a = angle + if k == 0 { 0.0 } else { std::f32::consts::FRAC_PI_2 };
        let (sa, ca) = a.sin_cos();
        // Direction along the plane, and its half width.
        let dx = ca * half;
        let dz = sa * half;
        let p0 = [cx - dx, y0, cz - dz];
        let p1 = [cx + dx, y0, cz + dz];
        let vi = mesh.vertices.len() as u32;
        let corners = [
            (p0, [u0, v1]),
            (p1, [u1, v1]),
            ([p1[0], y0 + height, p1[2]], [u1, v0]),
            ([p0[0], y0 + height, p0[2]], [u0, v0]),
        ];
        for (pos, uv) in corners.iter() {
            mesh.vertices.push(Vertex {
                pos: *pos,
                // Foliage is lit as an up-facing surface so it catches the sun
                // and sky ambient like the reference's bright grass.
                normal: [0.0, 1.0, 0.0],
                uv: *uv,
                block_type: block as f32,
                ao: 1.0,
            });
        }
        mesh.indices.extend_from_slice(&[vi, vi + 1, vi + 2, vi, vi + 2, vi + 3]);
    }
}

/// Lily pads float flat on the water surface: a single horizontal quad just
/// above the water plane, alpha-tested in the shader.
fn emit_lily_pad(mesh: &mut MeshBuffers, wx: i32, y: i32, wz: i32, block: u8) {
    let tile = tile_for(block, true, false);
    let [u0, v0, u1, v1] = textures::tile_uv(tile);
    let x = wx as f32;
    let z = wz as f32;
    // Water surface sits a little below the block top (see emit_water_grid).
    let yy = y as f32 + 0.92;
    let vi = mesh.vertices.len() as u32;
    let corners = [
        ([x, yy, z], [u0, v1]),
        ([x + 1.0, yy, z], [u1, v1]),
        ([x + 1.0, yy, z + 1.0], [u1, v0]),
        ([x, yy, z + 1.0], [u0, v0]),
    ];
    for (pos, uv) in corners.iter() {
        mesh.vertices.push(Vertex {
            pos: *pos,
            normal: [0.0, 1.0, 0.0],
            uv: *uv,
            block_type: block as f32,
            ao: 1.0,
        });
    }
    mesh.indices.extend_from_slice(&[vi, vi + 1, vi + 2, vi, vi + 2, vi + 3]);
}

/// Emit a subdivided grid for the top face of a water block.
fn emit_water_grid(mesh: &mut MeshBuffers, wx: i32, y: i32, wz: i32) {
    const N: usize = 4;
    let base = mesh.vertices.len() as u32;
    // Surface just below the top of the water block itself so rivers and ponds
    // at any elevation (Vanilla terrain) sit where they should.
    let surf_y = y as f32 + 0.9;
    for gy in 0..=N {
        for gx in 0..=N {
            let x = wx as f32 + gx as f32 / N as f32;
            let z = wz as f32 + gy as f32 / N as f32;
            mesh.vertices.push(Vertex {
                pos: [x, surf_y, z],
                normal: [0.0, 1.0, 0.0],
                uv: [gx as f32 / N as f32, gy as f32 / N as f32],
                block_type: Block::Water as u8 as f32,
                ao: 1.0,
            });
        }
    }
    for gy in 0..N {
        for gx in 0..N {
            let a = base + (gy * (N + 1) + gx) as u32;
            let b = a + 1;
            let c = a + (N + 1) as u32;
            let d = c + 1;
            mesh.indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
}

fn quad_corners(normal: &[i32; 3]) -> [[f32; 3]; 4] {
    match normal {
        [1, 0, 0] => [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0], [1.0, 0.0, 1.0]],
        [-1, 0, 0] => [[0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.0]],
        [0, 1, 0] => [[0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]],
        [0, -1, 0] => [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 0.0, 0.0]],
        [0, 0, 1] => [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]],
        _ => [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.0]],
    }
}