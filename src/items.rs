//! Draws the items lying on the ground (the Bevy side of `drops`).

use crate::{
    Chunks, Session, hud,
    inventory::Item,
    mesh::{self, Style},
    to_mesh,
    world::Block,
};
use bevy::prelude::*;
use std::collections::{HashMap, HashSet};

const CUBE: f32 = 0.25;
const PICTURE: f32 = 0.4;

/// Marks a dropped item on screen.
#[derive(Component)]
pub struct DroppedItem;

/// Everything that decides the material of an item.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Look {
    /// The item's picture, or none for a block drawn with the world textures.
    picture: Option<usize>,
    sky: u8,
    lamp: u8,
    shadows: bool,
    night: bool,
}

#[derive(Resource, Default)]
pub struct DroppedItems {
    /// The texture atlas the materials were made with.
    atlas: Option<Handle<Image>>,
    meshes: HashMap<Option<Block>, Handle<Mesh>>,
    materials: HashMap<Look, Handle<StandardMaterial>>,
    /// The entity of each item on screen, by its number.
    shown: HashMap<u32, Entity>,
}

/// The block an item looks like. Other items, and torches, are flat pictures.
fn cube(item: Item) -> Option<Block> {
    match item {
        Item::Block(block) if block != Block::Torch => Some(block),
        _ => None,
    }
}

fn look(session: &Session, style: &Style, item: Item, pos: [f32; 3]) -> Look {
    let [x, y, z] = [pos[0], pos[1] + 0.3, pos[2]].map(|v| v.floor() as i32);
    Look {
        picture: cube(item).is_none().then(|| item.icon()),
        sky: session.light.sky(x, y, z),
        lamp: session.light.block(x, y, z),
        shadows: style.shadows,
        night: style.night,
    }
}

/// Adds, moves and removes the items on screen to match the open world.
pub fn draw(
    mut commands: Commands,
    mut items: ResMut<DroppedItems>,
    session: Option<Res<Session>>,
    chunks: Res<Chunks>,
    icons: Res<hud::Icons>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut shown: Query<(&mut Transform, &mut MeshMaterial3d<StandardMaterial>), With<DroppedItem>>,
) {
    let items = &mut *items;
    // Start over when the world is closed or another one is opened.
    let atlas = session.as_ref().and_then(|_| chunks.atlas.clone());
    if items.atlas != atlas {
        for (_, entity) in items.shown.drain() {
            commands.entity(entity).despawn();
        }
        items.materials.clear();
        items.atlas = atlas;
    }
    let (Some(session), Some(atlas)) = (session, items.atlas.clone()) else {
        return;
    };

    let mut present = HashSet::new();
    for loose in &session.game.drops.list {
        present.insert(loose.id);
        let item = loose.stack.item;
        let look = look(&session, &chunks.style, item, loose.pos);
        let material = items
            .materials
            .entry(look)
            .or_insert_with(|| {
                let [r, g, b] = mesh::light_color(look.sky.into(), look.lamp.into(), &chunks.style);
                let texture = match look.picture {
                    Some(index) => icons.0.get(index).cloned(),
                    None => Some(atlas.clone()),
                };
                materials.add(StandardMaterial {
                    base_color: Color::srgb(r, g, b),
                    base_color_texture: texture,
                    unlit: true,
                    alpha_mode: AlphaMode::Mask(0.5),
                    // Pictures are seen from both sides.
                    cull_mode: None,
                    ..default()
                })
            })
            .clone();

        // It turns and bobs a little.
        let size = if cube(item).is_some() { CUBE } else { PICTURE };
        let height = size / 2.0 + 0.08 + (loose.age * 2.5).sin() * 0.06;
        let place = Transform {
            translation: Vec3::from_array(loose.pos) + Vec3::Y * height,
            rotation: Quat::from_rotation_y(loose.age * 1.5),
            ..default()
        };

        if let Some(&entity) = items.shown.get(&loose.id) {
            if let Ok((mut transform, mut current)) = shown.get_mut(entity) {
                *transform = place;
                if current.0 != material {
                    current.0 = material;
                }
            }
            continue;
        }
        let shape = items
            .meshes
            .entry(cube(item))
            .or_insert_with(|| {
                let data = match cube(item) {
                    Some(block) => mesh::block_mesh(block, CUBE),
                    None => mesh::flat_mesh(PICTURE),
                };
                meshes.add(to_mesh(data))
            })
            .clone();
        let entity = commands
            .spawn((Mesh3d(shape), MeshMaterial3d(material), place, DroppedItem))
            .id();
        items.shown.insert(loose.id, entity);
    }

    // Take away the items that are gone.
    items.shown.retain(|id, &mut entity| {
        let stays = present.contains(id);
        if !stays {
            commands.entity(entity).despawn();
        }
        stays
    });
}
