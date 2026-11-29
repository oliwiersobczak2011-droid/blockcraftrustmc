//! Draws the pigs and cows.

use crate::{
    Chunks, Session,
    mesh::{self, Style},
    mobs::{Mob, Species},
    to_mesh,
};
use bevy::prelude::*;
use std::collections::{HashMap, HashSet};

/// Marks one box of an animal.
#[derive(Component)]
pub struct CreaturePart;

/// Everything that decides the colour of an animal.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Shade {
    sky: u8,
    lamp: u8,
    hurt: bool,
    shadows: bool,
    night: bool,
}

#[derive(Resource, Default)]
pub struct Creatures {
    /// The texture atlas the materials were made with.
    atlas: Option<Handle<Image>>,
    meshes: HashMap<(Species, usize), Handle<Mesh>>,
    materials: HashMap<Shade, Handle<StandardMaterial>>,
    /// The entities of each animal on screen, by its number.
    shown: HashMap<u32, Vec<Entity>>,
}

/// How lit an animal is where it stands.
fn shade_of(session: &Session, style: &Style, mob: &Mob) -> Shade {
    let (_, height) = mob.species.size();
    let [x, y, z] = [mob.pos[0], mob.pos[1] + height * 0.6, mob.pos[2]].map(|v| v.floor() as i32);
    Shade {
        sky: session.light.sky(x, y, z),
        lamp: session.light.block(x, y, z),
        hurt: mob.hurt > 0.0,
        shadows: style.shadows,
        night: style.night,
    }
}

/// Where one part of an animal is, with its legs swinging.
fn part_transform(mob: &Mob, part: usize) -> Transform {
    let part = &mob.species.parts()[part];
    let turn = Quat::from_rotation_y(mob.yaw);
    let swing = mob.stride.sin() * 0.6 * mob.swing * part.swing;
    Transform {
        translation: Vec3::from_array(mob.pos) + turn * Vec3::from_array(part.pivot),
        rotation: turn * Quat::from_rotation_x(swing),
        ..default()
    }
}

/// Adds, moves and removes the animals on screen to match the open world.
pub fn draw(
    mut commands: Commands,
    mut creatures: ResMut<Creatures>,
    session: Option<Res<Session>>,
    chunks: Res<Chunks>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut parts: Query<(&mut Transform, &mut MeshMaterial3d<StandardMaterial>), With<CreaturePart>>,
) {
    let creatures = &mut *creatures;
    // Start over when the world is closed or another one is opened.
    let atlas = session.as_ref().and_then(|_| chunks.atlas.clone());
    if creatures.atlas != atlas {
        for (_, entities) in creatures.shown.drain() {
            for entity in entities {
                commands.entity(entity).despawn();
            }
        }
        creatures.materials.clear();
        creatures.atlas = atlas;
    }
    let (Some(session), Some(atlas)) = (session, creatures.atlas.clone()) else {
        return;
    };

    let mut alive = HashSet::new();
    for mob in &session.game.herd.mobs {
        alive.insert(mob.id);
        let shade = shade_of(&session, &chunks.style, mob);
        let material = creatures
            .materials
            .entry(shade)
            .or_insert_with(|| {
                let [mut r, mut g, mut b] =
                    mesh::light_color(shade.sky.into(), shade.lamp.into(), &chunks.style);
                if shade.hurt {
                    (r, g, b) = (r.max(0.6), g * 0.35, b * 0.35);
                }
                materials.add(StandardMaterial {
                    base_color: Color::srgb(r, g, b),
                    base_color_texture: Some(atlas.clone()),
                    unlit: true,
                    alpha_mode: AlphaMode::Mask(0.5),
                    ..default()
                })
            })
            .clone();

        if let Some(entities) = creatures.shown.get(&mob.id) {
            for (index, &entity) in entities.iter().enumerate() {
                if let Ok((mut transform, mut current)) = parts.get_mut(entity) {
                    *transform = part_transform(mob, index);
                    if current.0 != material {
                        current.0 = material.clone();
                    }
                }
            }
            continue;
        }
        let (skin, face) = mob.species.tiles();
        let mut entities = Vec::new();
        for (index, part) in mob.species.parts().iter().enumerate() {
            let shape = creatures
                .meshes
                .entry((mob.species, index))
                .or_insert_with(|| meshes.add(to_mesh(mesh::part_mesh(part, skin, face))))
                .clone();
            let entity = commands
                .spawn((
                    Mesh3d(shape),
                    MeshMaterial3d(material.clone()),
                    part_transform(mob, index),
                    CreaturePart,
                ))
                .id();
            entities.push(entity);
        }
        creatures.shown.insert(mob.id, entities);
    }

    // Take away the animals that are gone.
    creatures.shown.retain(|id, entities| {
        let stays = alive.contains(id);
        if !stays {
            for &entity in entities.iter() {
                commands.entity(entity).despawn();
            }
        }
        stays
    });
}
