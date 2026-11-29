//! Main menu, world list, new world screen and pause menu.

use crate::{
    Chunks, Options, Screen, Session, audio, hud, open_world, rebuild_world, save,
    settings::{Change, Settings},
    settings_path,
    sounds::Sound,
    world::{FLAT_HEIGHTS, Terrain, WorldOptions},
};
use bevy::{
    ecs::hierarchy::ChildSpawnerCommands,
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
    },
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

const WORLDS_PER_PAGE: usize = 5;
const BUTTON: Color = Color::srgb(0.24, 0.26, 0.30);
const BUTTON_HOVER: Color = Color::srgb(0.36, 0.42, 0.52);

#[derive(Resource, Default)]
pub struct Menu {
    worlds: Vec<String>,
    page: usize,
    /// World whose Delete button was pressed once.
    delete_pending: Option<String>,
    name: String,
    seed: String,
    typing_seed: bool,
    /// Choices on the new world screen.
    options: WorldOptions,
    message: String,
    save_failed: bool,
}

impl Menu {
    /// The menu at startup, with a line of text under the title.
    pub fn with_message(message: String) -> Self {
        Menu {
            message,
            ..default()
        }
    }
}

/// Marks the root of the menu on screen.
#[derive(Component)]
pub struct MenuRoot;

/// What a button does.
#[derive(Component, Clone)]
pub enum Action {
    MainMenu,
    Worlds,
    Quit,
    NewWorld,
    Play(String),
    Delete(String),
    PreviousPage,
    NextPage,
    TypeName,
    TypeSeed,
    NextTerrain,
    NextSurface,
    NextTrees,
    NextMode,
    ToggleWater,
    Respawn,
    FlatHeight(i32),
    Create,
    Resume,
    SaveAndMenu,
    SaveAndQuit,
    LeaveWithoutSaving,
    OpenSettings,
    CloseSettings,
    Change(Change),
}

fn show_worlds(menu: &mut Menu, screen: &mut Screen) {
    menu.worlds = save::list(&save::saves_dir());
    let last_page = menu.worlds.len().saturating_sub(1) / WORLDS_PER_PAGE;
    menu.page = menu.page.min(last_page);
    menu.delete_pending = None;
    *screen = Screen::Worlds;
}

/// Saves and shows the pause menu.
fn pause(session: &mut Session, menu: &mut Menu, screen: &mut Screen) {
    session.game.let_go();
    let result = session.save();
    menu.save_failed = result.is_err();
    menu.message = match result {
        Ok(()) => "World saved".into(),
        Err(error) => error,
    };
    *screen = Screen::Paused;
}

/// Escape and inventory keys, and pausing when the window loses focus.
pub fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut screen: ResMut<Screen>,
    mut menu: ResMut<Menu>,
    session: Option<ResMut<Session>>,
) {
    let escape = keys.just_pressed(KeyCode::Escape);
    let inventory = keys.just_pressed(KeyCode::KeyE);
    let current = *screen;
    match current {
        Screen::Playing if escape || !window.focused => {
            if let Some(mut session) = session {
                pause(&mut session, &mut menu, &mut screen);
            }
        }
        Screen::Playing if inventory => {
            if let Some(mut session) = session {
                session.game.let_go();
                *screen = Screen::Inventory;
            }
        }
        Screen::Chat if !window.focused => {
            if let Some(mut session) = session {
                pause(&mut session, &mut menu, &mut screen);
            }
        }
        Screen::Inventory if escape || inventory || !window.focused => {
            if let Some(mut session) = session {
                session.game.close_inventory();
                if window.focused {
                    *screen = Screen::Playing;
                } else {
                    pause(&mut session, &mut menu, &mut screen);
                }
            }
        }
        Screen::Paused if escape => *screen = Screen::Playing,
        Screen::Settings if escape => {
            menu.message.clear();
            *screen = Screen::MainMenu;
        }
        Screen::PauseSettings if escape => {
            menu.message.clear();
            *screen = Screen::Paused;
        }
        Screen::Worlds if escape => *screen = Screen::MainMenu,
        Screen::CreateWorld if escape => {
            menu.message.clear();
            show_worlds(&mut menu, &mut screen);
        }
        _ => {}
    }
}

/// Typing into the name and seed boxes.
pub fn typing(
    mut events: MessageReader<KeyboardInput>,
    screen: Res<Screen>,
    mut menu: ResMut<Menu>,
) {
    for event in events.read() {
        if *screen != Screen::CreateWorld || event.state != ButtonState::Pressed {
            continue;
        }
        match &event.logical_key {
            Key::Tab => menu.typing_seed = !menu.typing_seed,
            Key::Backspace => {
                field(&mut menu).pop();
            }
            Key::Space => push_text(field(&mut menu), " "),
            Key::Character(text) => push_text(field(&mut menu), text),
            _ => {}
        }
    }
}

fn field(menu: &mut Menu) -> &mut String {
    if menu.typing_seed {
        &mut menu.seed
    } else {
        &mut menu.name
    }
}

fn push_text(field: &mut String, text: &str) {
    for c in text.chars().filter(|&c| save::allowed_char(c)) {
        if field.len() < save::MAX_NAME {
            field.push(c);
        }
    }
}

/// Runs the action of a clicked button.
pub fn clicks(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Query<(&Interaction, &Action), Changed<Interaction>>,
    mut screen: ResMut<Screen>,
    mut menu: ResMut<Menu>,
    mut session: Option<ResMut<Session>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut chunks: ResMut<Chunks>,
    mut options: ResMut<Options>,
    mut icons: ResMut<hud::Icons>,
    mut sounds: ResMut<audio::Sounds>,
    mut exit: MessageWriter<AppExit>,
) {
    let clicked = buttons
        .iter()
        .find(|(interaction, _)| **interaction == Interaction::Pressed)
        .map(|(_, action)| action.clone());
    if clicked.is_some() {
        sounds.play(Sound::Click, 0.6);
    }
    // Enter works like the Create button.
    let enter = *screen == Screen::CreateWorld && keys.just_pressed(KeyCode::Enter);
    let Some(action) = clicked.or_else(|| enter.then_some(Action::Create)) else {
        return;
    };

    // The world to open, if this action opens one.
    let mut open = None;
    match action {
        Action::MainMenu => {
            menu.message.clear();
            *screen = Screen::MainMenu;
        }
        Action::Worlds => {
            menu.message.clear();
            show_worlds(&mut menu, &mut screen);
        }
        Action::Quit => {
            exit.write(AppExit::Success);
        }
        Action::NewWorld => {
            menu.name.clear();
            menu.seed.clear();
            menu.message.clear();
            menu.typing_seed = false;
            menu.options = WorldOptions::default();
            *screen = Screen::CreateWorld;
        }
        Action::Play(name) => open = Some(name),
        Action::Delete(name) => {
            // The first click asks, the second one deletes.
            if menu.delete_pending.as_ref() == Some(&name) {
                menu.message = match save::delete(&save::saves_dir(), &name) {
                    Ok(()) => format!("Deleted {name}"),
                    Err(error) => format!("Could not delete: {error}"),
                };
                show_worlds(&mut menu, &mut screen);
            } else {
                menu.delete_pending = Some(name);
            }
        }
        Action::PreviousPage => {
            menu.page = menu.page.saturating_sub(1);
            menu.delete_pending = None;
        }
        Action::NextPage => {
            menu.page += 1;
            menu.delete_pending = None;
        }
        Action::TypeName => menu.typing_seed = false,
        Action::TypeSeed => menu.typing_seed = true,
        Action::NextTerrain => menu.options.terrain = menu.options.terrain.next(),
        Action::NextSurface => menu.options.surface = menu.options.surface.next(),
        Action::NextTrees => menu.options.trees = menu.options.trees.next(),
        Action::NextMode => menu.options.mode = menu.options.mode.next(),
        Action::ToggleWater => menu.options.water = !menu.options.water,
        Action::Respawn => {
            if let Some(session) = session.as_mut() {
                session.game.respawn();
                menu.message.clear();
                *screen = Screen::Playing;
            }
        }
        Action::FlatHeight(step) => {
            let height = menu.options.flat_height + step;
            menu.options.flat_height = height.clamp(FLAT_HEIGHTS.0, FLAT_HEIGHTS.1);
        }
        Action::Create => {
            let made = save::create(&save::saves_dir(), &menu.name, &menu.seed, menu.options);
            match made {
                Ok(name) => open = Some(name),
                Err(error) => menu.message = error,
            }
        }
        Action::Resume => *screen = Screen::Playing,
        Action::OpenSettings => {
            menu.message.clear();
            *screen = if *screen == Screen::Paused {
                Screen::PauseSettings
            } else {
                Screen::Settings
            };
        }
        Action::CloseSettings => {
            menu.message.clear();
            *screen = if *screen == Screen::PauseSettings {
                Screen::Paused
            } else {
                Screen::MainMenu
            };
        }
        Action::Change(change) => {
            options.0.apply(change);
            menu.message = match options.0.save(&settings_path()) {
                Ok(()) => String::new(),
                Err(error) => format!("Could not save settings: {error}"),
            };
            if matches!(change, Change::Shadows | Change::Night) {
                chunks.style.shadows = options.0.shadows;
                chunks.style.night = options.0.night;
                if let Some(session) = session.as_ref() {
                    rebuild_world(
                        &mut commands,
                        &mut meshes,
                        &mut chunks,
                        &session.game.world,
                        &session.light,
                    );
                }
            }
        }
        Action::SaveAndMenu | Action::SaveAndQuit => {
            let Some(session) = session.as_mut() else {
                return;
            };
            if let Err(error) = session.save() {
                menu.message = error;
                menu.save_failed = true;
            } else if matches!(action, Action::SaveAndQuit) {
                exit.write(AppExit::Success);
            } else {
                leave_world(&mut commands, &mut chunks);
                menu.message.clear();
                *screen = Screen::MainMenu;
            }
        }
        Action::LeaveWithoutSaving => {
            leave_world(&mut commands, &mut chunks);
            menu.message.clear();
            *screen = Screen::MainMenu;
        }
    }

    if let Some(name) = open {
        let path = save::path_for(&save::saves_dir(), &name);
        match save::load(&path) {
            Ok(game) => {
                let session = Session::new(name, path, game);
                open_world(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &mut icons,
                    &mut chunks,
                    session,
                );
                menu.message.clear();
                *screen = Screen::Playing;
            }
            Err(error) => menu.message = error,
        }
    }
}

fn leave_world(commands: &mut Commands, chunks: &mut Chunks) {
    chunks.clear(commands);
    commands.remove_resource::<Session>();
}

/// Rebuilds the menu whenever the screen or its contents change.
pub fn draw(
    mut commands: Commands,
    screen: Res<Screen>,
    menu: Res<Menu>,
    options: Res<Options>,
    old: Query<Entity, With<MenuRoot>>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
) {
    if !screen.is_changed() && !menu.is_changed() && !options.is_changed() {
        return;
    }
    if screen.is_changed() {
        // The mouse stays captured while chatting.
        let playing = matches!(*screen, Screen::Playing | Screen::Chat);
        cursor.grab_mode = if playing {
            CursorGrabMode::Locked
        } else {
            CursorGrabMode::None
        };
        cursor.visible = !playing;
    }
    for entity in &old {
        commands.entity(entity).despawn();
    }
    if matches!(*screen, Screen::Playing | Screen::Inventory | Screen::Chat) {
        return;
    }

    // The pause menus are see-through so the world stays visible behind them.
    let background = match *screen {
        Screen::Paused | Screen::PauseSettings => Color::srgba(0.0, 0.0, 0.0, 0.6),
        Screen::Dead => Color::srgba(0.35, 0.0, 0.0, 0.6),
        _ => Color::srgb(0.16, 0.12, 0.09),
    };
    commands
        .spawn((
            MenuRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(10.0),
                ..default()
            },
            BackgroundColor(background),
            GlobalZIndex(10),
        ))
        .with_children(|root| match *screen {
            Screen::MainMenu => {
                root.spawn(text("BLOCKCRAFT", 56.0));
                root.spawn(text(&version_label(), 14.0));
                root.spawn(text(&menu.message, 18.0));
                button(root, "Play", 320.0, Action::Worlds);
                button(root, "Settings", 320.0, Action::OpenSettings);
                button(root, "Quit game", 320.0, Action::Quit);
            }
            Screen::Worlds => world_list(root, &menu),
            Screen::CreateWorld => {
                root.spawn(text("New world", 36.0));
                root.spawn(text(&menu.message, 18.0));
                let cursor_after = |active: bool| if active { "_" } else { "" };
                let name = format!("Name: {}{}", menu.name, cursor_after(!menu.typing_seed));
                let seed = format!("Seed: {}{}", menu.seed, cursor_after(menu.typing_seed));
                button(root, &name, 460.0, Action::TypeName);
                button(root, &seed, 460.0, Action::TypeSeed);
                let options = menu.options;
                let mode = format!("Mode: {:?}", options.mode);
                button(root, &mode, 460.0, Action::NextMode);
                // The names of the choices are the same as in the code.
                let terrain = format!("Terrain: {:?}", options.terrain);
                let surface = format!("Surface: {:?}", options.surface);
                let trees = format!("Trees: {:?}", options.trees);
                button(root, &terrain, 460.0, Action::NextTerrain);
                button(root, &surface, 460.0, Action::NextSurface);
                button(root, &trees, 460.0, Action::NextTrees);
                let water = format!("Water: {}", if options.water { "ON" } else { "OFF" });
                button(root, &water, 460.0, Action::ToggleWater);
                if options.terrain == Terrain::Flat {
                    let height = format!("Ground height: {}", options.flat_height);
                    number_row(root, &height, Action::FlatHeight(-1), Action::FlatHeight(1));
                }
                button(root, "Create and play", 320.0, Action::Create);
                button(root, "Cancel", 320.0, Action::Worlds);
            }
            Screen::Paused => {
                root.spawn(text("Paused", 40.0));
                root.spawn(text(&menu.message, 18.0));
                button(root, "Resume", 320.0, Action::Resume);
                button(root, "Settings", 320.0, Action::OpenSettings);
                button(root, "Save and go to menu", 320.0, Action::SaveAndMenu);
                button(root, "Save and quit game", 320.0, Action::SaveAndQuit);
                if menu.save_failed {
                    button(
                        root,
                        "Leave without saving",
                        320.0,
                        Action::LeaveWithoutSaving,
                    );
                }
            }
            Screen::Settings | Screen::PauseSettings => {
                settings_list(root, &menu, options.0);
            }
            Screen::Dead => {
                root.spawn(text("You died", 48.0));
                root.spawn(text("You keep your items.", 18.0));
                button(root, "Respawn", 320.0, Action::Respawn);
                button(root, "Save and go to menu", 320.0, Action::SaveAndMenu);
                if menu.save_failed {
                    root.spawn(text(&menu.message, 18.0));
                    button(
                        root,
                        "Leave without saving",
                        320.0,
                        Action::LeaveWithoutSaving,
                    );
                }
            }
            Screen::Playing | Screen::Inventory | Screen::Chat => {}
        });
}

fn world_list(root: &mut ChildSpawnerCommands, menu: &Menu) {
    root.spawn(text("Select world", 36.0));
    root.spawn(text(&menu.message, 18.0));
    if menu.worlds.is_empty() {
        root.spawn(text("No worlds yet", 20.0));
    }
    let shown = menu.worlds.iter().skip(menu.page * WORLDS_PER_PAGE);
    for name in shown.take(WORLDS_PER_PAGE) {
        let delete = if menu.delete_pending.as_ref() == Some(name) {
            "Sure?"
        } else {
            "Delete"
        };
        root.spawn(row()).with_children(|row| {
            button(row, name, 340.0, Action::Play(name.clone()));
            button(row, delete, 110.0, Action::Delete(name.clone()));
        });
    }
    let pages = menu.worlds.len().div_ceil(WORLDS_PER_PAGE);
    if pages > 1 {
        root.spawn(row()).with_children(|row| {
            if menu.page > 0 {
                button(row, "Previous", 150.0, Action::PreviousPage);
            }
            row.spawn(text(&format!("{} / {pages}", menu.page + 1), 20.0));
            if menu.page + 1 < pages {
                button(row, "Next", 150.0, Action::NextPage);
            }
        });
    }
    button(root, "Create new world", 320.0, Action::NewWorld);
    button(root, "Back", 320.0, Action::MainMenu);
}

fn settings_list(root: &mut ChildSpawnerCommands, menu: &Menu, settings: Settings) {
    root.spawn(text("Settings", 36.0));
    root.spawn(text(&menu.message, 18.0));
    let switches = [
        ("Shadows", settings.shadows, Change::Shadows),
        ("Night", settings.night, Change::Night),
        (
            "Infinite blocks (creative)",
            settings.infinite_blocks,
            Change::InfiniteBlocks,
        ),
        ("VSync (limits FPS)", settings.vsync, Change::Vsync),
        ("Fullscreen", settings.fullscreen, Change::Fullscreen),
        ("Info panel", settings.info_panel, Change::InfoPanel),
    ];
    for (name, on, change) in switches {
        let label = format!("{name}: {}", if on { "ON" } else { "OFF" });
        button(root, &label, 400.0, Action::Change(change));
    }
    let numbers = [
        (
            format!("Field of view: {}", settings.fov),
            Change::Fov(-5),
            Change::Fov(5),
        ),
        (
            format!("Mouse speed: {}%", settings.mouse_speed),
            Change::MouseSpeed(-10),
            Change::MouseSpeed(10),
        ),
        (
            format!("Sound volume: {}%", settings.volume),
            Change::Volume(-10),
            Change::Volume(10),
        ),
    ];
    for (label, less, more) in numbers {
        number_row(root, &label, Action::Change(less), Action::Change(more));
    }
    button(root, "Back", 320.0, Action::CloseSettings);
}

/// A value with a button on each side to change it.
fn number_row(root: &mut ChildSpawnerCommands, label: &str, less: Action, more: Action) {
    root.spawn(row()).with_children(|row| {
        button(row, "-", 60.0, less);
        row.spawn(Node {
            width: Val::Px(320.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_child(text(label, 20.0));
        button(row, "+", 60.0, more);
    });
}

fn row() -> Node {
    Node {
        column_gap: Val::Px(10.0),
        align_items: AlignItems::Center,
        ..default()
    }
}

/// The version, plus the build number for builds made on GitHub.
fn version_label() -> String {
    let version = env!("CARGO_PKG_VERSION");
    match option_env!("BLOCKCRAFT_BUILD") {
        Some(build) => format!("Version {version}, build {build}"),
        None => format!("Version {version}"),
    }
}

fn text(content: &str, size: f32) -> (Text, TextFont, TextColor) {
    (
        Text::new(content),
        TextFont {
            font_size: size,
            ..default()
        },
        TextColor(Color::WHITE),
    )
}

fn button(parent: &mut ChildSpawnerCommands, label: &str, width: f32, action: Action) {
    parent
        .spawn((
            Button,
            action,
            Node {
                width: Val::Px(width),
                height: Val::Px(44.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(BUTTON),
        ))
        .with_child(text(label, 20.0));
}

/// Lights up the button under the mouse.
pub fn hover(
    mut buttons: Query<(&Interaction, &mut BackgroundColor), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, mut color) in &mut buttons {
        color.0 = if *interaction == Interaction::None {
            BUTTON
        } else {
            BUTTON_HOVER
        };
    }
}
