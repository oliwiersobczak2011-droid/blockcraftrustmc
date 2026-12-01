//! Draws the arm and the held item on the right side of the screen (the Bevy
//! side of `hand`).

use crate::{
    Chunks, LONGEST_STEP, Options, Screen, Session,
    hand::{self, Hand, Pose, Shape},
    hud,
    icons::ICON,
    inventory::Item,
    mesh::{self, Style},
    to_mesh,
    world::EYE_HEIGHT,
};
use bevy::{ecs::hierarchy::ChildOf, prelude::*};

/// Marks the entity that sits in the camera and shrinks the view.
#[derive(Component)]
pub struct HandRoot;

/// Marks the arm or item inside it.
#[derive(Component)]
pub struct HandModel;

/// How lit the player is.
#[derive(Clone, Copy, PartialEq)]
struct Shade {
    sky: u8,
    lamp: u8,
    shadows: bool,
    night: bool,
}

/// The model on screen.
struct Model {
    entity: Entity,
    /// The number of the item it was made for.
    item: Option<u8>,
    shade: Shade,
    texture: Handle<Image>,
}

#[derive(Resource, Default)]
pub struct ViewModel {
    hand: Hand,
    /// The texture atlas of the open world.
    atlas: Option<Handle<Image>>,
    root: Option<Entity>,
    model: Option<Model>,
}

fn place(pose: Pose) -> Transform {
    let turn = |[yaw, pitch, roll]: [f32; 3]| Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll);
    Transform {
        translation: Vec3::from_array(pose.position),
        rotation: turn(pose.swing) * turn(pose.rest),
        scale: Vec3::splat(pose.size),
    }
}

fn paint(shade: Shade, texture: Handle<Image>, style: &Style) -> StandardMaterial {
    let [r, g, b] = mesh::light_color(shade.sky.into(), shade.lamp.into(), style);
    StandardMaterial {
        base_color: Color::srgb(r, g, b),
        base_color_texture: Some(texture),
        unlit: true,
        alpha_mode: AlphaMode::Mask(0.5),
        // Pictures are seen from both sides.
        cull_mode: None,
        ..default()
    }
}

/// Keeps the hand in front of the camera showing the selected item.
pub fn draw(
    mut commands: Commands,
    time: Res<Time>,
    screen: Res<Screen>,
    options: Res<Options>,
    session: Option<ResMut<Session>>,
    chunks: Res<Chunks>,
    icons: Res<hud::Icons>,
    images: Res<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut view: ResMut<ViewModel>,
    camera: Single<Entity, With<Camera3d>>,
    mut roots: Query<(&mut Transform, &mut Visibility), (With<HandRoot>, Without<HandModel>)>,
    mut models: Query<
        (&mut Transform, &mut MeshMaterial3d<StandardMaterial>),
        (With<HandModel>, Without<HandRoot>),
    >,
) {
    let view = &mut *view;
    // Start over when the world is closed or another one is opened.
    let atlas = session.as_ref().and_then(|_| chunks.atlas.clone());
    if view.atlas != atlas {
        // The model goes with its parent.
        if let Some(root) = view.root.take() {
            commands.entity(root).despawn();
        }
        view.model = None;
        view.hand = Hand::default();
        view.atlas = atlas;
    }
    let (Some(mut session), Some(atlas)) = (session, view.atlas.clone()) else {
        return;
    };

    let scale = Vec3::from_array(hand::view_scale(options.0.fov as f32));
    let shown = if matches!(
        *screen,
        Screen::Playing | Screen::Inventory | Screen::Chat | Screen::Paused | Screen::PauseSettings
    ) {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let root = match view.root {
        Some(root) => {
            if let Ok((mut transform, mut visibility)) = roots.get_mut(root) {
                if transform.scale != scale {
                    transform.scale = scale;
                }
                if *visibility != shown {
                    *visibility = shown;
                }
            }
            root
        }
        None => {
            let root = commands
                .spawn((
                    Transform::from_scale(scale),
                    shown,
                    ChildOf(*camera),
                    HandRoot,
                ))
                .id();
            view.root = Some(root);
            root
        }
    };

    // The hand stands still while the game is paused.
    if matches!(*screen, Screen::Playing | Screen::Inventory | Screen::Chat) {
        let swing = session.game.take_swing();
        let eating = session.game.eating();
        view.hand.update(
            session.game.inventory.selected_item(),
            swing,
            session.game.pace(),
            eating.filter(|_| *screen == Screen::Playing),
            time.delta_secs().min(LONGEST_STEP),
        );
    }

    let feet = session.game.player.pos;
    let [x, y, z] = [feet[0], feet[1] + EYE_HEIGHT, feet[2]].map(|v| v.floor() as i32);
    let shade = Shade {
        sky: session.light.sky(x, y, z),
        lamp: session.light.block(x, y, z),
        shadows: chunks.style.shadows,
        night: chunks.style.night,
    };
    let item = view.hand.item();
    let key = item.map(Item::id);
    let pose = view.hand.pose();

    // Move the model that is there, if it still shows the right item.
    if let Some(model) = &mut view.model {
        if model.item == key {
            if let Ok((mut transform, mut material)) = models.get_mut(model.entity) {
                *transform = place(pose);
                if model.shade != shade {
                    model.shade = shade;
                    let new = paint(shade, model.texture.clone(), &chunks.style);
                    material.0 = materials.add(new);
                }
            }
            return;
        }
        commands.entity(model.entity).despawn();
        view.model = None;
    }

    let (data, texture) = match hand::shape(item) {
        Shape::Arm => (mesh::arm_mesh(), atlas),
        Shape::Cube(block) => (mesh::block_mesh(block, 1.0), atlas),
        Shape::Sprite(item) => {
            let Some(icon) = icons.0.get(item.icon()) else {
                return;
            };
            let Some(pixels) = images.get(icon).and_then(|image| image.data.as_deref()) else {
                return;
            };
            (mesh::sprite_mesh(pixels, ICON), icon.clone())
        }
    };
    let material = materials.add(paint(shade, texture.clone(), &chunks.style));
    let entity = commands
        .spawn((
            Mesh3d(meshes.add(to_mesh(data))),
            MeshMaterial3d(material),
            place(pose),
            ChildOf(root),
            HandModel,
        ))
        .id();
    view.model = Some(Model {
        entity,
        item: key,
        shade,
        texture,
    });
}
