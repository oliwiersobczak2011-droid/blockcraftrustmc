//! Window, camera, input and drawing (the Bevy side of the game).

// Release builds on Windows open without a console window (tests keep theirs).
#![cfg_attr(all(not(debug_assertions), not(test)), windows_subsystem = "windows")]

mod atlas;
mod audio;
mod chat;
mod chat_ui;
mod commands;
mod crafting;
mod creatures;
mod drops;
mod game;
mod hand;
mod hud;
mod icons;
mod inventory;
mod items;
mod light;
mod menu;
mod mesh;
mod mobs;
mod save;
mod settings;
mod sounds;
mod survival;
mod textures;
mod tools;
mod viewmodel;
mod water;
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
use chat::Chat;
use game::{Game, Input};
use inventory::Item;
use light::Light;
use mesh::{MeshData, Style};
use settings::Settings;
use std::{collections::HashMap, path::PathBuf};
use world::{Block, CHUNK, EYE_HEIGHT, Player, SIZE_X, SIZE_Z, World as VoxelWorld};

const AUTOSAVE_SECONDS: f32 = 60.0;
const WALK_SPEED: f32 = 4.5;
const SPRINT_SPEED: f32 = 7.5;
const MOUSE_SENSITIVITY: f32 = 0.0025;
/// A long frame is cut to this, so nothing tunnels through blocks on lag.
const LONGEST_STEP: f32 = 0.05;

/// Which part of the game is on screen.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Default)]
enum Screen {
    #[default]
    MainMenu,
    Worlds,
    CreateWorld,
    Playing,
    Inventory,
    /// Typing in the chat.
    Chat,
    Paused,
    /// Settings opened from the main menu.
    Settings,
    /// Settings opened from the pause menu.
    PauseSettings,
    /// The player ran out of health.
    Dead,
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
    /// Chat messages, which are not saved.
    chat: Chat,
    /// Files that failed to load, shown in the info panel.
    problems: Vec<String>,
}

impl Session {
    fn new(name: String, path: PathBuf, game: Game) -> Self {
        let light = Light::compute(&game.world);
        let mut chat = Chat::default();
        chat.show(
            "Press T to chat. /help lists the commands.",
            chat::Kind::Reply,
        );
        Session {
            name,
            path,
            game,
            light,
            unsaved_seconds: 0.0,
            chat,
            problems: Vec::new(),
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

/// Marks the colour laid over the view under water and after damage.
#[derive(Component)]
struct ScreenTint;

/// Marks the bar under the crosshair that shows breaking and eating.
#[derive(Component)]
struct ProgressBar;

/// Marks the growing part of that bar.
#[derive(Component)]
struct ProgressFill;

#[derive(Resource)]
struct Chunks {
    /// The texture atlas of the open world.
    atlas: Option<Handle<Image>>,
    material: Handle<StandardMaterial>,
    water_material: Handle<StandardMaterial>,
    style: Style,
    entities: HashMap<(i32, i32), Entity>,
    water: HashMap<(i32, i32), Entity>,
}

impl Chunks {
    /// Removes the whole drawn world.
    fn clear(&mut self, commands: &mut Commands) {
        for (_, entity) in self.entities.drain().chain(self.water.drain()) {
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
        .init_resource::<creatures::Creatures>()
        .init_resource::<items::DroppedItems>()
        .init_resource::<viewmodel::ViewModel>()
        .init_resource::<audio::Sounds>()
        .add_systems(Startup, (setup, audio::setup))
        // Menu systems come after gameplay, so a click on a menu button never
        // also breaks a block.
        .add_systems(
            Update,
            (
                (
                    look.run_if(playing),
                    movement.run_if(running),
                    interact.run_if(playing),
                    select_block.run_if(playing),
                    autosave.run_if(running),
                )
                    .chain(),
                update_hud.run_if(resource_exists::<Session>),
                menu::keys,
                chat_ui::typing,
                menu::typing,
                menu::clicks,
                menu::draw,
                apply_settings,
                menu::hover,
                hud::inventory_input.run_if(in_inventory),
                hud::draw_items,
                hud::follow_mouse,
                chat_ui::draw,
                overlays,
                creatures::draw,
                items::draw,
                viewmodel::draw,
                audio::reload,
                audio::play,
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

/// The world moves on while the inventory or the chat is open.
fn running(screen: Res<Screen>) -> bool {
    matches!(*screen, Screen::Playing | Screen::Inventory | Screen::Chat)
}

fn setup(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
    options: Res<Options>,
) {
    commands.insert_resource(Chunks {
        // Replaced when a world is opened.
        atlas: None,
        material: materials.add(StandardMaterial::default()),
        water_material: materials.add(StandardMaterial::default()),
        style: Style {
            see_through: [false; Block::COUNT],
            shadows: options.0.shadows,
            night: options.0.night,
        },
        entities: HashMap::new(),
        water: HashMap::new(),
    });

    // Colour over the view, behind all other screen items.
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        BackgroundColor(Color::NONE),
        Visibility::Hidden,
        GlobalZIndex(-1),
        ScreenTint,
    ));

    // Progress of breaking and eating
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                top: Val::Percent(50.0),
                width: Val::Px(80.0),
                height: Val::Px(8.0),
                margin: UiRect {
                    left: Val::Px(-40.0),
                    top: Val::Px(14.0),
                    ..default()
                },
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
            Visibility::Hidden,
            ProgressBar,
        ))
        .with_child((
            Node {
                width: Val::Percent(0.0),
                height: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(Color::WHITE),
            ProgressFill,
        ));

    commands.spawn((
        Camera3d::default(),
        Projection::from(PerspectiveProjection {
            fov: 70f32.to_radians(),
            // Very close, so the hand can be drawn just in front of the eyes.
            near: hand::NEAR,
            near_clip_plane: Vec4::new(0.0, 0.0, -1.0, -hand::NEAR),
            ..default()
        }),
        Tonemapping::None,
        Transform::default(),
        // The hand is a child of the camera.
        Visibility::default(),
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
    session.problems = loaded.problems;
    chunks.style.see_through = loaded.see_through;
    icons.0 = loaded
        .icons
        .into_iter()
        .map(|icon| images.add(icon))
        .collect();
    let atlas = images.add(loaded.atlas);
    chunks.atlas = Some(atlas.clone());
    chunks.water_material = materials.add(StandardMaterial {
        base_color_texture: Some(atlas.clone()),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        // The surface is also seen from below.
        cull_mode: None,
        ..default()
    });
    chunks.material = materials.add(StandardMaterial {
        base_color_texture: Some(atlas.clone()),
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
        Screen::Playing
            | Screen::Inventory
            | Screen::Chat
            | Screen::Paused
            | Screen::PauseSettings
            | Screen::Dead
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

/// Gives Bevy the triangles made by `mesh`.
fn to_mesh(data: MeshData) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, data.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, data.normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, data.colors)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, data.uvs)
    .with_inserted_indices(Indices::U32(data.indices))
}

/// Replaces the drawn meshes of one chunk: its blocks and its water.
fn rebuild_chunk(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    chunks: &mut Chunks,
    voxels: &VoxelWorld,
    light: &Light,
    cx: i32,
    cz: i32,
) {
    let key = (cx, cz);
    for old in [chunks.entities.remove(&key), chunks.water.remove(&key)] {
        if let Some(old) = old {
            commands.entity(old).despawn();
        }
    }
    let blocks = mesh::chunk_mesh(voxels, light, cx, cz, &chunks.style);
    if !blocks.indices.is_empty() {
        let entity = commands
            .spawn((
                Mesh3d(meshes.add(to_mesh(blocks))),
                MeshMaterial3d(chunks.material.clone()),
                Transform::default(),
            ))
            .id();
        chunks.entities.insert(key, entity);
    }
    let water = mesh::water_mesh(voxels, light, cx, cz, &chunks.style);
    if !water.indices.is_empty() {
        let entity = commands
            .spawn((
                Mesh3d(meshes.add(to_mesh(water))),
                MeshMaterial3d(chunks.water_material.clone()),
                Transform::from_translation(Vec3::from_array(mesh::water_center(cx, cz))),
            ))
            .id();
        chunks.water.insert(key, entity);
    }
}

/// Updates the light after blocks changed, and redraws what looks different.
fn redraw(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    chunks: &mut Chunks,
    session: &mut Session,
    cells: &[[i32; 3]],
) {
    if cells.is_empty() {
        return;
    }
    // The chunks around the changed blocks and wherever the light changed.
    let light = Light::compute(&session.game.world);
    let mut dirty = session.light.changed_chunks(&light);
    for &[x, _, z] in cells {
        for key in mesh::chunks_to_rebuild(x, z) {
            if !dirty.contains(&key) {
                dirty.push(key);
            }
        }
    }
    session.light = light;
    for (cx, cz) in dirty {
        rebuild_chunk(
            commands,
            meshes,
            chunks,
            &session.game.world,
            &session.light,
            cx,
            cz,
        );
    }
}

fn look(motion: Res<AccumulatedMouseMotion>, options: Res<Options>, mut session: ResMut<Session>) {
    let sensitivity = MOUSE_SENSITIVITY * options.0.mouse_speed as f32 / 100.0;
    let game = &mut session.game;
    game.yaw -= motion.delta.x * sensitivity;
    game.pitch = (game.pitch - motion.delta.y * sensitivity).clamp(-1.55, 1.55);
}

/// Moves the player, the animals and the water.
fn movement(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut screen: ResMut<Screen>,
    mut session: ResMut<Session>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut chunks: ResMut<Chunks>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
) {
    // With the inventory or chat open the keys do not move the player.
    let active = *screen == Screen::Playing;
    let held = |key: KeyCode| active && keys.pressed(key);
    let axis = |plus: KeyCode, minus: KeyCode| {
        f32::from(u8::from(held(plus))) - f32::from(u8::from(held(minus)))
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

    // Returning to the start would be cheating in survival.
    if active && keys.just_pressed(KeyCode::KeyR) && !game.survival() {
        game.player = Player::spawn(&game.world);
    }
    let dt = time.delta_secs().min(LONGEST_STEP);
    let flowed = game.step(walk.to_array(), held(KeyCode::Space), dt);

    camera.translation = Vec3::from_array(game.player.pos) + Vec3::Y * EYE_HEIGHT;
    camera.rotation = Quat::from_euler(EulerRot::YXZ, game.yaw, game.pitch, 0.0);
    if game.dead() {
        game.let_go();
        game.close_inventory();
        *screen = Screen::Dead;
    }
    redraw(
        &mut commands,
        &mut meshes,
        &mut chunks,
        &mut session,
        &flowed,
    );
}

/// The mouse buttons: attacking, breaking, eating, placing and opening a
/// crafting table.
fn interact(
    mut commands: Commands,
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut screen: ResMut<Screen>,
    camera: Single<&Transform, With<Camera3d>>,
    mut session: ResMut<Session>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut chunks: ResMut<Chunks>,
    options: Res<Options>,
) {
    let input = Input {
        break_pressed: mouse.just_pressed(MouseButton::Left),
        break_held: mouse.pressed(MouseButton::Left),
        use_pressed: mouse.just_pressed(MouseButton::Right),
        use_held: mouse.pressed(MouseButton::Right),
        sneak: keys.pressed(KeyCode::ShiftLeft),
        infinite_blocks: options.0.infinite_blocks,
    };
    let changed = session.game.act(
        input,
        camera.translation.to_array(),
        camera.forward().to_array(),
        time.delta_secs().min(LONGEST_STEP),
    );
    if session.game.inventory.bench {
        *screen = Screen::Inventory;
    }
    if let Some(cell) = changed {
        redraw(
            &mut commands,
            &mut meshes,
            &mut chunks,
            &mut session,
            &[cell],
        );
    }
}

/// Shows the progress bar and the blue or red colour over the view.
fn overlays(
    screen: Res<Screen>,
    session: Option<Res<Session>>,
    camera: Single<&Transform, With<Camera3d>>,
    mut tints: Query<
        (&mut Visibility, &mut BackgroundColor),
        (With<ScreenTint>, Without<ProgressBar>),
    >,
    mut bars: Query<&mut Visibility, (With<ProgressBar>, Without<ScreenTint>)>,
    mut fills: Query<&mut Node, With<ProgressFill>>,
) {
    let mut tint = None;
    let mut progress = None;
    if let Some(session) = session {
        let game = &session.game;
        let moving = matches!(*screen, Screen::Playing | Screen::Inventory | Screen::Chat);
        if game.vitals.flash > 0.0 && moving {
            tint = Some(Color::srgba(0.8, 0.0, 0.0, 0.3));
        } else if game.world.water_at(camera.translation.to_array()) {
            tint = Some(Color::srgba(0.03, 0.16, 0.45, 0.5));
        }
        if *screen == Screen::Playing {
            progress = game.progress();
        }
    }
    let shown = |on: bool| {
        if on {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    for (mut visibility, mut color) in &mut tints {
        let wanted = shown(tint.is_some());
        if *visibility != wanted {
            *visibility = wanted;
        }
        if let Some(tint) = tint {
            if color.0 != tint {
                color.0 = tint;
            }
        }
    }
    for mut visibility in &mut bars {
        let wanted = shown(progress.is_some());
        if *visibility != wanted {
            *visibility = wanted;
        }
    }
    if let Some(done) = progress {
        for mut node in &mut fills {
            node.width = Val::Percent(done.clamp(0.0, 1.0) * 100.0);
        }
    }
}

/// Number keys and the mouse wheel choose the hotbar slot. Q drops the held
/// item, with Ctrl the whole stack.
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
    if keys.just_pressed(KeyCode::KeyQ) {
        let all = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
        session.game.throw_selected(all);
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
        "FPS: {:.0}\nXYZ: {x:.2} / {y:.2} / {z:.2}\nBlock: {bx} {by} {bz}\nChunk: {} {}\nFacing: {}\nHolding: {}\nWorld: {} (seed {})\nMode: {:?}",
        counter.fps,
        bx.div_euclid(CHUNK),
        bz.div_euclid(CHUNK),
        world::heading(game.yaw),
        game.inventory.selected_item().map_or("nothing", Item::name),
        session.name,
        game.seed,
        game.mode,
    );
    for problem in &session.problems {
        info.push_str("\nFile problem: ");
        info.push_str(problem);
    }
    // Only touch the text when it differs, to avoid needless redraw work.
    if text.0 != info {
        text.0 = info;
    }
}
