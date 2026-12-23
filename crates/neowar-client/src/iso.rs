//! Isometric (2:1 diamond) projection between grid and world coordinates.
//!
//! Grid coordinates are continuous: tile `(x, y)` covers `x..x+1` by `y..y+1`
//! and its centre is `(x + 0.5, y + 0.5)`. The centre of the whole grid is the
//! world origin. Picking inverts the projection; it never tests sprite bounds.

use bevy::math::Vec2;

pub const TILE_WIDTH: f32 = 64.0;
pub const TILE_HEIGHT: f32 = 32.0;

/// World position of a grid point on a grid `size` tiles wide.
pub fn to_world(grid: Vec2, size: u8) -> Vec2 {
    let half = f32::from(size) / 2.0;
    let (x, y) = (grid.x - half, grid.y - half);
    Vec2::new((x - y) * TILE_WIDTH / 2.0, -(x + y) * TILE_HEIGHT / 2.0)
}

/// Grid point under a world position. The inverse of [`to_world`].
pub fn to_grid(world: Vec2, size: u8) -> Vec2 {
    let half = f32::from(size) / 2.0;
    let across = world.x / (TILE_WIDTH / 2.0);
    let down = -world.y / (TILE_HEIGHT / 2.0);
    Vec2::new((across + down) / 2.0 + half, (down - across) / 2.0 + half)
}

/// World position of the centre of a tile.
pub fn tile_center(x: u8, y: u8, size: u8) -> Vec2 {
    to_world(Vec2::new(f32::from(x) + 0.5, f32::from(y) + 0.5), size)
}

/// The tile under a world position, or `None` outside the grid.
pub fn pick(world: Vec2, size: u8) -> Option<(u8, u8)> {
    let grid = to_grid(world, size).floor();
    let inside = |value: f32| value >= 0.0 && value < f32::from(size);
    (inside(grid.x) && inside(grid.y)).then_some((grid.x as u8, grid.y as u8))
}

/// World position of a place on the world map, given in cells from the
/// middle of the view. A cell's middle has whole coordinates.
pub fn map_to_world(offset: Vec2) -> Vec2 {
    Vec2::new(
        (offset.x - offset.y) * TILE_WIDTH / 2.0,
        -(offset.x + offset.y) * TILE_HEIGHT / 2.0,
    )
}

/// The world map cell under a world position, in cells from the middle of
/// the view. The inverse of [`map_to_world`], to the nearest cell.
pub fn map_cell(world: Vec2) -> (i32, i32) {
    let across = world.x / (TILE_WIDTH / 2.0);
    let down = -world.y / (TILE_HEIGHT / 2.0);
    (
        ((across + down) / 2.0).round() as i32,
        ((down - across) / 2.0).round() as i32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [u8; 3] = [1, 12, 24];

    #[test]
    fn projection_round_trips_for_every_tile_corner() {
        for size in SIZES {
            for x in 0..=size {
                for y in 0..=size {
                    let grid = Vec2::new(f32::from(x), f32::from(y));
                    let back = to_grid(to_world(grid, size), size);
                    assert!(back.distance(grid) < 1e-4, "{grid} came back as {back}");
                }
            }
        }
    }

    #[test]
    fn picking_a_tile_centre_returns_that_tile() {
        for size in SIZES {
            for x in 0..size {
                for y in 0..size {
                    assert_eq!(pick(tile_center(x, y, size), size), Some((x, y)));
                }
            }
        }
    }

    #[test]
    fn picking_near_a_tile_edge_stays_in_that_tile() {
        let size = 12;
        let centre = tile_center(3, 7, size);
        for offset in [
            Vec2::new(TILE_WIDTH * 0.45, 0.0),
            Vec2::new(-TILE_WIDTH * 0.45, 0.0),
            Vec2::new(0.0, TILE_HEIGHT * 0.45),
            Vec2::new(0.0, -TILE_HEIGHT * 0.45),
        ] {
            assert_eq!(pick(centre + offset, size), Some((3, 7)));
        }
    }

    #[test]
    fn picking_outside_the_grid_returns_nothing() {
        let size = 12;
        let top = to_world(Vec2::ZERO, size);
        assert_eq!(pick(top + Vec2::new(0.0, 5.0), size), None);
        assert_eq!(pick(Vec2::new(10_000.0, 0.0), size), None);
        assert_eq!(pick(Vec2::new(0.0, -10_000.0), size), None);
    }

    #[test]
    fn a_world_map_cell_is_picked_anywhere_inside_its_diamond() {
        assert_eq!(map_to_world(Vec2::ZERO), Vec2::ZERO);
        for x in -20..=20 {
            for y in -20..=20 {
                let centre = map_to_world(Vec2::new(x as f32, y as f32));
                assert_eq!(map_cell(centre), (x, y));
                for offset in [
                    Vec2::new(TILE_WIDTH * 0.45, 0.0),
                    Vec2::new(-TILE_WIDTH * 0.45, 0.0),
                    Vec2::new(0.0, TILE_HEIGHT * 0.45),
                    Vec2::new(0.0, -TILE_HEIGHT * 0.45),
                ] {
                    assert_eq!(map_cell(centre + offset), (x, y));
                }
            }
        }
        // East on the map is down and to the right on the screen.
        let east = map_to_world(Vec2::new(1.0, 0.0));
        assert!(east.x > 0.0 && east.y < 0.0);
    }

    #[test]
    fn the_grid_is_centred_and_x_runs_down_right() {
        assert_eq!(to_world(Vec2::new(6.0, 6.0), 12), Vec2::ZERO);
        let origin = tile_center(0, 0, 12);
        let along_x = tile_center(1, 0, 12);
        assert!(along_x.x > origin.x && along_x.y < origin.y);
    }
}
