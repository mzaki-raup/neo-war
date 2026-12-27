//! The pictures of units, buildings and the world map: three sheets, drawn
//! by `scripts/draw-art.py` and built into the program. The sheets are alike
//! but for what moves, and are shown one after the other. A fourth, small one
//! is for the windows.

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::*;
use bevy::sprite::Anchor;
use bevy_egui::{EguiContexts, EguiTextureHandle, egui};
use neowar_shared::config::{Branch, BuildingKind, NodeKind};

const SHEETS: [&[u8]; 3] = [
    include_bytes!("../../../assets/atlas-0.png"),
    include_bytes!("../../../assets/atlas-1.png"),
    include_bytes!("../../../assets/atlas-2.png"),
];
/// The pictures up to the islands, trimmed, in rows of [`COLUMNS`].
const ICONS: &[u8] = include_bytes!("../../../assets/icons.png");
/// How large a picture stands in a line of text.
pub const ICON: f32 = 24.0;
// The numbers `draw-art.py` draws with: a picture's size at normal zoom, how
// far below its top it touches the ground, pictures in a row, and pixels of
// the sheet to one of the game.
const CELL: Vec2 = Vec2::new(132.0, 116.0);
const GROUND: f32 = 82.0;
const COLUMNS: usize = 7;
const DETAIL: f32 = 2.0;
/// Units come first on a sheet, in half cells: two rows of them seen from the
/// front, then two from behind.
const UNITS: usize = Picture::Hq as usize;
/// How long a rotor, and how long a flag or a wave, stays as it is, in seconds.
const ROTOR_SECONDS: f64 = 0.07;
const FLAG_SECONDS: f64 = 0.35;
/// The size of the plate in the middle of its cell.
const PLATE: Vec2 = Vec2::new(28.0, 16.0);
/// How far a number is drawn above its picture: above every other picture
/// too, or a unit would hide the level of the one behind it.
const ABOVE: f32 = 60.0;

/// The pictures of a sheet, in its order. On a sprite: what it shows, so that
/// [`animate`] keeps it moving.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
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
    /// Where units merged.
    Flash,
    /// Where a camp fell.
    Smoke,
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

    /// Where it is on the sheet for the windows, from 0 to 1.
    fn icon_cell(self) -> egui::Rect {
        let index = self as usize;
        let rows = (Self::OtherIsland as usize + 1).div_ceil(COLUMNS);
        let share = egui::vec2(1.0 / COLUMNS as f32, 1.0 / rows as f32);
        let corner = egui::vec2((index % COLUMNS) as f32, (index / COLUMNS) as f32);
        egui::Rect::from_min_size((corner * share).to_pos2(), share)
    }

    /// The picture for a window, `size` wide and high.
    pub fn icon(self, ui: &egui::Ui, size: f32) -> egui::Image<'static> {
        let texture: Option<egui::TextureId> = ui.data(|data| data.get_temp(icons_id()));
        let size = egui::Vec2::splat(size);
        egui::Image::new((texture.unwrap_or_default(), size))
            .fit_to_exact_size(size)
            .uv(self.icon_cell())
    }

    /// Its size on the screen at normal zoom.
    fn size(self) -> Vec2 {
        match (self as usize) < UNITS {
            true => CELL / 2.0,
            false => CELL,
        }
    }

    /// Where it is on a sheet, in pixels of the sheet. Only units have a
    /// picture from behind.
    fn cell(self, behind: bool) -> Rect {
        let (size, index) = (self.size() * DETAIL, self as usize);
        let (column, row) = match index.checked_sub(UNITS) {
            None => (
                index % (COLUMNS * 2),
                index / (COLUMNS * 2) + if behind { 2 } else { 0 },
            ),
            Some(index) => (index % COLUMNS, index / COLUMNS + 2),
        };
        let corner = Vec2::new(column as f32, row as f32) * size;
        Rect::from_corners(corner, corner + size)
    }

    /// Turns the picture of a unit the way it moves on the screen. Front and
    /// back are drawn looking right and left; mirrored, they look the other
    /// way, which makes the four directions of the grid.
    pub fn face(self, sprite: &mut Sprite, toward: Vec2) {
        let behind = toward.y > 0.0;
        sprite.rect = Some(self.cell(behind));
        sprite.flip_x = (toward.x < 0.0) != behind && toward.x != 0.0;
    }

    /// Which sheet shows it at this moment.
    fn frame(self, seconds: f64) -> usize {
        let each = match self {
            Self::Drone | Self::Helicopter | Self::Propeller => ROTOR_SECONDS,
            _ => FLAG_SECONDS,
        };
        (seconds / each) as usize % SHEETS.len()
    }
}

#[derive(Resource)]
pub struct Art {
    sheets: [Handle<Image>; SHEETS.len()],
    icons: Handle<Image>,
}

fn sheet(png: &[u8]) -> Image {
    Image::from_buffer(
        png,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::linear(),
        RenderAssetUsages::default(),
    )
    .expect("a built-in sheet is a PNG")
}

impl FromWorld for Art {
    fn from_world(world: &mut World) -> Self {
        let mut images = world.resource_mut::<Assets<Image>>();
        Self {
            sheets: SHEETS.map(|png| images.add(sheet(png))),
            icons: images.add(sheet(ICONS)),
        }
    }
}

fn icons_id() -> egui::Id {
    egui::Id::new("icons")
}

/// Hands the small sheet to the windows, where [`Picture::icon`] finds it.
pub fn share_icons(art: Res<Art>, mut contexts: EguiContexts) -> Result {
    let icons = contexts.add_image(EguiTextureHandle::Strong(art.icons.clone()));
    contexts
        .ctx_mut()?
        .data_mut(|data| data.insert_temp(icons_id(), icons));
    Ok(())
}

/// A line of a window: a picture and what it is. It is never broken in two.
pub fn named(
    ui: &mut egui::Ui,
    picture: Picture,
    text: impl Into<egui::RichText>,
) -> egui::Response {
    let line = egui::AtomLayout::new((picture.icon(ui, ICON), text.into()));
    ui.add(line.wrap_mode(egui::TextWrapMode::Extend))
}

/// Every frame: shows each picture as it is at this moment.
pub fn animate(art: Res<Art>, time: Res<Time<Real>>, mut sprites: Query<(&Picture, &mut Sprite)>) {
    for (picture, mut sprite) in &mut sprites {
        let sheet = &art.sheets[picture.frame(time.elapsed_secs_f64())];
        if sprite.image != *sheet {
            sprite.image = sheet.clone();
        }
    }
}

impl Art {
    /// A picture whose footprint has its middle where the sprite is put.
    pub fn sprite(&self, picture: Picture, tint: Color) -> (Sprite, Anchor, Picture) {
        (
            Sprite {
                image: self.sheets[0].clone(),
                color: tint,
                rect: Some(picture.cell(false)),
                custom_size: Some(picture.size()),
                ..default()
            },
            Anchor(Vec2::new(0.0, 0.5 - GROUND / CELL.y)),
            picture,
        )
    }

    /// The plate under a label of `letters` letters, `down` below the middle.
    pub fn plate(&self, letters: usize, down: f32, color: Color) -> (Sprite, Transform) {
        let middle = Picture::Plate.cell(false).min + Vec2::new(CELL.x / 2.0, GROUND) * DETAIL;
        (
            Sprite {
                image: self.sheets[0].clone(),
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
    fn every_picture_is_on_every_sheet() {
        for png in SHEETS {
            let sheet = sheet(png);
            let drawn = |cell: Rect| {
                (cell.min.x as u32..cell.max.x as u32).any(|x| {
                    (cell.min.y as u32..cell.max.y as u32).any(|y| {
                        let color = sheet.get_color_at(x, y);
                        color.is_ok_and(|color| color.alpha() > 0.5)
                    })
                })
            };
            let config = GameConfig::default();
            for branch in Branch::ALL {
                for level in 1..=config.units.max_level {
                    let unit = Picture::unit(branch, level);
                    assert!(
                        drawn(unit.cell(false)) && drawn(unit.cell(true)),
                        "{unit:?}"
                    );
                }
            }
            for kind in BuildingKind::ALL {
                assert!(drawn(Picture::building(kind).cell(false)), "{kind:?}");
            }
            let last = Picture::Smoke.cell(false);
            assert!(drawn(last));
            // One more in the script than here would put the rest out of step.
            let next = Vec2::new(last.width(), 0.0);
            let after = Rect::from_corners(last.min + next, last.max + next);
            assert!(!drawn(after), "a sheet has more pictures than the list");
        }
    }

    #[test]
    fn every_window_picture_is_on_the_small_sheet() {
        let sheet = sheet(ICONS);
        let size = sheet.size_f32();
        let drawn = |index: usize| {
            let rows = size.y as usize / 64;
            assert_eq!(size.x as usize, COLUMNS * 64);
            assert_eq!(rows, (Picture::OtherIsland as usize + 1).div_ceil(COLUMNS));
            let (left, top) = (index % COLUMNS * 64, index / COLUMNS * 64);
            (left..left + 64).any(|x| {
                (top..top + 64).any(|y| {
                    let color = sheet.get_color_at(x as u32, y as u32);
                    color.is_ok_and(|color| color.alpha() > 0.5)
                })
            })
        };
        let last = Picture::OtherIsland as usize;
        assert!((0..=last).all(drawn));
        assert!(!drawn(last + 1), "the small sheet has more than the list");
        let cell = Picture::OtherIsland.icon_cell();
        assert_eq!((cell.min.x * size.x).round() as usize, last % COLUMNS * 64);
        assert_eq!((cell.max.y * size.y).round(), size.y);
    }

    #[test]
    fn a_unit_faces_the_way_it_moves() {
        // The four directions of the grid, as they are on the screen.
        for (toward, behind, mirrored) in [
            (Vec2::new(2.0, -1.0), false, false),
            (Vec2::new(-2.0, -1.0), false, true),
            (Vec2::new(-2.0, 1.0), true, false),
            (Vec2::new(2.0, 1.0), true, true),
            // Standing still.
            (Vec2::ZERO, false, false),
        ] {
            let mut sprite = Sprite::default();
            Picture::Tank.face(&mut sprite, toward);
            assert_eq!(sprite.rect, Some(Picture::Tank.cell(behind)), "{toward}");
            assert_eq!(sprite.flip_x, mirrored, "{toward}");
        }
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
