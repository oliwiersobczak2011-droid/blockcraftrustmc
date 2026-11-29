//! Window, camera, input and drawing (the Bevy side of the game).

// Release builds on Windows open without a console window (tests keep theirs).
#![cfg_attr(all(not(debug_assertions), not(test)), windows_subsystem = "windows")]

mod atlas;
mod hud;
mod icons;
mod inventory;
mod light;
mod menu;
mod mesh;
mod save;
mod settings;
mod textures;
mod world;

use bevy::{
    asset::RenderAssetUsages,
    core_pipeline::tonemapping::Tonemapping,
    ecs::query::Has,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    time::Real,
    window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode},
};
use light::Light;
use mesh::Style;
use save::Game;
use settings::Settings;
use std::{collections::HashMap, path::PathBuf};
use world::{Block, CHUNK, EYE_HEIGHT, Player, SIZE_X, SIZE_Z, World as VoxelWorld};

const AUTOSAVE_SECONDS: f32 = 60.0;
const WALK_SPEED: f32 = 4.5;
const SPRINT_SPEED: f32 = 7.5;
const MOUSE_SENSITIVITY: f32 = 0.0025;
const REACH: f32 = 6.0;

/// Which part of the game is on screen.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Default)]
enum Screen {
    #[default]
    MainMenu,
    Worlds,
    CreateWorld,
    Playing,
    Inventory,
    Paused,
    /// Settings opened from the main menu.
    Settings,
    /// Settings opened from the pause menu.
    PauseSettings,
}

/// The player's settings.
#[derive(Resource)]
struct Options(Settings);

fn settings_path() -> PathBuf {
    save::data_dir().join("settings.txt")
}

/// The world that is open right now.
#[derive(Resource)]
struct Session {
    name: String,
    path: PathBuf,
    game: Game,
    light: Light,
    unsaved_seconds: f32,
    /// Textures that failed to load, shown in the info panel.
    texture_problems: Vec<String>,
}

impl Session {
    fn new(name: String, path: PathBuf, game: Game) -> Self {
        let light = Light::compute(&game.world);
        Session {
            name,
            path,
            game,
            light,
            unsaved_seconds: 0.0,
            texture_problems: Vec::new(),
        }
    }

    fn save(&mut self) -> Result<(), String> {
        self.unsaved_seconds = 0.0;
        save::save(&self.path, &self.game).map_err(|e| format!("Could not save: {e}"))
    }
}

/// Marks the crosshair and info panel, which are hidden in the menus.
#[derive(Component)]
struct GameUi;

/// Marks the box behind the info text.
#[derive(Component)]
struct InfoPanel;

/// Marks the info text in the top left corner.
#[derive(Component)]
struct Hud;

#[derive(Resource)]
struct Chunks {
    material: Handle<StandardMaterial>,
    style: Style,
    entities: HashMap<(i32, i32), Entity>,
}

impl Chunks {
    /// Removes the whole drawn world.
    fn clear(&mut self, commands: &mut Commands) {
        for (_, entity) in self.entities.drain() {
            commands.entity(entity).despawn();
        }
    }
}

fn main() {
    // Bring worlds from the old location before the menu lists them.
    let notice = match save::old_saves_dir() {
        Some(old) => match save::import_saves(&old, &save::saves_dir()) {
            Ok(0) => String::new(),
            Ok(count) => format!("Copied {count} old world(s) into data/saves"),
            Err(error) => format!("Could not copy old worlds: {error}"),
        },
        None => String::new(),
    };

    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Blockcraft".into(),
                // No vsync: draw frames as fast as the computer can.
                present_mode: PresentMode::AutoNoVsync,
                ..default()
            }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::srgb(0.55, 0.75, 0.95)))
        .init_resource::<Screen>()
        .insert_resource(menu::Menu::with_message(notice))
        .insert_resource(Options(Settings::load(&settings_path())))
        .init_resource::<hud::Icons>()
        .add_systems(Startup, setup)
        // Menu systems come after gameplay, so a click on a menu button never
        // also breaks a block.
        .add_systems(
            Update,
            (
                (look, movement, edit_blocks, select_block, autosave)
                    .chain()
                    .run_if(playing),
                update_hud.run_if(resource_exists::<Session>),
                menu::keys,
                menu::typing,
                menu::clicks,
                menu::draw,
                apply_settings,
                menu::hover,
                hud::inventory_input.run_if(in_inventory),
                hud::draw_items,
                hud::follow_mouse,
            )
                .chain(),
        )
        .add_systems(Last, save_on_exit)
        .run();
}

fn playing(screen: Res<Screen>) -> bool {
    *screen == Screen::Playing
}

fn in_inventory(screen: Res<Screen>) -> bool {
    *screen == Screen::Inventory
}

fn setup(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
    options: Res<Options>,
) {
    commands.insert_resource(Chunks {
        // Replaced when a world is opened.
        material: materials.add(StandardMaterial::default()),
        style: Style {
            see_through: [false; Block::COUNT],
            shadows: options.0.shadows,
            night: options.0.night,
        },
        entities: HashMap::new(),
    });

    commands.spawn((
        Camera3d::default(),
        Projection::from(PerspectiveProjection {
            fov: 70f32.to_radians(),
            ..default()
        }),
        Tonemapping::None,
        Transform::default(),
    ));

    // Crosshair
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(50.0),
            top: Val::Percent(50.0),
            width: Val::Px(4.0),
            height: Val::Px(4.0),
            margin: UiRect {
                left: Val::Px(-2.0),
                top: Val::Px(-2.0),
                ..default()
            },
            ..default()
        },
        BackgroundColor(Color::WHITE),
        Visibility::Hidden,
        GameUi,
    ));

    // Info panel
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(8.0),
                top: Val::Px(8.0),
                padding: UiRect::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
            Visibility::Hidden,
            GameUi,
            InfoPanel,
        ))
        .with_child((
            Text::new(""),
            TextFont {
                font_size: 16.0,
                ..default()
            },
            TextColor(Color::WHITE),
            Hud,
        ));
}

/// Draws a loaded world and makes it the current one. Textures are read again
/// every time, so edited PNG files show up without restarting the game.
fn open_world(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    icons: &mut hud::Icons,
    chunks: &mut Chunks,
    mut session: Session,
) {
    chunks.clear(commands);
    let loaded = textures::load();
    for problem in &loaded.problems {
        warn!("{problem}");
    }
    session.texture_problems = loaded.problems;
    chunks.style.see_through = loaded.see_through;
    icons.0 = loaded
        .icons
        .into_iter()
        .map(|icon| images.add(icon))
        .collect();
    chunks.material = materials.add(StandardMaterial {
        base_color_texture: Some(images.add(loaded.atlas)),
        // Unlit: block shading is baked into the vertex colours.
        unlit: true,
        // Cutting out holes costs some speed, so only do it when needed.
        alpha_mode: if loaded.see_through.contains(&true) {
            AlphaMode::Mask(0.5)
        } else {
            AlphaMode::Opaque
        },
        ..default()
    });
    rebuild_world(
        commands,
        meshes,
        chunks,
        &session.game.world,
        &session.light,
    );
    commands.insert_resource(session);
}

/// Draws every chunk again.
fn rebuild_world(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    chunks: &mut Chunks,
    voxels: &VoxelWorld,
    light: &Light,
) {
    for cx in 0..SIZE_X / CHUNK {
        for cz in 0..SIZE_Z / CHUNK {
            rebuild_chunk(commands, meshes, chunks, voxels, light, cx, cz);
        }
    }
}

/// Puts the settings into effect and shows the crosshair and info panel only
/// while a world is visible.
fn apply_settings(
    screen: Res<Screen>,
    options: Res<Options>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut cameras: Query<&mut Projection, With<Camera3d>>,
    mut game_ui: Query<(&mut Visibility, Has<InfoPanel>), With<GameUi>>,
    mut sky: ResMut<ClearColor>,
) {
    if !screen.is_changed() && !options.is_changed() {
        return;
    }
    let settings = options.0;
    sky.0 = if settings.night {
        Color::srgb(0.02, 0.03, 0.08)
    } else {
        Color::srgb(0.55, 0.75, 0.95)
    };
    for mut window in &mut windows {
        let present_mode = if settings.vsync {
            PresentMode::AutoVsync
        } else {
            PresentMode::AutoNoVsync
        };
        let mode = if settings.fullscreen {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        } else {
            WindowMode::Windowed
        };
        if window.present_mode != present_mode {
            window.present_mode = present_mode;
        }
        if window.mode != mode {
            window.mode = mode;
        }
    }
    for mut projection in &mut cameras {
        if let Projection::Perspective(perspective) = &mut *projection {
            perspective.fov = (settings.fov as f32).to_radians();
        }
    }
    let in_world = matches!(
        *screen,
        Screen::Playing | Screen::Inventory | Screen::Paused | Screen::PauseSettings
    );
    for (mut visibility, info_panel) in &mut game_ui {
        *visibility = if in_world && (settings.info_panel || !info_panel) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

fn autosave(time: Res<Time>, mut session: ResMut<Session>) {
    session.unsaved_seconds += time.delta_secs();
    if session.unsaved_seconds >= AUTOSAVE_SECONDS {
        if let Err(message) = session.save() {
            error!("{message}");
        }
    }
}

/// Saves when the game closes, for example with the window's X button.
fn save_on_exit(mut exits: MessageReader<AppExit>, session: Option<ResMut<Session>>) {
    if exits.read().next().is_none() {
        return;
    }
    if let Some(mut session) = session {
        if let Err(message) = session.save() {
            error!("{message}");
        }
    }
}

/// Replaces the drawn mesh of one chunk.
fn rebuild_chunk(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    chunks: &mut Chunks,
    voxels: &VoxelWorld,
    light: &Light,
    cx: i32,
    cz: i32,
) {
    if let Some(old) = chunks.entities.remove(&(cx, cz)) {
        commands.entity(old).despawn();
    }
    let data = mesh::chunk_mesh(voxels, light, cx, cz, &chunks.style);
    if data.indices.is_empty() {
        return;
    }
    let shape = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, data.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, data.normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, data.colors)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, data.uvs)
    .with_inserted_indices(Indices::U32(data.indices));
    let entity = commands
        .spawn((
            Mesh3d(meshes.add(shape)),
            MeshMaterial3d(chunks.material.clone()),
            Transform::default(),
        ))
        .id();
    chunks.entities.insert((cx, cz), entity);
}

fn look(motion: Res<AccumulatedMouseMotion>, options: Res<Options>, mut session: ResMut<Session>) {
    let sensitivity = MOUSE_SENSITIVITY * options.0.mouse_speed as f32 / 100.0;
    let game = &mut session.game;
    game.yaw -= motion.delta.x * sensitivity;
    game.pitch = (game.pitch - motion.delta.y * sensitivity).clamp(-1.55, 1.55);
}

fn movement(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut session: ResMut<Session>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
) {
    let axis = |plus: KeyCode, minus: KeyCode| {
        f32::from(u8::from(keys.pressed(plus))) - f32::from(u8::from(keys.pressed(minus)))
    };
    let forward = axis(KeyCode::KeyW, KeyCode::KeyS);
    let right = axis(KeyCode::KeyD, KeyCode::KeyA);
    let speed = if keys.pressed(KeyCode::ShiftLeft) {
        SPRINT_SPEED
    } else {
        WALK_SPEED
    };
    let game = &mut session.game;
    let (sin, cos) = game.yaw.sin_cos();
    let walk = Vec2::new(-sin * forward + cos * right, -cos * forward - sin * right)
        .normalize_or_zero()
        * speed;

    if keys.just_pressed(KeyCode::KeyR) {
        game.player = Player::spawn(&game.world);
    }
    // Capping the time step stops the player tunnelling through blocks on lag.
    let dt = time.delta_secs().min(0.05);
    game.player.update(
        &game.world,
        walk.to_array(),
        keys.pressed(KeyCode::Space),
        dt,
    );

    camera.translation = Vec3::from_array(game.player.pos) + Vec3::Y * EYE_HEIGHT;
    camera.rotation = Quat::from_euler(EulerRot::YXZ, game.yaw, game.pitch, 0.0);
}

fn edit_blocks(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    camera: Single<&Transform, With<Camera3d>>,
    mut session: ResMut<Session>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut chunks: ResMut<Chunks>,
    options: Res<Options>,
) {
    let breaking = mouse.just_pressed(MouseButton::Left);
    let placing = mouse.just_pressed(MouseButton::Right);
    if !breaking && !placing {
        return;
    }
    let origin = camera.translation.to_array();
    let direction = camera.forward().to_array();
    let game = &mut session.game;
    let Some((hit, before)) = game.world.raycast(origin, direction, REACH) else {
        return;
    };
    let changed = if breaking {
        game.break_block(hit).map(|top| [hit[0], top, hit[2]])
    } else {
        before.filter(|&cell| game.place_block(cell, options.0.infinite_blocks))
    };
    let Some([x, _, z]) = changed else {
        return;
    };

    // Redraw the chunks around the block and wherever the light changed.
    let light = Light::compute(&session.game.world);
    let mut dirty = mesh::chunks_to_rebuild(x, z);
    for key in session.light.changed_chunks(&light) {
        if !dirty.contains(&key) {
            dirty.push(key);
        }
    }
    session.light = light;
    for (cx, cz) in dirty {
        rebuild_chunk(
            &mut commands,
            &mut meshes,
            &mut chunks,
            &session.game.world,
            &session.light,
            cx,
            cz,
        );
    }
}

/// Number keys and the mouse wheel choose the hotbar slot.
fn select_block(
    keys: Res<ButtonInput<KeyCode>>,
    scroll: Res<AccumulatedMouseScroll>,
    mut session: ResMut<Session>,
) {
    for (slot, key) in hud::NUMBER_KEYS.into_iter().enumerate() {
        if keys.just_pressed(key) {
            session.game.inventory.selected = slot;
        }
    }
    if scroll.delta.y != 0.0 {
        let step = if scroll.delta.y > 0.0 { -1 } else { 1 };
        session.game.inventory.scroll(step);
    }
}

/// Frames counted since the FPS number was last refreshed.
#[derive(Default)]
struct FpsCounter {
    seconds: f32,
    frames: u32,
    fps: f32,
}

fn update_hud(
    time: Res<Time<Real>>,
    session: Res<Session>,
    mut counter: Local<FpsCounter>,
    mut text: Single<&mut Text, With<Hud>>,
) {
    counter.seconds += time.delta_secs();
    counter.frames += 1;
    // Averaged over a quarter second so the number is readable.
    if counter.seconds >= 0.25 {
        counter.fps = counter.frames as f32 / counter.seconds;
        counter.seconds = 0.0;
        counter.frames = 0;
    }

    let game = &session.game;
    let [x, y, z] = game.player.pos;
    let [bx, by, bz] = game.player.pos.map(|v| v.floor() as i32);
    let mut info = format!(
        "FPS: {:.0}\nXYZ: {x:.2} / {y:.2} / {z:.2}\nBlock: {bx} {by} {bz}\nChunk: {} {}\nFacing: {}\nHolding: {}\nWorld: {} (seed {})",
        counter.fps,
        bx.div_euclid(CHUNK),
        bz.div_euclid(CHUNK),
        world::heading(game.yaw),
        game.inventory
            .selected_block()
            .map_or("nothing", Block::name),
        session.name,
        game.seed,
    );
    for problem in &session.texture_problems {
        info.push_str("\nTexture problem: ");
        info.push_str(problem);
    }
    // Only touch the text when it differs, to avoid needless redraw work.
    if text.0 != info {
        text.0 = info;
    }
}
