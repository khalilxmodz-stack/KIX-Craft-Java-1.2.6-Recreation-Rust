//! Player movement and axis-separated block collision for KIX Craft.
//! Dimensions and eye offset match the values found in the Alpha 1.2.6 reference.

use crate::coordinates::{BlockPos, ChunkPos};
use crate::world::World;

pub const PLAYER_WIDTH: f64 = 0.6;
pub const PLAYER_HEIGHT: f64 = 1.8;
pub const PLAYER_EYE_HEIGHT: f64 = 1.62;
pub const PLAYER_STEP_HEIGHT: f64 = 0.5;

const GROUND_ACCELERATION: f64 = 0.1;
const AIR_ACCELERATION: f64 = 0.02;
const JUMP_VELOCITY: f64 = 0.52;
const GRAVITY: f64 = 0.08;
const AIR_DRAG: f64 = 0.91;
const GROUND_DRAG: f64 = 0.546;
const VERTICAL_DRAG: f64 = 0.98;
const WATER_DRAG: f64 = 0.8;
const LAVA_DRAG: f64 = 0.5;
const WATER_ACCELERATION: f64 = 0.015;
const LAVA_ACCELERATION: f64 = 0.01;
const WATER_MAX_HORIZONTAL_SPEED: f64 = 0.08;
const GROUND_FRICTION_FACTOR: f64 = 0.91;
const GROUND_ACCELERATION_FACTOR: f64 = 0.16277136;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerStep {
    pub collided_x: bool,
    pub collided_y: bool,
    pub collided_z: bool,
    pub on_ground: bool,
    pub in_water: bool,
    pub in_lava: bool,
    pub fall_damage: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerPhysics {
    pub x: f64,
    /// Feet position; legacy NBT stores the player's eye position.
    pub y: f64,
    pub z: f64,
    pub velocity_x: f64,
    pub velocity_y: f64,
    pub velocity_z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub fall_distance: f32,
    pub health: f32,
}

impl PlayerPhysics {
    #[must_use]
    pub fn new(x: f64, feet_y: f64, z: f64) -> Self {
        Self {
            x,
            y: feet_y,
            z,
            velocity_x: 0.0,
            velocity_y: 0.0,
            velocity_z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
            fall_distance: 0.0,
            health: 20.0,
        }
    }

    #[must_use]
    pub fn chunk_position(&self) -> ChunkPos {
        BlockPos::new(floor_i32(self.x), floor_i32(self.y), floor_i32(self.z)).chunk_pos()
    }

    #[must_use]
    pub fn eye_position(&self) -> [f64; 3] {
        [self.x, self.y + PLAYER_EYE_HEIGHT, self.z]
    }

    #[must_use]
    pub fn bounding_box(&self) -> [f64; 6] {
        let half = PLAYER_WIDTH * 0.5;
        [
            self.x - half,
            self.y,
            self.z - half,
            self.x + half,
            self.y + PLAYER_HEIGHT,
            self.z + half,
        ]
    }

    /// Advances one fixed 20 Hz game tick with normalized forward/strafe input. The caller owns the tick clock.
    pub fn tick(
        &mut self,
        world: &World,
        forward: f32,
        strafe: f32,
        jump: bool,
        yaw: f32,
        pitch: f32,
    ) -> PlayerStep {
        self.yaw = normalize_yaw(yaw);
        self.pitch = pitch.clamp(-90.0, 90.0);

        let in_water = self.intersects_fluid(world, true);
        let in_lava = self.intersects_fluid(world, false);
        let was_grounded = self.on_ground;
        let initial_ground_drag = self.ground_drag(world);
        let ground_acceleration =
            GROUND_ACCELERATION * (GROUND_ACCELERATION_FACTOR / initial_ground_drag.powi(3));
        let movement_acceleration = if in_water {
            // Swimming uses fluid resistance even when the feet touch the river bed;
            // do not accidentally apply the much stronger ground acceleration.
            WATER_ACCELERATION
        } else if in_lava {
            LAVA_ACCELERATION
        } else if was_grounded {
            ground_acceleration
        } else {
            AIR_ACCELERATION
        };
        self.move_flying(strafe as f64, forward as f64, movement_acceleration);

        if jump && was_grounded && !in_water && !in_lava {
            self.velocity_y = JUMP_VELOCITY;
            self.on_ground = false;
        }

        if in_water || in_lava {
            self.velocity_y -= 0.02;
            if jump {
                self.velocity_y += if in_water { 0.04 } else { 0.02 };
            }
        } else {
            self.velocity_y -= GRAVITY;
        }

        let requested = [self.velocity_x, self.velocity_y, self.velocity_z];
        let mut collision = self.resolve_motion(world, requested);

        if (was_grounded || collision.on_ground) && (collision.collided_x || collision.collided_z) {
            let mut stepped = self.clone();
            stepped.x -= collision.dx;
            stepped.y -= collision.dy;
            stepped.z -= collision.dz;
            let raised = stepped.resolve_step(world, requested);
            let normal_distance = collision.dx * collision.dx + collision.dz * collision.dz;
            let raised_distance = raised.dx * raised.dx + raised.dz * raised.dz;
            if raised_distance > normal_distance + 1.0e-8 {
                *self = stepped;
                collision = raised;
            }
        }

        if collision.collided_x {
            self.velocity_x = 0.0;
        }
        if collision.collided_y {
            self.velocity_y = 0.0;
        }
        if collision.collided_z {
            self.velocity_z = 0.0;
        }
        self.on_ground = collision.on_ground;
        let downward_distance = (-collision.dy).max(0.0) as f32;
        let mut fall_damage = 0_u8;
        if self.on_ground {
            self.fall_distance += downward_distance;
            fall_damage = (self.fall_distance - 3.0)
                .ceil()
                .clamp(0.0, f32::from(u8::MAX)) as u8;
            self.health = (self.health - f32::from(fall_damage)).max(0.0);
            self.fall_distance = 0.0;
        } else {
            self.fall_distance += downward_distance;
        }

        let horizontal_drag = if in_water {
            WATER_DRAG
        } else if in_lava {
            LAVA_DRAG
        } else if self.on_ground {
            self.ground_drag(world)
        } else {
            AIR_DRAG
        };
        self.velocity_x *= horizontal_drag;
        self.velocity_z *= horizontal_drag;
        if in_water {
            let horizontal_speed =
                (self.velocity_x * self.velocity_x + self.velocity_z * self.velocity_z).sqrt();
            if horizontal_speed > WATER_MAX_HORIZONTAL_SPEED {
                let scale = WATER_MAX_HORIZONTAL_SPEED / horizontal_speed;
                self.velocity_x *= scale;
                self.velocity_z *= scale;
            }
        }

        self.velocity_y *= if in_water {
            WATER_DRAG
        } else if in_lava {
            LAVA_DRAG
        } else {
            VERTICAL_DRAG
        };

        PlayerStep {
            collided_x: collision.collided_x,
            collided_y: collision.collided_y,
            collided_z: collision.collided_z,
            on_ground: self.on_ground,
            in_water,
            in_lava,
            fall_damage,
        }
    }

    fn ground_drag(&self, world: &World) -> f64 {
        let support = BlockPos::new(
            floor_i32(self.x),
            floor_i32(self.y - 1.0e-4),
            floor_i32(self.z),
        );
        world
            .get_block(support)
            .map(|block| block.friction() * GROUND_FRICTION_FACTOR)
            .unwrap_or(GROUND_DRAG)
    }

    fn move_flying(&mut self, strafe: f64, forward: f64, acceleration: f64) {
        let mut length = (strafe * strafe + forward * forward).sqrt();
        if length < 0.01 {
            return;
        }
        if length < 1.0 {
            length = 1.0;
        }
        let scale = acceleration / length;
        let strafe = strafe * scale;
        let forward = forward * scale;
        let yaw = f64::from(self.yaw).to_radians();
        let (sin, cos) = yaw.sin_cos();
        self.velocity_x += strafe * cos - forward * sin;
        self.velocity_z += forward * cos + strafe * sin;
    }

    fn intersects_fluid(&self, world: &World, water: bool) -> bool {
        let bounds = self.bounding_box();
        for x in floor_i32(bounds[0])..=floor_i32(bounds[3] - 1.0e-7) {
            for y in floor_i32(bounds[1])..=floor_i32(bounds[4] - 1.0e-7) {
                for z in floor_i32(bounds[2])..=floor_i32(bounds[5] - 1.0e-7) {
                    if let Some(block) = world.get_block(BlockPos::new(x, y, z)) {
                        if (water && block.is_water()) || (!water && block.is_lava()) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    fn resolve_motion(&mut self, world: &World, requested: [f64; 3]) -> Collision {
        let mut result = Collision::default();
        let dy = clip_axis(world, self.bounding_box(), requested[1], Axis::Y);
        self.y += dy;
        result.dy = dy;
        result.collided_y = (requested[1] - dy).abs() > 1.0e-8;
        result.on_ground = result.collided_y && requested[1] < 0.0;

        let dx = clip_axis(world, self.bounding_box(), requested[0], Axis::X);
        self.x += dx;
        result.dx = dx;
        result.collided_x = (requested[0] - dx).abs() > 1.0e-8;

        let dz = clip_axis(world, self.bounding_box(), requested[2], Axis::Z);
        self.z += dz;
        result.dz = dz;
        result.collided_z = (requested[2] - dz).abs() > 1.0e-8;
        result
    }

    fn resolve_step(&mut self, world: &World, requested: [f64; 3]) -> Collision {
        let mut result = Collision::default();
        let up = clip_axis(world, self.bounding_box(), PLAYER_STEP_HEIGHT, Axis::Y);
        if up < PLAYER_STEP_HEIGHT - 1.0e-8 {
            return result;
        }
        self.y += up;

        let dx = clip_axis(world, self.bounding_box(), requested[0], Axis::X);
        self.x += dx;
        result.dx = dx;
        result.collided_x = (requested[0] - dx).abs() > 1.0e-8;

        let dz = clip_axis(world, self.bounding_box(), requested[2], Axis::Z);
        self.z += dz;
        result.dz = dz;
        result.collided_z = (requested[2] - dz).abs() > 1.0e-8;

        let down = clip_axis(world, self.bounding_box(), requested[1] - up, Axis::Y);
        self.y += down;
        result.dy = up + down;
        result.collided_y = true;
        result.on_ground = down < 0.0;
        result
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Collision {
    dx: f64,
    dy: f64,
    dz: f64,
    collided_x: bool,
    collided_y: bool,
    collided_z: bool,
    on_ground: bool,
}

#[derive(Clone, Copy)]
enum Axis {
    X,
    Y,
    Z,
}

fn clip_axis(world: &World, bounds: [f64; 6], mut amount: f64, axis: Axis) -> f64 {
    if amount.abs() < 1.0e-10 {
        return 0.0;
    }

    let index = match axis {
        Axis::X => 0,
        Axis::Y => 1,
        Axis::Z => 2,
    };
    let mut sweep_min = [bounds[0], bounds[1], bounds[2]];
    let mut sweep_max = [bounds[3], bounds[4], bounds[5]];
    if amount < 0.0 {
        sweep_min[index] += amount;
    } else {
        sweep_max[index] += amount;
    }

    for x in floor_i32(sweep_min[0])..=floor_i32(sweep_max[0] - 1.0e-7) {
        for y in floor_i32(sweep_min[1])..=floor_i32(sweep_max[1] - 1.0e-7) {
            for z in floor_i32(sweep_min[2])..=floor_i32(sweep_max[2] - 1.0e-7) {
                let position = BlockPos::new(x, y, z);
                let Some(block) = world.get_block(position) else {
                    continue;
                };
                let metadata = world.get_metadata(position).unwrap_or(0);
                for shape in block.collision_boxes(metadata) {
                    let shape_min = [
                        f64::from(x) + shape.min[0],
                        f64::from(y) + shape.min[1],
                        f64::from(z) + shape.min[2],
                    ];
                    let shape_max = [
                        f64::from(x) + shape.max[0],
                        f64::from(y) + shape.max[1],
                        f64::from(z) + shape.max[2],
                    ];
                    let other_axes_overlap = (0..3).filter(|&other| other != index).all(|other| {
                        bounds[other + 3] > shape_min[other] + 1.0e-9
                            && bounds[other] < shape_max[other] - 1.0e-9
                    });
                    if !other_axes_overlap {
                        continue;
                    }

                    if amount > 0.0 && bounds[index + 3] <= shape_min[index] {
                        amount = amount.min(shape_min[index] - bounds[index + 3]);
                    } else if amount < 0.0 && bounds[index] >= shape_max[index] {
                        amount = amount.max(shape_max[index] - bounds[index]);
                    }
                }
            }
        }
    }
    amount
}

fn floor_i32(value: f64) -> i32 {
    value.floor() as i32
}

fn normalize_yaw(yaw: f32) -> f32 {
    let mut result = yaw % 360.0;
    if result >= 180.0 {
        result -= 360.0;
    } else if result < -180.0 {
        result += 360.0;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{PlayerPhysics, PLAYER_EYE_HEIGHT};
    use crate::block::BlockId;
    use crate::chunk::Chunk;
    use crate::coordinates::{ChunkPos, LocalBlockPos};
    use crate::world::World;

    fn floor_world() -> World {
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        for x in 0..16 {
            for z in 0..16 {
                chunk.set_block(LocalBlockPos::new(x, 0, z).unwrap(), BlockId::STONE);
            }
        }
        world.insert_chunk(chunk);
        world
    }

    #[test]
    fn player_falls_and_lands_on_floor() {
        let world = floor_world();
        let mut player = PlayerPhysics::new(4.5, 5.0, 4.5);
        for _ in 0..120 {
            player.tick(&world, 0.0, 0.0, false, 0.0, 0.0);
        }
        assert!(player.on_ground);
        assert!((player.y - 1.0).abs() < 1.0e-6);
        assert_eq!(player.eye_position()[1], player.y + PLAYER_EYE_HEIGHT);
    }

    #[test]
    fn player_collides_with_wall() {
        let mut world = floor_world();
        let mut chunk = world.remove_chunk(ChunkPos::new(0, 0)).unwrap();
        for y in 1..4 {
            for z in 0..16 {
                chunk.set_block(LocalBlockPos::new(6, y, z).unwrap(), BlockId::STONE);
            }
        }
        world.insert_chunk(chunk);
        let mut player = PlayerPhysics::new(4.5, 1.0, 4.5);
        for _ in 0..60 {
            player.tick(&world, 1.0, 0.0, false, -90.0, 0.0);
        }
        assert!(player.x <= 5.700_001 && player.x >= 5.69);
    }

    #[test]
    fn jump_only_starts_while_grounded() {
        let world = floor_world();
        let mut player = PlayerPhysics::new(4.5, 1.0, 4.5);
        player.on_ground = true;
        player.tick(&world, 0.0, 0.0, true, 0.0, 0.0);
        assert!(player.velocity_y > 0.0);
        let first = player.velocity_y;
        player.tick(&world, 0.0, 0.0, true, 0.0, 0.0);
        assert!(player.velocity_y < first);
    }
    #[test]
    fn jump_clears_a_full_one_block_obstacle_with_room_to_spare() {
        let world = floor_world();
        let mut player = PlayerPhysics::new(4.5, 1.0, 4.5);
        player.on_ground = true;
        let mut highest = player.y;

        for tick in 0..32 {
            player.tick(&world, 0.0, 0.0, tick == 0, 0.0, 0.0);
            highest = highest.max(player.y);
        }

        assert!(highest - 1.0 > 1.2, "jump height was {}", highest - 1.0);
    }

    #[test]
    fn fall_damage_starts_after_three_blocks_and_reduces_player_health() {
        let world = floor_world();
        let mut player = PlayerPhysics::new(4.5, 9.0, 4.5);
        let mut damage = 0;
        for _ in 0..240 {
            let step = player.tick(&world, 0.0, 0.0, false, 0.0, 0.0);
            if step.fall_damage > 0 {
                damage = step.fall_damage;
                break;
            }
        }
        assert_eq!(damage, 5);
        assert_eq!(player.health, 15.0);
        assert!(player.on_ground);
        assert_eq!(player.fall_distance, 0.0);
    }

    #[test]
    fn swimming_uses_fluid_acceleration_and_is_slower_than_ground_movement() {
        fn sustained_speed(in_water: bool) -> f64 {
            let mut world = floor_world();
            if in_water {
                let mut chunk = world.remove_chunk(ChunkPos::new(0, 0)).unwrap();
                for x in 1..15 {
                    for z in 1..15 {
                        for y in 1..4 {
                            chunk.set_block(
                                LocalBlockPos::new(x, y, z).unwrap(),
                                BlockId::WATER_STILL,
                            );
                        }
                    }
                }
                world.insert_chunk(chunk);
            }

            let mut player = PlayerPhysics::new(4.5, 1.0, 4.5);
            player.on_ground = true;
            for _ in 0..100 {
                player.tick(&world, 1.0, 0.0, false, 0.0, 0.0);
            }
            (player.velocity_x * player.velocity_x + player.velocity_z * player.velocity_z).sqrt()
        }

        let ground_speed = sustained_speed(false);
        let swimming_speed = sustained_speed(true);
        assert!(
            swimming_speed < ground_speed * 0.35,
            "water speed {swimming_speed} should be much lower than ground speed {ground_speed}"
        );
        assert!(swimming_speed <= super::WATER_MAX_HORIZONTAL_SPEED + 1.0e-9);
    }

    #[test]
    fn ice_uses_its_higher_legacy_slipperiness() {
        fn speed_on(block: BlockId) -> f64 {
            let mut world = floor_world();
            let mut chunk = world.remove_chunk(ChunkPos::new(0, 0)).unwrap();
            chunk.set_block(LocalBlockPos::new(4, 0, 4).unwrap(), block);
            world.insert_chunk(chunk);
            let mut player = PlayerPhysics::new(4.5, 1.0, 4.5);
            player.on_ground = true;
            player.tick(&world, 0.0, 1.0, false, 0.0, 0.0);
            for _ in 0..5 {
                player.tick(&world, 0.0, 0.0, false, 0.0, 0.0);
            }
            player.velocity_x.abs()
        }
        assert!(speed_on(BlockId::ICE) > speed_on(BlockId::STONE));
    }

    #[test]
    fn lava_and_water_apply_different_horizontal_drag() {
        fn velocity_in(fluid: BlockId) -> f64 {
            let mut world = floor_world();
            let mut chunk = world.remove_chunk(ChunkPos::new(0, 0)).unwrap();
            chunk.set_block(LocalBlockPos::new(4, 1, 4).unwrap(), fluid);
            world.insert_chunk(chunk);
            let mut player = PlayerPhysics::new(4.5, 1.0, 4.5);
            player.velocity_x = 0.1;
            player.tick(&world, 0.0, 0.0, false, 0.0, 0.0);
            player.velocity_x.abs()
        }
        assert!(velocity_in(BlockId::WATER_STILL) > velocity_in(BlockId::LAVA_STILL));
    }
}
