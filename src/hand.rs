//! The player's arm and the item in it, seen in first person: what is shown and
//! how it moves. No Bevy here.
//!
//! Positions are measured from the eyes: x to the right, y up, and z towards
//! the back, so everything in front has a negative z. They are chosen for a
//! field of view of 70 degrees.

use crate::{inventory::Item, tools::Tool, world::Block};

const SWING_SECONDS: f32 = 0.28;
/// How fast the hand goes down and up when the item changes.
const SWITCH_SPEED: f32 = 8.0;
/// Walking speed with the usual amount of bobbing.
const USUAL_PACE: f32 = 4.5;
/// Blocks walked while the hand sways to one side and back to the middle.
const STRIDE: f32 = 2.2;
/// The near plane of the camera. Nothing closer than this is drawn.
pub const NEAR: f32 = 0.004;
/// The whole view is shrunk this much towards the eyes, which looks the same
/// but keeps the hand from poking into walls and ceilings.
pub const SCALE: f32 = 0.04;

/// What kind of model the hand shows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape {
    /// Nothing is held: the bare arm.
    Arm,
    /// A small block.
    Cube(Block),
    /// The item's picture.
    Sprite(Item),
}

pub fn shape(item: Option<Item>) -> Shape {
    match item {
        None => Shape::Arm,
        Some(Item::Block(block)) if block != Block::Torch => Shape::Cube(block),
        Some(item) => Shape::Sprite(item),
    }
}

/// Where to draw the model. Turns are yaw, pitch and roll in radians: first
/// `rest` turns the model, then `swing` turns the result.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub position: [f32; 3],
    pub swing: [f32; 3],
    pub rest: [f32; 3],
    pub size: f32,
}

/// Shrinks the view and keeps it in the same place on screen with other fields
/// of view.
pub fn view_scale(fov_degrees: f32) -> [f32; 3] {
    let wider = (fov_degrees.to_radians() / 2.0).tan() / 35f32.to_radians().tan();
    [SCALE * wider, SCALE * wider, SCALE]
}

#[derive(Default)]
pub struct Hand {
    item: Option<Item>,
    /// 0 when lowered out of sight, 1 when up.
    raised: f32,
    /// How much of a swing is done.
    swing: Option<f32>,
    /// Position in the walking sway.
    steps: f32,
    /// Strength of the sway.
    sway: f32,
    eating: Option<f32>,
    chewing: f32,
}

impl Hand {
    /// The item on screen. After a change the old one stays until the hand is
    /// down.
    pub fn item(&self) -> Option<Item> {
        self.item
    }

    /// Moves the animations on. `swing` asks for a swing, `pace` is the walking
    /// speed and `eating` how far along a meal is.
    pub fn update(
        &mut self,
        item: Option<Item>,
        swing: bool,
        pace: f32,
        eating: Option<f32>,
        dt: f32,
    ) {
        // Wear does not count as another item.
        if item.map(Item::id) == self.item.map(Item::id) {
            self.item = item;
            self.raised = (self.raised + dt * SWITCH_SPEED).min(1.0);
        } else {
            self.raised -= dt * SWITCH_SPEED;
            if self.raised <= 0.0 {
                self.raised = 0.0;
                self.item = item;
            }
        }
        self.swing = self
            .swing
            .map(|done| done + dt / SWING_SECONDS)
            .filter(|&done| done < 1.0);
        if swing && self.swing.is_none() {
            self.swing = Some(0.0);
        }
        let wanted = (pace / USUAL_PACE).min(1.4);
        self.sway += (wanted - self.sway) * (dt * 10.0).min(1.0);
        self.steps =
            (self.steps + pace * dt / STRIDE * std::f32::consts::PI) % std::f32::consts::TAU;
        self.eating = eating;
        self.chewing = (self.chewing + dt * 22.0) % std::f32::consts::TAU;
    }

    pub fn pose(&self) -> Pose {
        let (mut position, rest, size) = match shape(self.item) {
            // The hand points forward and towards the middle.
            Shape::Arm => ([0.74, -0.52, -1.05], [0.0, -1.0, 0.55], 1.0),
            Shape::Cube(_) => ([0.68, -0.54, -1.1], [0.75, 0.08, 0.0], 0.38),
            // Pictures are seen from behind, which puts a tool's handle on the
            // right and its head towards the middle.
            Shape::Sprite(Item::Tool(Tool { .. })) => ([0.7, -0.3, -1.0], [2.4, 0.0, 0.35], 0.68),
            Shape::Sprite(_) => ([0.68, -0.4, -1.05], [2.5, 0.0, 0.2], 0.52),
        };
        let mut swing = [0.0; 3];

        // Walking.
        position[0] += self.steps.sin() * 0.035 * self.sway;
        position[1] -= self.steps.cos().abs() * 0.04 * self.sway;
        // Changing items.
        position[1] -= (1.0 - self.raised) * 0.9;
        // Hitting.
        if let Some(done) = self.swing {
            use std::f32::consts::{PI, TAU};
            let fast = (done.sqrt() * PI).sin();
            position[0] -= 0.28 * fast;
            position[1] += 0.14 * (done.sqrt() * TAU).sin();
            position[2] -= 0.18 * (done * PI).sin();
            swing = [0.35 * fast, -0.9 * fast, 0.2 * fast];
        }
        // Eating: up to the mouth, then chewing.
        if let Some(done) = self.eating {
            let near = (done * 5.0).clamp(0.0, 1.0);
            let mouth = [0.1, -0.36, -0.85];
            for axis in 0..3 {
                position[axis] += (mouth[axis] - position[axis]) * near;
            }
            position[1] += self.chewing.sin().abs() * 0.07 * near;
        }
        Pose {
            position,
            swing,
            rest,
            size,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        inventory::Food,
        mesh,
        tools::{Kind, Tier},
        world::{EYE_HEIGHT, HALF_WIDTH, HEIGHT},
    };

    /// Turns a point: roll first, then pitch, then yaw (as `EulerRot::YXZ`).
    fn turn([yaw, pitch, roll]: [f32; 3], [x, y, z]: [f32; 3]) -> [f32; 3] {
        let (s, c) = roll.sin_cos();
        let (x, y) = (c * x - s * y, s * x + c * y);
        let (s, c) = pitch.sin_cos();
        let (y, z) = (c * y - s * z, s * y + c * z);
        let (s, c) = yaw.sin_cos();
        [c * x + s * z, y, c * z - s * x]
    }

    const SWORD: Item = Item::Tool(Tool::new(Kind::Sword, Tier::Wood));

    #[test]
    fn every_item_has_a_shape() {
        assert_eq!(shape(None), Shape::Arm);
        let stone = Some(Item::Block(Block::Stone));
        assert_eq!(shape(stone), Shape::Cube(Block::Stone));
        let torch = Item::Block(Block::Torch);
        assert_eq!(shape(Some(torch)), Shape::Sprite(torch));
        assert_eq!(shape(Some(SWORD)), Shape::Sprite(SWORD));
    }

    #[test]
    fn the_hand_never_reaches_into_blocks() {
        // A full square is the biggest a picture can be.
        let models = [
            (None, mesh::arm_mesh()),
            (
                Some(Block::Stone.into()),
                mesh::block_mesh(Block::Stone, 1.0),
            ),
            (Some(SWORD), mesh::sprite_mesh(&[255; 64], 4)),
            (
                Some(Item::Food(Food::Beef)),
                mesh::sprite_mesh(&[255; 64], 4),
            ),
        ];
        // Space above the eyes and beside the player.
        let (above, beside) = (HEIGHT - EYE_HEIGHT, HALF_WIDTH);
        for (item, model) in models {
            for (eating, swing) in [(false, false), (false, true), (true, false)] {
                let mut hand = Hand::default();
                for frame in 0..200 {
                    let meal = eating.then(|| (frame % 60) as f32 / 60.0);
                    hand.update(item, swing, 7.5, meal, 0.011);
                    let pose = hand.pose();
                    let view = view_scale(110.0);
                    for &vertex in &model.positions {
                        let p = turn(pose.rest, vertex.map(|v| v * pose.size));
                        let p = turn(pose.swing, p);
                        let [x, y, z]: [f32; 3] =
                            std::array::from_fn(|a| (p[a] + pose.position[a]) * view[a]);
                        // In front of the camera's near plane.
                        assert!(-z > NEAR * 1.5, "{item:?} {z}");
                        // Looking up or down turns y and z into height.
                        assert!(y.hypot(z) < above, "{item:?} {y} {z}");
                        assert!(x.hypot(z) < beside, "{item:?} {x} {z}");
                    }
                }
            }
        }
    }

    #[test]
    fn items_change_while_the_hand_is_down() {
        let mut hand = Hand::default();
        let stone: Item = Block::Stone.into();
        for _ in 0..10 {
            hand.update(Some(stone), false, 0.0, None, 0.05);
        }
        assert_eq!(hand.item(), Some(stone));
        let up = hand.pose().position[1];
        hand.update(None, false, 0.0, None, 0.05);
        assert_eq!(hand.item(), Some(stone));
        assert!(hand.pose().position[1] < up);
        for _ in 0..10 {
            hand.update(None, false, 0.0, None, 0.05);
        }
        assert_eq!(hand.item(), None);
    }

    #[test]
    fn swings_run_to_the_end_and_repeat_while_asked() {
        let mut hand = Hand::default();
        let rest = hand.pose().position;
        hand.update(None, true, 0.0, None, 1.0);
        hand.update(None, false, 0.0, None, 0.1);
        assert!(hand.pose().position[0] < rest[0] - 0.1);
        hand.update(None, false, 0.0, None, 0.3);
        assert_eq!(hand.pose().swing, [0.0; 3]);
        let mut swinging = 0;
        for _ in 0..100 {
            hand.update(None, true, 0.0, None, 0.02);
            swinging += u32::from(hand.pose().swing != [0.0; 3]);
        }
        // Only the first frame of each swing stands still.
        assert!(swinging > 85, "{swinging}");
    }
}
