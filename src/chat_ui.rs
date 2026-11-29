//! Opening, typing in and drawing the chat (the Bevy side of `chat`).

use crate::{
    Screen, Session,
    chat::{Kind, Line},
};
use bevy::{
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
    },
    prelude::*,
};

const WIDTH: f32 = 540.0;
/// Height above the bottom of the window, clear of the hotbar and hearts.
const BOTTOM: f32 = 104.0;

/// Marks the chat on screen.
#[derive(Component)]
pub struct ChatUi;

/// T or / opens the chat. While it is open, keys write into it.
pub fn typing(
    mut events: MessageReader<KeyboardInput>,
    mut screen: ResMut<Screen>,
    session: Option<ResMut<Session>>,
) {
    let Some(mut session) = session else {
        events.clear();
        return;
    };
    for event in events.read() {
        if event.state != ButtonState::Pressed {
            continue;
        }
        if *screen == Screen::Playing {
            // The key that opens the chat is not typed, except for `/`.
            let slash = matches!(&event.logical_key, Key::Character(text) if text.as_str() == "/");
            if slash || event.key_code == KeyCode::KeyT {
                session.game.let_go();
                session.chat.open(if slash { "/" } else { "" });
                *screen = Screen::Chat;
            }
        } else if *screen == Screen::Chat {
            let session = &mut *session;
            match &event.logical_key {
                Key::Enter => {
                    session.chat.submit(&mut session.game);
                    *screen = Screen::Playing;
                }
                Key::Escape => *screen = Screen::Playing,
                Key::Backspace => session.chat.backspace(),
                Key::Space => session.chat.type_text(" "),
                Key::ArrowUp => session.chat.older(),
                Key::ArrowDown => session.chat.newer(),
                Key::Character(text) => session.chat.type_text(text),
                _ => {}
            }
        }
    }
}

/// What is on screen: the chat's revision, whether it is open and the number of
/// messages.
#[derive(Default)]
pub struct Drawn(Option<(u64, bool, usize)>);

pub fn draw(
    mut commands: Commands,
    time: Res<Time>,
    screen: Res<Screen>,
    session: Option<ResMut<Session>>,
    old: Query<Entity, With<ChatUi>>,
    mut drawn: Local<Drawn>,
) {
    let open = *screen == Screen::Chat;
    let visible = open || *screen == Screen::Playing;
    let Some(mut session) = session.filter(|_| visible) else {
        if drawn.0.take().is_some() {
            for entity in &old {
                commands.entity(entity).despawn();
            }
        }
        return;
    };
    session.chat.tick(time.delta_secs());
    let chat = &session.chat;
    let lines = chat.visible(open);
    let now = (chat.revision, open, lines.len());
    if drawn.0 == Some(now) {
        return;
    }
    drawn.0 = Some(now);
    for entity in &old {
        commands.entity(entity).despawn();
    }
    if lines.is_empty() && !open {
        return;
    }
    commands
        .spawn((
            ChatUi,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(8.0),
                bottom: Val::Px(BOTTOM),
                width: Val::Px(WIDTH),
                flex_direction: FlexDirection::Column,
                ..default()
            },
            GlobalZIndex(6),
        ))
        .with_children(|list| {
            for Line { text, kind, .. } in lines {
                let color = match kind {
                    Kind::Said => Color::WHITE,
                    Kind::Reply => Color::srgb(0.75, 0.9, 1.0),
                    Kind::Error => Color::srgb(1.0, 0.5, 0.45),
                };
                list.spawn((row(), BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45))))
                    .with_child(words(text, color));
            }
            if open {
                let typed = format!("> {}_", chat.input);
                list.spawn((row(), BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.75))))
                    .with_child(words(&typed, Color::WHITE));
            }
        });
}

fn row() -> Node {
    Node {
        padding: UiRect::all(Val::Px(3.0)),
        ..default()
    }
}

fn words(content: &str, color: Color) -> (Text, TextFont, TextColor) {
    (
        Text::new(content),
        TextFont {
            font_size: 16.0,
            ..default()
        },
        TextColor(color),
    )
}
