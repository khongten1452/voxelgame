//! Ambient wildlife: a small herd of blocky animals (cows, sheep, pigs,
//! chickens, rabbits) that wander around the player's world.
//!
//! Animals are built from boxy body parts (head, torso, legs) textured from
//! the procedural skin tiles in `textures::TILE_ANIMAL_*`. They roam, graze,
//! turn around at obstacles and fall with gravity. The whole herd is rendered
//! as one dynamic vertex/index buffer per frame in the scene pass (opaque
//! geometry, so they cast shadows and receive normal lighting).

use crate::textures;
use crate::world::{Block, World, WORLD_HEIGHT};
use crate::mesh::Vertex;

pub const MAX_ANIMALS: usize = 28;
/// Range around the player within which new animals spawn.
const SPAWN_RADIUS: f32 = 56.0;
/// Distance beyond which an animal is recycled to the far side of the player.
const DESPAWN_RADIUS: f32 = 96.0;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Species {
    Cow,
    Sheep,
    Pig,
    Chicken,
    Rabbit,
}

impl Species {
    pub fn skin_tile(self) -> u32 {
        match self {
            Species::Cow => textures::TILE_ANIMAL_COW,
            Species::Sheep => textures::TILE_ANIMAL_SHEEP,
            Species::Pig => textures::TILE_ANIMAL_PIG,
            Species::Chicken => textures::TILE_ANIMAL_CHICKEN,
            Species::Rabbit => textures::TILE_ANIMAL_RABBIT,
        }
    }

    /// Body dimensions (width, height, length) in world units.
    pub fn size(self) -> (f32, f32, f32) {
        match self {
            Species::Cow => (0.75, 0.95, 1.30),
            Species::Sheep => (0.70, 0.85, 1.05),
            Species::Pig => (0.62, 0.70, 0.95),
            Species::Chicken => (0.38, 0.45, 0.52),
            Species::Rabbit => (0.28, 0.30, 0.42),
        }
    }

    /// Maximum walking speed in blocks/second.
    pub fn speed(self) -> f32 {
        match self {
            Species::Cow => 1.1,
            Species::Sheep => 1.2,
            Species::Pig => 1.4,
            Species::Chicken => 1.6,
            Species::Rabbit => 2.6,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Species::Cow => "cow",
            Species::Sheep => "sheep",
            Species::Pig => "pig",
            Species::Chicken => "chicken",
            Species::Rabbit => "rabbit",
        }
    }

    fn from_u32(v: u32) -> Species {
        match v % 5 {
            0 => Species::Cow,
            1 => Species::Sheep,
            2 => Species::Pig,
            3 => Species::Chicken,
            _ => Species::Rabbit,
        }
    }
}

pub struct Animal {
    pub species: Species,
    pub pos: [f32; 3],
    pub yaw: f32,
    pub vel_y: f32,
    /// Time until the next random turn / idle decision.
    pub think_timer: f32,
    /// Whether the animal is currently walking (false = grazing/idle).
    pub walking: bool,
    /// Walk animation phase (leg swing).
    pub anim_phase: f32,
    pub on_ground: bool,
    /// Per-animal seed so herds don't move in lockstep.
    pub seed: u32,
}

pub struct Herd {
    pub animals: Vec<Animal>,
    rng: u32,
}

impl Herd {
    pub fn new() -> Self {
        Self {
            animals: Vec::new(),
            rng: 0x1234_5678,
        }
    }

    fn next_rand(&mut self) -> u32 {
        // xorshift32
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x
    }

    fn rand_f32(&mut self) -> f32 {
        (self.next_rand() & 0xFFFF) as f32 / 65535.0
    }

    /// Spawn an initial population around `center` on solid ground.
    pub fn populate(&mut self, world: &World, center: [f32; 3]) {
        let mut attempts = 0;
        while self.animals.len() < MAX_ANIMALS && attempts < 600 {
            attempts += 1;
            let angle = self.rand_f32() * std::f32::consts::TAU;
            let dist = 8.0 + self.rand_f32() * SPAWN_RADIUS;
            let x = center[0] + angle.cos() * dist;
            let z = center[2] + angle.sin() * dist;
            if let Some(y) = standable_y(world, x, z) {
                let species = Species::from_u32(self.next_rand());
                let yaw = self.rand_f32() * std::f32::consts::TAU;
                let think = self.rand_f32() * 3.0;
                let phase = self.rand_f32() * std::f32::consts::TAU;
                let seed = self.next_rand();
                self.animals.push(Animal {
                    species,
                    pos: [x, y, z],
                    yaw,
                    vel_y: 0.0,
                    think_timer: think,
                    walking: false,
                    anim_phase: phase,
                    on_ground: true,
                    seed,
                });
            }
        }
    }

    /// Advance the herd simulation and keep the population near the player.
    pub fn update(&mut self, world: &World, dt: f32, player: [f32; 3]) {
        // Keep the population topped up around the player.
        if self.animals.len() < MAX_ANIMALS {
            let mut spawned = 0;
            for _ in 0..8 {
                if self.animals.len() >= MAX_ANIMALS || spawned >= 2 {
                    break;
                }
                let angle = self.rand_f32() * std::f32::consts::TAU;
                let dist = 24.0 + self.rand_f32() * (SPAWN_RADIUS - 24.0);
                let x = player[0] + angle.cos() * dist;
                let z = player[2] + angle.sin() * dist;
                if let Some(y) = standable_y(world, x, z) {
                    let species = Species::from_u32(self.next_rand());
                    let yaw = self.rand_f32() * std::f32::consts::TAU;
                    let think = self.rand_f32() * 2.0;
                    let phase = self.rand_f32() * std::f32::consts::TAU;
                    let seed = self.next_rand();
                    self.animals.push(Animal {
                        species,
                        pos: [x, y, z],
                        yaw,
                        vel_y: 0.0,
                        think_timer: think,
                        walking: false,
                        anim_phase: phase,
                        on_ground: true,
                        seed,
                    });
                    spawned += 1;
                }
            }
        }

        for i in 0..self.animals.len() {
            // Recycle animals that wandered too far from the player.
            let dx = self.animals[i].pos[0] - player[0];
            let dz = self.animals[i].pos[2] - player[2];
            if dx * dx + dz * dz > DESPAWN_RADIUS * DESPAWN_RADIUS {
                let ang = self.next_rand() as f32 / u32::MAX as f32 * std::f32::consts::TAU;
                let d = SPAWN_RADIUS * 0.6;
                let nx = player[0] + ang.cos() * d;
                let nz = player[2] + ang.sin() * d;
                if let Some(ny) = standable_y(world, nx, nz) {
                    let a = &mut self.animals[i];
                    a.pos = [nx, ny, nz];
                    a.vel_y = 0.0;
                    a.on_ground = true;
                }
                continue;
            }
            // Draw the random numbers for this animal up front so the borrow
            // of `self.animals[i]` below doesn't conflict with `&mut self`.
            let r_think = self.rand_f32();
            let r_walk = self.rand_f32();
            let r_turn = self.rand_f32();
            let r_delta = self.rand_f32();
            let r_obst = self.rand_f32();
            let a = &mut self.animals[i];

            a.think_timer -= dt;
            if a.think_timer <= 0.0 {
                a.think_timer = 1.2 + r_think * 4.0;
                a.walking = r_walk < 0.62;
                if r_turn < 0.35 {
                    // Turn to a new heading.
                    let delta = (r_delta - 0.5) * 2.4;
                    a.yaw += delta;
                }
            }

            // Gravity.
            a.vel_y -= 20.0 * dt;
            if a.vel_y < -40.0 {
                a.vel_y = -40.0;
            }

            let mut nx = a.pos[0];
            let mut nz = a.pos[2];
            if a.walking {
                let sp = a.species.speed();
                let wx = a.yaw.sin() * sp * dt;
                let wz = a.yaw.cos() * sp * dt;
                // Don't walk into water or off a cliff: probe the destination.
                let tx = a.pos[0] + wx;
                let tz = a.pos[2] + wz;
                if walkable(world, tx, a.pos[1], tz) {
                    nx = tx;
                    nz = tz;
                } else {
                    // Hit an obstacle: turn around.
                    a.yaw += std::f32::consts::PI * (0.5 + r_obst * 0.5);
                    a.think_timer = 0.5;
                }
                a.anim_phase += dt * sp * 3.2;
            }

            // Vertical move with ground snap.
            let mut ny = a.pos[1] + a.vel_y * dt;
            let ground = ground_below(world, nx, ny as i32 + 2, nz);
            if let Some(gy) = ground {
                let feet = gy as f32 + 1.0;
                if ny <= feet {
                    // Step up one block if the terrain rises (small animals can).
                    let step_ok = feet - a.pos[1] <= 1.05;
                    if step_ok || a.vel_y < 0.0 {
                        ny = feet;
                        a.vel_y = 0.0;
                        a.on_ground = true;
                    } else {
                        // Blocked by a taller step: stop moving horizontally.
                        nx = a.pos[0];
                        nz = a.pos[2];
                        ny = feet;
                        a.vel_y = 0.0;
                        a.on_ground = true;
                    }
                } else {
                    a.on_ground = false;
                }
            } else {
                a.on_ground = false;
            }
            a.pos = [nx, ny.clamp(1.0, WORLD_HEIGHT as f32 - 3.0), nz];
        }
    }

    /// Build the merged vertex/index buffer for every animal in the herd.
    pub fn build_mesh(&self) -> (Vec<Vertex>, Vec<u32>) {
        let mut verts = Vec::new();
        let mut indices = Vec::new();
        for a in &self.animals {
            emit_animal(a, &mut verts, &mut indices);
        }
        (verts, indices)
    }
}

/// Top surface y (the block the animal stands on) at a column, if it's a
/// solid, non-water, non-plant block with air above.
fn standable_y(world: &World, x: f32, z: f32) -> Option<f32> {
    let bx = x.floor() as i32;
    let bz = z.floor() as i32;
    for y in (1..WORLD_HEIGHT as i32 - 2).rev() {
        let b = Block::from_u8(world.get(bx, y, bz));
        // Skip air and plants (tall grass, flowers, lily pads) sitting on top.
        if b == Block::Air || b.is_plant() {
            continue;
        }
        // The first non-plant block is water: the ground below is seabed, which
        // is not standable for land animals.
        if b == Block::Water {
            return None;
        }
        if !b.is_solid() {
            continue;
        }
        // The block above the ground must be free (air or a plant).
        let above = Block::from_u8(world.get(bx, y + 1, bz));
        if above != Block::Air && !above.is_plant() {
            return None;
        }
        return Some(y as f32 + 1.0);
    }
    None
}

/// Whether an animal can stand at (x, z) at roughly height y: a solid block
/// within one step below, and not walking into water.
fn walkable(world: &World, x: f32, y: f32, z: f32) -> bool {
    let bx = x.floor() as i32;
    let bz = z.floor() as i32;
    let by = (y + 0.1).floor() as i32;
    for dy in 0..=1 {
        let b = Block::from_u8(world.get(bx, by + dy - 1, bz));
        if b == Block::Water {
            return false;
        }
    }
    // There must be solid ground at or one block below the feet.
    let below = Block::from_u8(world.get(bx, by - 1, bz));
    let at = Block::from_u8(world.get(bx, by, bz));
    below.is_solid() || at.is_solid()
}

/// Topmost solid ground y at or below `start_y` in a column.
fn ground_below(world: &World, x: f32, start_y: i32, z: f32) -> Option<i32> {
    let bx = x.floor() as i32;
    let bz = z.floor() as i32;
    for y in (1..=start_y.min(WORLD_HEIGHT as i32 - 2)).rev() {
        let b = Block::from_u8(world.get(bx, y, bz));
        if b.is_solid() {
            return Some(y);
        }
    }
    None
}

/// Skin UV for one of the 2x2 quadrants of an animal skin tile.
#[derive(Copy, Clone)]
enum SkinPart {
    Body,
    Face,
    Leg,
    Accent,
}

fn skin_uv(species: Species, part: SkinPart) -> [f32; 4] {
    let tile = species.skin_tile();
    let [u0, v0, u1, v1] = textures::tile_uv(tile);
    let um = (u0 + u1) * 0.5;
    let vm = (v0 + v1) * 0.5;
    // Inset each quadrant slightly to avoid bleeding at the seams.
    let iu = (u1 - u0) * 0.01;
    let iv = (v1 - v0) * 0.01;
    match part {
        SkinPart::Body => [u0 + iu, v0 + iv, um - iu, vm - iv],
        SkinPart::Face => [um + iu, v0 + iv, u1 - iu, vm - iv],
        SkinPart::Leg => [u0 + iu, vm + iv, um - iu, v1 - iv],
        SkinPart::Accent => [um + iu, vm + iv, u1 - iu, v1 - iv],
    }
}

/// Accumulate an oriented box (position, yaw, local centre, half extents) into
/// the mesh. Each face gets the supplied skin quadrant.
#[allow(clippy::too_many_arguments)]
fn push_box(
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    origin: [f32; 3],
    yaw: f32,
    center: [f32; 3],
    half: [f32; 3],
    species: Species,
    body_part: SkinPart,
    face_part: SkinPart,
    block_type: f32,
) {
    let (sy, cy) = yaw.sin_cos();
    let to_world = |p: [f32; 3]| -> [f32; 3] {
        // Rotate around the animal's vertical axis through its origin.
        let x = p[0] * cy + p[2] * sy;
        let z = -p[0] * sy + p[2] * cy;
        [origin[0] + x, origin[1] + p[1], origin[2] + z]
    };
    let hx = half[0];
    let hy = half[1];
    let hz = half[2];
    let cx = center[0];
    let cyy = center[1];
    let cz = center[2];
    // Six faces: normal, quad corners in local space, skin quadrant.
    // The local +Z face is the front (face texture on the head).
    let faces: [([f32; 3], [[f32; 3]; 4], SkinPart); 6] = [
        ([0.0, 0.0, 1.0], [[cx - hx, cyy - hy, cz + hz], [cx + hx, cyy - hy, cz + hz], [cx + hx, cyy + hy, cz + hz], [cx - hx, cyy + hy, cz + hz]], face_part),
        ([0.0, 0.0, -1.0], [[cx + hx, cyy - hy, cz - hz], [cx - hx, cyy - hy, cz - hz], [cx - hx, cyy + hy, cz - hz], [cx + hx, cyy + hy, cz - hz]], body_part),
        ([1.0, 0.0, 0.0], [[cx + hx, cyy - hy, cz + hz], [cx + hx, cyy - hy, cz - hz], [cx + hx, cyy + hy, cz - hz], [cx + hx, cyy + hy, cz + hz]], body_part),
        ([-1.0, 0.0, 0.0], [[cx - hx, cyy - hy, cz - hz], [cx - hx, cyy - hy, cz + hz], [cx - hx, cyy + hy, cz + hz], [cx - hx, cyy + hy, cz - hz]], body_part),
        ([0.0, 1.0, 0.0], [[cx - hx, cyy + hy, cz + hz], [cx + hx, cyy + hy, cz + hz], [cx + hx, cyy + hy, cz - hz], [cx - hx, cyy + hy, cz - hz]], body_part),
        ([0.0, -1.0, 0.0], [[cx - hx, cyy - hy, cz - hz], [cx + hx, cyy - hy, cz - hz], [cx + hx, cyy - hy, cz + hz], [cx - hx, cyy - hy, cz + hz]], body_part),
    ];
    for (normal, corners, part) in faces.iter() {
        let n = {
            let x = normal[0] * cy + normal[2] * sy;
            let z = -normal[0] * sy + normal[2] * cy;
            [x, normal[1], z]
        };
        let [u0, v0, u1, v1] = skin_uv(species, *part);
        let a = to_world(corners[0]);
        let b = to_world(corners[1]);
        let c = to_world(corners[2]);
        let d = to_world(corners[3]);
        let vi = verts.len() as u32;
        let uvs = [[u0, v1], [u1, v1], [u1, v0], [u0, v0]];
        for (pos, uv) in [a, b, c, d].iter().zip(uvs.iter()) {
            verts.push(Vertex {
                pos: *pos,
                normal: n,
                uv: *uv,
                block_type,
                ao: 0.9,
            });
        }
        indices.extend_from_slice(&[vi, vi + 1, vi + 2, vi, vi + 2, vi + 3]);
    }
}

/// Emit one animal model from boxes: torso, head, four legs, plus a tail and
/// ears/horns/beak/wings depending on species.
fn emit_animal(a: &Animal, verts: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    // Animals are tagged as block_type 100+ so the shader treats them as a
    // solid (non-foliage, non-wind) surface.
    let bt = 100.0 + (a.species as u32) as f32;
    let (w, h, l) = a.species.size();
    let origin = a.pos;
    let yaw = a.yaw;
    // Leg swing: alternate diagonal legs while walking.
    let swing = if a.walking {
        a.anim_phase.sin() * 0.35
    } else {
        0.0
    };
    let body_h = h * 0.52;
    let leg_h = h * 0.42;
    let body_y = leg_h + body_h * 0.5;
    let leg_w = w * 0.18;
    // Torso.
    push_box(
        verts,
        indices,
        origin,
        yaw,
        [0.0, body_y, 0.0],
        [w * 0.5, body_h * 0.5, l * 0.5],
        a.species,
        SkinPart::Body,
        SkinPart::Body,
        bt,
    );
    // Head at the front (+Z).
    let head_w = w * 0.62;
    let head_h = h * 0.42;
    let head_l = l * 0.34;
    let head_y = leg_h + body_h * 0.72;
    let head_z = l * 0.5 + head_l * 0.42;
    push_box(
        verts,
        indices,
        origin,
        yaw,
        [0.0, head_y, head_z],
        [head_w * 0.5, head_h * 0.5, head_l * 0.5],
        a.species,
        SkinPart::Face,
        SkinPart::Face,
        bt,
    );
    // Legs: four corners of the torso, swinging in diagonal pairs.
    let lx = w * 0.34;
    let lz = l * 0.32;
    let leg_positions: [([f32; 2], f32); 4] = [
        ([-lx, lz], swing),
        ([lx, lz], -swing),
        ([-lx, -lz], -swing),
        ([lx, -lz], swing),
    ];
    for (p, sw) in leg_positions.iter() {
        let foot_z = p[1] + sw * leg_h * 0.6;
        push_box(
            verts,
            indices,
            origin,
            yaw,
            [p[0], leg_h * 0.5, foot_z],
            [leg_w * 0.5, leg_h * 0.5, leg_w * 0.5],
            a.species,
            SkinPart::Leg,
            SkinPart::Leg,
            bt,
        );
    }
    // Species details.
    match a.species {
        Species::Cow => {
            // Horns.
            for sx in [-1.0f32, 1.0] {
                push_box(
                    verts,
                    indices,
                    origin,
                    yaw,
                    [sx * head_w * 0.42, head_y + head_h * 0.55, head_z],
                    [0.06, 0.14, 0.06],
                    a.species,
                    SkinPart::Accent,
                    SkinPart::Accent,
                    bt,
                );
            }
        }
        Species::Sheep => {
            // No extra parts; woolly torso is enough.
        }
        Species::Pig => {
            // Ears.
            for sx in [-1.0f32, 1.0] {
                push_box(
                    verts,
                    indices,
                    origin,
                    yaw,
                    [sx * head_w * 0.36, head_y + head_h * 0.55, head_z - head_l * 0.1],
                    [0.05, 0.10, 0.05],
                    a.species,
                    SkinPart::Accent,
                    SkinPart::Accent,
                    bt,
                );
            }
        }
        Species::Chicken => {
            // Beak.
            push_box(
                verts,
                indices,
                origin,
                yaw,
                [0.0, head_y - head_h * 0.1, head_z + head_l * 0.5 + 0.05],
                [0.06, 0.05, 0.08],
                a.species,
                SkinPart::Accent,
                SkinPart::Accent,
                bt,
            );
            // Wings on the sides.
            for sx in [-1.0f32, 1.0] {
                push_box(
                    verts,
                    indices,
                    origin,
                    yaw,
                    [sx * (w * 0.5 + 0.03), body_y, 0.0],
                    [0.04, body_h * 0.35, l * 0.36],
                    a.species,
                    SkinPart::Body,
                    SkinPart::Body,
                    bt,
                );
            }
        }
        Species::Rabbit => {
            // Long ears.
            for sx in [-1.0f32, 1.0] {
                push_box(
                    verts,
                    indices,
                    origin,
                    yaw,
                    [sx * head_w * 0.28, head_y + head_h * 0.75, head_z - head_l * 0.15],
                    [0.045, 0.16, 0.035],
                    a.species,
                    SkinPart::Body,
                    SkinPart::Body,
                    bt,
                );
            }
            // Puff tail.
            push_box(
                verts,
                indices,
                origin,
                yaw,
                [0.0, body_y + body_h * 0.15, -l * 0.5 - 0.05],
                [0.08, 0.08, 0.08],
                a.species,
                SkinPart::Accent,
                SkinPart::Accent,
                bt,
            );
        }
    }
}