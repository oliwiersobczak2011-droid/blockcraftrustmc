//! Draws the hotbar and the inventory screen, and handles inventory clicks.

use crate::{
    Screen, Session,
    icons::{BUBBLE, EMPTY_HEART, HALF_HEART, HEART},
    inventory::{
        HOTBAR, Inventory, Item, PANEL_WIDTH, RESULT, SLOT, Stack, arrow_position, grid_left,
        on_panel, panel_height, slot_at, slot_position,
    },
    survival::{MAX_AIR, MAX_HEALTH},
};
use bevy::{ecs::hierarchy::ChildSpawnerCommands, prelude::*, window::PrimaryWindow};

pub const NUMBER_KEYS: [KeyCode; HOTBAR] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

const PANEL: Color = Color::srgb(0.776, 0.776, 0.776);
const SLOT_FILL: Color = Color::srgb(0.545, 0.545, 0.545);
const SLOT_HOVER: Color = Color::srgb(0.75, 0.75, 0.75);
const EDGE_LIGHT: Color = Color::WHITE;
const EDGE_DARK: Color = Color::srgb(0.22, 0.22, 0.22);

/// Item and screen pictures, in the order made by `textures::load`.
#[derive(Resource, Default)]
pub struct Icons(pub Vec<Handle<Image>>);

/// Marks everything drawn here, so it can be redrawn.
#[derive(Component)]
pub struct ItemUi;

/// A box that stays next to the mouse pointer.
#[derive(Component)]
pub struct FollowMouse(Vec2);

/// Health and bubbles of a survival world.
#[derive(Clone, Copy, PartialEq)]
struct Bars {
    health: u8,
    /// Only shown while some air is missing.
    bubbles: Option<u8>,
}

/// What is on screen now: the screen, the items, the slot under the mouse and
/// the bars.
#[derive(Default)]
pub struct Drawn(Option<(Screen, Inventory, Option<usize>, Option<Bars>)>);

/// The mouse position, measured from the inventory panel's top left corner.
fn panel_point(window: &Window, bench: bool) -> Option<[f32; 2]> {
    let mouse = window.cursor_position()?;
    let corner = Vec2::new(
        (window.width() - PANEL_WIDTH) / 2.0,
        (window.height() - panel_height(bench)) / 2.0,
    );
    Some((mouse - corner).to_array())
}

/// What a slot shows, including the crafting result.
fn contents(inventory: &Inventory, slot: usize) -> Option<Stack> {
    if slot == RESULT {
        inventory.result()
    } else {
        inventory.slots.get(slot).copied().flatten()
    }
}

/// Mouse and keys while the inventory is open.
pub fn inventory_input(
    screen: Res<Screen>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut session: ResMut<Session>,
) {
    // The click that opened a crafting table is not a click on a slot.
    if screen.is_changed() {
        return;
    }
    let bench = session.game.inventory.bench;
    let Some(point) = panel_point(&window, bench) else {
        return;
    };
    let left = mouse.just_pressed(MouseButton::Left);
    let right = mouse.just_pressed(MouseButton::Right);
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let control = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let drop = keys.just_pressed(KeyCode::KeyQ);
    let game = &mut session.game;
    // A click next to the panel drops what the mouse carries.
    if !on_panel(point, bench) {
        if left || right {
            game.throw_held(left);
        }
        return;
    }
    let Some(slot) = slot_at(point, bench) else {
        return;
    };
    if slot == RESULT {
        if left && shift {
            game.inventory.shift_result();
        } else if left || right {
            game.inventory.click_result();
        } else if drop {
            game.throw_result();
        }
        return;
    }
    if left {
        if shift {
            game.inventory.shift_click(slot);
        } else {
            game.inventory.left_click(slot);
        }
    } else if right {
        game.inventory.right_click(slot);
    }
    if drop {
        game.throw_slot(slot, control);
    }
    // A number key swaps the slot under the mouse with that hotbar slot.
    for (number, key) in NUMBER_KEYS.into_iter().enumerate() {
        if keys.just_pressed(key) {
            game.inventory.slots.swap(slot, number);
        }
    }
}

/// Redraws the hotbar and inventory when something about them changes.
pub fn draw_items(
    mut commands: Commands,
    screen: Res<Screen>,
    session: Option<Res<Session>>,
    icons: Res<Icons>,
    window: Single<&Window, With<PrimaryWindow>>,
    old: Query<Entity, With<ItemUi>>,
    mut drawn: Local<Drawn>,
) {
    let visible = matches!(
        *screen,
        Screen::Playing
            | Screen::Inventory
            | Screen::Chat
            | Screen::Paused
            | Screen::PauseSettings
            | Screen::Dead
    );
    let Some(session) = session.filter(|_| visible) else {
        if drawn.0.take().is_some() {
            for entity in &old {
                commands.entity(entity).despawn();
            }
        }
        return;
    };
    let inventory = &session.game.inventory;
    let hovered = if *screen == Screen::Inventory {
        panel_point(&window, inventory.bench).and_then(|point| slot_at(point, inventory.bench))
    } else {
        None
    };
    let vitals = &session.game.vitals;
    let bars = session.game.survival().then(|| Bars {
        health: vitals.health,
        bubbles: (vitals.air < MAX_AIR).then(|| (vitals.air / MAX_AIR * 10.0).ceil() as u8),
    });
    if let Some((last_screen, last_inventory, last_hovered, last_bars)) = &drawn.0 {
        if !icons.is_changed()
            && *last_screen == *screen
            && last_inventory == inventory
            && *last_hovered == hovered
            && *last_bars == bars
        {
            return;
        }
    }
    drawn.0 = Some((*screen, inventory.clone(), hovered, bars));
    for entity in &old {
        commands.entity(entity).despawn();
    }

    draw_hotbar(&mut commands, inventory, &icons);
    if let Some(bars) = bars {
        draw_bars(&mut commands, bars, &icons);
    }
    if *screen == Screen::Playing {
        // Name of the held item above the hotbar and the bars.
        let above = if bars.is_some() { 54.0 } else { 24.0 };
        if let Some(held) = inventory.selected_item() {
            commands
                .spawn((
                    ItemUi,
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Percent(100.0),
                        bottom: Val::Px(SLOT + above),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    GlobalZIndex(5),
                ))
                .with_child(text(held.name(), 18.0, Color::WHITE));
        }
    }
    if *screen == Screen::Inventory {
        draw_inventory(&mut commands, inventory, &icons, hovered);
        draw_pointer(&mut commands, inventory, &icons, hovered);
    }
}

fn draw_hotbar(commands: &mut Commands, inventory: &Inventory, icons: &Icons) {
    let width = SLOT * HOTBAR as f32 + 6.0;
    commands
        .spawn((
            ItemUi,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                bottom: Val::Px(10.0),
                margin: UiRect {
                    left: Val::Px(-width / 2.0),
                    ..default()
                },
                width: Val::Px(width),
                height: Val::Px(SLOT + 6.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
            GlobalZIndex(5),
        ))
        .with_children(|bar| {
            for slot in 0..HOTBAR {
                let x = 3.0 + slot as f32 * SLOT;
                rect(bar, x, 3.0, SLOT, SLOT, Color::srgb(0.5, 0.5, 0.5));
                let inside = Color::srgb(0.17, 0.17, 0.17);
                rect(bar, x + 3.0, 6.0, SLOT - 6.0, SLOT - 6.0, inside);
                if let Some(stack) = inventory.slots[slot] {
                    item(bar, icons, stack, x + 8.0, 11.0, SLOT - 16.0);
                }
            }
            // White frame around the selected slot, drawn on top.
            let x = inventory.selected as f32 * SLOT;
            let outer = SLOT + 6.0;
            rect(bar, x, 0.0, outer, 5.0, Color::WHITE);
            rect(bar, x, outer - 5.0, outer, 5.0, Color::WHITE);
            rect(bar, x, 0.0, 5.0, outer, Color::WHITE);
            rect(bar, x + outer - 5.0, 0.0, 5.0, outer, Color::WHITE);
        });
}

fn picture(parent: &mut ChildSpawnerCommands, icons: &Icons, index: usize, x: f32, size: f32) {
    if let Some(icon) = icons.0.get(index) {
        parent.spawn((area(x, 0.0, size, size), ImageNode::new(icon.clone())));
    }
}

/// Hearts above the left half of the hotbar and bubbles above the right.
fn draw_bars(commands: &mut Commands, bars: Bars, icons: &Icons) {
    const SIZE: f32 = 20.0;
    let width = SLOT * HOTBAR as f32 + 6.0;
    commands
        .spawn((
            ItemUi,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                bottom: Val::Px(SLOT + 22.0),
                margin: UiRect {
                    left: Val::Px(-width / 2.0),
                    ..default()
                },
                width: Val::Px(width),
                height: Val::Px(SIZE),
                ..default()
            },
            GlobalZIndex(5),
        ))
        .with_children(|row| {
            for heart in 0..MAX_HEALTH / 2 {
                let index = match bars.health.saturating_sub(heart * 2) {
                    0 => EMPTY_HEART,
                    1 => HALF_HEART,
                    _ => HEART,
                };
                let x = f32::from(heart) * (SIZE + 1.0);
                picture(row, icons, index, x, SIZE);
            }
            for bubble in 0..bars.bubbles.unwrap_or(0) {
                let x = width - SIZE - f32::from(bubble) * (SIZE + 1.0);
                picture(row, icons, BUBBLE, x, SIZE);
            }
        });
}

fn draw_inventory(
    commands: &mut Commands,
    inventory: &Inventory,
    icons: &Icons,
    hovered: Option<usize>,
) {
    // Darken the game behind the panel.
    commands.spawn((
        ItemUi,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
        GlobalZIndex(20),
    ));
    let bench = inventory.bench;
    let height = panel_height(bench);
    commands
        .spawn((
            ItemUi,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                top: Val::Percent(50.0),
                margin: UiRect {
                    left: Val::Px(-PANEL_WIDTH / 2.0),
                    top: Val::Px(-height / 2.0),
                    ..default()
                },
                width: Val::Px(PANEL_WIDTH),
                height: Val::Px(height),
                ..default()
            },
            BackgroundColor(PANEL),
            GlobalZIndex(21),
        ))
        .with_children(|panel| {
            // Raised edges.
            rect(panel, 0.0, 0.0, PANEL_WIDTH, 4.0, EDGE_LIGHT);
            rect(panel, 0.0, 0.0, 4.0, height, EDGE_LIGHT);
            rect(panel, 0.0, height - 4.0, PANEL_WIDTH, 4.0, EDGE_DARK);
            rect(panel, PANEL_WIDTH - 4.0, 0.0, 4.0, height, EDGE_DARK);
            let title = if bench { "Crafting table" } else { "Inventory" };
            panel
                .spawn(area(18.0, 9.0, 200.0, 24.0))
                .with_child(text(title, 20.0, EDGE_DARK));
            // The small grid gets its own name.
            if !bench {
                panel
                    .spawn(area(grid_left(bench) + 2.0, 9.0, 200.0, 24.0))
                    .with_child(text("Crafting", 20.0, EDGE_DARK));
            }
            arrow(panel, arrow_position(bench));
            // Every slot, and the crafting result after the last one.
            for slot in 0..=RESULT {
                let Some([x, y]) = slot_position(slot, bench) else {
                    continue;
                };
                let fill = if hovered == Some(slot) {
                    SLOT_HOVER
                } else {
                    SLOT_FILL
                };
                // Sunken square: light below and right, dark above and left.
                let size = SLOT - 4.0;
                rect(panel, x + 2.0, y + 2.0, size, size, EDGE_LIGHT);
                rect(panel, x + 2.0, y + 2.0, size - 3.0, size - 3.0, EDGE_DARK);
                rect(panel, x + 5.0, y + 5.0, size - 6.0, size - 6.0, fill);
                if let Some(stack) = contents(inventory, slot) {
                    item(panel, icons, stack, x + 8.0, y + 8.0, SLOT - 16.0);
                }
            }
        });
}

/// The arrow from the crafting grid to its result.
fn arrow(panel: &mut ChildSpawnerCommands, [x, y]: [f32; 2]) {
    rect(panel, x, y + 11.0, 24.0, 8.0, EDGE_DARK);
    for step in 0..5 {
        let step = step as f32 * 3.0;
        rect(
            panel,
            x + 24.0 + step,
            y + step,
            3.0,
            30.0 - step * 2.0,
            EDGE_DARK,
        );
    }
}

/// The carried stack, or the name of the item under the mouse.
fn draw_pointer(
    commands: &mut Commands,
    inventory: &Inventory,
    icons: &Icons,
    hovered: Option<usize>,
) {
    let size = SLOT - 16.0;
    if let Some(stack) = inventory.held {
        commands
            .spawn((
                ItemUi,
                FollowMouse(Vec2::splat(-size / 2.0)),
                area(-200.0, -200.0, size, size),
                GlobalZIndex(30),
            ))
            .with_children(|held| item(held, icons, stack, 0.0, 0.0, size));
    } else if let Some(stack) = hovered.and_then(|slot| contents(inventory, slot)) {
        commands
            .spawn((
                ItemUi,
                FollowMouse(Vec2::new(18.0, -30.0)),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(-200.0),
                    padding: UiRect::all(Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.08, 0.02, 0.14, 0.94)),
                GlobalZIndex(30),
            ))
            .with_child(text(&label(stack.item), 16.0, Color::WHITE));
    }
}

pub fn follow_mouse(
    window: Single<&Window, With<PrimaryWindow>>,
    mut boxes: Query<(&mut Node, &FollowMouse)>,
) {
    let Some(mouse) = window.cursor_position() else {
        return;
    };
    for (mut node, follow) in &mut boxes {
        let place = mouse + follow.0;
        node.left = Val::Px(place.x);
        node.top = Val::Px(place.y);
    }
}

/// A box at a fixed place inside its parent.
fn area(x: f32, y: f32, width: f32, height: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(x),
        top: Val::Px(y),
        width: Val::Px(width),
        height: Val::Px(height),
        ..default()
    }
}

fn rect(parent: &mut ChildSpawnerCommands, x: f32, y: f32, width: f32, height: f32, color: Color) {
    parent.spawn((area(x, y, width, height), BackgroundColor(color)));
}

fn text(content: &str, size: f32, color: Color) -> (Text, TextFont, TextColor) {
    (
        Text::new(content),
        TextFont {
            font_size: size,
            ..default()
        },
        TextColor(color),
    )
}

/// The name of an item, and for a tool how many uses it has left.
fn label(item: Item) -> String {
    match item {
        Item::Tool(tool) => {
            let uses = tool.max_uses().saturating_sub(tool.wear);
            format!("{}  ({uses}/{})", item.name(), tool.max_uses())
        }
        _ => item.name().to_string(),
    }
}

/// An item picture with its count in the bottom right corner, or for a used
/// tool a bar that shows how much is left of it.
fn item(parent: &mut ChildSpawnerCommands, icons: &Icons, stack: Stack, x: f32, y: f32, size: f32) {
    if let Some(icon) = icons.0.get(stack.item.icon()) {
        parent.spawn((area(x, y, size, size), ImageNode::new(icon.clone())));
    }
    if let Item::Tool(tool) = stack.item {
        if tool.wear > 0 {
            // From green to red as the tool wears out.
            let left = 1.0 - f32::from(tool.wear) / f32::from(tool.max_uses());
            let color = Color::srgb((2.0 - left * 2.0).min(1.0), (left * 2.0).min(1.0), 0.0);
            let below = y + size - 4.0;
            rect(parent, x + 2.0, below, size - 4.0, 5.0, Color::BLACK);
            rect(parent, x + 2.0, below, (size - 4.0) * left, 3.0, color);
        }
    }
    if stack.count > 1 {
        let count = stack.count.to_string();
        // A black copy slightly lower makes the number easy to read.
        for (shift, color) in [(2.0, Color::BLACK), (0.0, Color::WHITE)] {
            parent
                .spawn(Node {
                    justify_content: JustifyContent::FlexEnd,
                    ..area(x - 10.0 + shift, y + size - 14.0 + shift, size + 16.0, 20.0)
                })
                .with_child(text(&count, 17.0, color));
        }
    }
}
