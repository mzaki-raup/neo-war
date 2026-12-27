//! The pictures of units, buildings and the world map: one sheet, drawn by
//! `scripts/draw-art.py` and built into the program.

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::*;
use bevy::sprite::Anchor;
use neowar_shared::config::{Branch, BuildingKind, NodeKind};

const SHEET: &[u8] = include_bytes!("../../../assets/atlas.png");
// The numbers `draw-art.py` draws with: a picture's size at normal zoom, how
// far below its top it touches the ground, pictures in a row, and pixels of
// the sheet to one of the game.
const CELL: Vec2 = Vec2::new(132.0, 116.0);
const GROUND: f32 = 80.0;
const COLUMNS: usize = 7;
const DETAIL: f32 = 2.0;
/// The size of the plate in the middle of its cell.
const PLATE: Vec2 = Vec2::new(28.0, 16.0);
/// How far a number is drawn above its picture: above every other picture
/// too, or a unit would hide the level of the one behind it.
const ABOVE: f32 = 60.0;

/// The pictures of the sheet, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picture {
    Soldiers,
    GunTeam,
    ArmoredCar,
    Tank,
    Launcher,
    HeavyTank,
    Mech,
    PatrolBoat,
    Frigate,
    Cruiser,
    Battleship,
    Submarine,
    Carrier,
    Drone,
    Helicopter,
    Propeller,
    Jet,
    Bomber,
    Stealth,
    Hq,
    Camp,
    Barracks,
    Shipyard,
    Dock,
    Airfield,
    Hangar,
    Hospital,
    RepairCenter,
    TechCenter,
    CommandCenter,
    CommunicationCenter,
    SpecialForceCenter,
    Mint,
    Bandits,
    Pirates,
    OwnIsland,
    OtherIsland,
    GoldNode,
    FoodNode,
    OilNode,
    GemsNode,
    PearlsNode,
    /// The white plate under a number, tinted and stretched.
    Plate,
}

impl Picture {
    /// What a unit looks like. A look stands for several levels, chosen to
    /// fit the names they have by default; the number tells them apart.
    pub fn unit(branch: Branch, level: u8) -> Self {
        match (branch, level) {
            (Branch::Army, 0..=3) => Self::Soldiers,
            (Branch::Army, 4..=6) => Self::GunTeam,
            (Branch::Army, 7..=9) => Self::ArmoredCar,
            (Branch::Army, 10..=13) => Self::Tank,
            (Branch::Army, 14 | 16) => Self::Launcher,
            (Branch::Army, 15 | 17) => Self::HeavyTank,
            (Branch::Army, _) => Self::Mech,
            (Branch::Navy, 0..=3) => Self::PatrolBoat,
            (Branch::Navy, 4..=6) => Self::Frigate,
            (Branch::Navy, 7 | 13 | 17) => Self::Submarine,
            (Branch::Navy, 8..=11 | 16) => Self::Cruiser,
            (Branch::Navy, 14 | 15 | 18) => Self::Carrier,
            (Branch::Navy, _) => Self::Battleship,
            (Branch::Air, 0..=1) => Self::Drone,
            (Branch::Air, 2 | 3 | 10) => Self::Helicopter,
            (Branch::Air, 4..=7) => Self::Propeller,
            (Branch::Air, 8 | 9 | 13 | 17 | 18) => Self::Jet,
            (Branch::Air, 14 | 16) => Self::Stealth,
            (Branch::Air, _) => Self::Bomber,
        }
    }

    pub fn building(kind: BuildingKind) -> Self {
        match kind {
            BuildingKind::Hq => Self::Hq,
            BuildingKind::Camp => Self::Camp,
            BuildingKind::Barracks => Self::Barracks,
            BuildingKind::Shipyard => Self::Shipyard,
            BuildingKind::Dock => Self::Dock,
            BuildingKind::Airfield => Self::Airfield,
            BuildingKind::Hangar => Self::Hangar,
            BuildingKind::Hospital => Self::Hospital,
            BuildingKind::RepairCenter => Self::RepairCenter,
            BuildingKind::TechCenter => Self::TechCenter,
            BuildingKind::CommandCenter => Self::CommandCenter,
            BuildingKind::CommunicationCenter => Self::CommunicationCenter,
            BuildingKind::SpecialForceCenter => Self::SpecialForceCenter,
            BuildingKind::Mint => Self::Mint,
        }
    }

    pub fn node(kind: NodeKind) -> Self {
        match kind {
            NodeKind::Gold => Self::GoldNode,
            NodeKind::Food => Self::FoodNode,
            NodeKind::Oil => Self::OilNode,
            NodeKind::Gems => Self::GemsNode,
            NodeKind::Pearls => Self::PearlsNode,
        }
    }

    /// Where it is on the sheet, in pixels of the sheet.
    fn cell(self) -> Rect {
        let index = self as usize;
        let corner = Vec2::new((index % COLUMNS) as f32, (index / COLUMNS) as f32) * CELL * DETAIL;
        Rect::from_corners(corner, corner + CELL * DETAIL)
    }
}

#[derive(Resource)]
pub struct Art(Handle<Image>);

fn sheet() -> Image {
    Image::from_buffer(
        SHEET,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::linear(),
        RenderAssetUsages::default(),
    )
    .expect("the built-in sheet is a PNG")
}

impl FromWorld for Art {
    fn from_world(world: &mut World) -> Self {
        Self(world.resource_mut::<Assets<Image>>().add(sheet()))
    }
}

impl Art {
    /// A picture whose footprint has its middle where the sprite is put.
    pub fn sprite(&self, picture: Picture, tint: Color) -> (Sprite, Anchor) {
        (
            Sprite {
                image: self.0.clone(),
                color: tint,
                rect: Some(picture.cell()),
                custom_size: Some(CELL),
                ..default()
            },
            Anchor(Vec2::new(0.0, 0.5 - GROUND / CELL.y)),
        )
    }

    /// The plate under a label of `letters` letters, `down` below the middle.
    pub fn plate(&self, letters: usize, down: f32, color: Color) -> (Sprite, Transform) {
        let middle = Picture::Plate.cell().min + Vec2::new(CELL.x / 2.0, GROUND) * DETAIL;
        (
            Sprite {
                image: self.0.clone(),
                color,
                rect: Some(Rect::from_center_size(middle, PLATE * DETAIL)),
                custom_size: Some(Vec2::new(9.0 + 7.0 * letters as f32, 14.0)),
                ..default()
            },
            Transform::from_xyz(0.0, -down, ABOVE),
        )
    }
}

/// The text that goes on a plate.
pub fn label(text: String, down: f32) -> (Text2d, TextFont, Transform) {
    (
        Text2d::new(text),
        TextFont::from_font_size(12.0),
        Transform::from_xyz(0.0, -down, ABOVE + 0.5),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use neowar_shared::config::GameConfig;

    #[test]
    fn every_picture_is_on_the_sheet() {
        let sheet = sheet();
        let drawn = |index: usize| {
            let (width, height) = ((CELL.x * DETAIL) as u32, (CELL.y * DETAIL) as u32);
            let (left, top) = (
                (index % COLUMNS) as u32 * width,
                (index / COLUMNS) as u32 * height,
            );
            (0..width).any(|x| {
                (0..height).any(|y| {
                    let color = sheet.get_color_at(left + x, top + y);
                    color.is_ok_and(|color| color.alpha() > 0.5)
                })
            })
        };
        let last = Picture::Plate as usize;
        for index in 0..=last {
            assert!(drawn(index), "nothing is drawn at {index}");
        }
        // One more in the script than here would put the rest out of step.
        assert!(
            !drawn(last + 1),
            "the sheet has more pictures than the list"
        );
    }

    #[test]
    fn a_unit_looks_like_its_name() {
        let config = GameConfig::default();
        for (branch, word, picture) in [
            (Branch::Army, "Mech", Picture::Mech),
            (Branch::Navy, "Submarine", Picture::Submarine),
            (Branch::Navy, "arrier", Picture::Carrier),
            (Branch::Air, "copter", Picture::Helicopter),
            (Branch::Air, "Stealth", Picture::Stealth),
        ] {
            for level in 1..=20 {
                let name = config.units.name(branch, level);
                if name.contains(word) {
                    assert_eq!(Picture::unit(branch, level), picture, "{name}");
                }
            }
        }
    }
}
