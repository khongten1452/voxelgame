use crate::textures;
use crate::world::{World, Block, CHUNK_SIZE, WORLD_HEIGHT};

#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub block_type: f32,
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
        x if x == Block::Water as u8 => textures::TILE_STONE,
        _ => textures::TILE_STONE,
    }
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

    for lx in 0..CHUNK_SIZE {
        for y in 0..WORLD_HEIGHT {
            for lz in 0..CHUNK_SIZE {
                let wx = base_x + lx as i32;
                let wz = base_z + lz as i32;
                let block = world.get(wx, y as i32, wz);
                if block == Block::Air as u8 { continue; }

                let block_b = Block::from_u8(block);
                let is_water = block_b == Block::Water;
                let is_cutout = block_b == Block::Leaves || block_b == Block::Glass;

                for (offset, normal) in faces.iter() {
                    let nx = wx + offset[0];
                    let ny = y as i32 + offset[1];
                    let nz = wz + offset[2];
                    let neighbor = world.get(nx, ny, nz);
                    let neighbor_block = Block::from_u8(neighbor);

                    // Water: only draw the top surface, and only against air.
                    if is_water {
                        if offset[1] != 1 { continue; }
                        if neighbor != Block::Air as u8 { continue; }
                        emit_water_grid(&mut water, wx, y as i32, wz);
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
                    let uvs = [(u0, v1), (u1, v1), (u1, v0), (u0, v0)];
                    let corners = quad_corners(offset);

                    let vi = target.vertices.len() as u32;
                    for (idx, &(u, v)) in uvs.iter().enumerate() {
                        let corner = corners[idx];
                        target.vertices.push(Vertex {
                            pos: [wx as f32 + corner[0], y as f32 + corner[1], wz as f32 + corner[2]],
                            normal: *normal,
                            uv: [u, v],
                            block_type: block as f32,
                        });
                    }
                    target.indices.extend_from_slice(&[vi, vi + 1, vi + 2, vi, vi + 2, vi + 3]);
                }
            }
        }
    }

    ChunkMesh { opaque, water, transparent }
}

/// Emit a subdivided grid for the top face of a water block.
fn emit_water_grid(mesh: &mut MeshBuffers, wx: i32, y: i32, wz: i32) {
    const N: usize = 4;
    let base = mesh.vertices.len() as u32;
    let surf_y = crate::world::SEA_LEVEL as f32 + 0.9;
    let _ = y;
    for gy in 0..=N {
        for gx in 0..=N {
            let x = wx as f32 + gx as f32 / N as f32;
            let z = wz as f32 + gy as f32 / N as f32;
            mesh.vertices.push(Vertex {
                pos: [x, surf_y, z],
                normal: [0.0, 1.0, 0.0],
                uv: [gx as f32 / N as f32, gy as f32 / N as f32],
                block_type: Block::Water as u8 as f32,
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