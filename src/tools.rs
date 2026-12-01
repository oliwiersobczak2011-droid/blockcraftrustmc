//! Pickaxes, axes, shovels and swords. No Bevy here.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Pickaxe,
    Axe,
    Shovel,
    Sword,
}

/// What the head is made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tier {
    Wood,
    Stone,
}

const KINDS: [Kind; 4] = [Kind::Pickaxe, Kind::Axe, Kind::Shovel, Kind::Sword];
const TIERS: [Tier; 2] = [Tier::Wood, Tier::Stone];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tool {
    pub kind: Kind,
    pub tier: Tier,
    /// How often it has been used. It breaks at `max_uses`.
    pub wear: u8,
}

impl Tool {
    /// Number of different tools.
    pub const COUNT: usize = KINDS.len() * TIERS.len();

    /// A new tool.
    pub const fn new(kind: Kind, tier: Tier) -> Tool {
        Tool {
            kind,
            tier,
            wear: 0,
        }
    }

    /// A number from 0 to `COUNT - 1`: all wooden tools, then all stone ones.
    pub fn index(self) -> usize {
        self.tier as usize * KINDS.len() + self.kind as usize
    }

    pub fn from_index(index: usize) -> Option<Tool> {
        let tier = *TIERS.get(index / KINDS.len())?;
        Some(Tool::new(KINDS[index % KINDS.len()], tier))
    }

    pub fn max_uses(self) -> u8 {
        match self.tier {
            Tier::Wood => 59,
            Tier::Stone => 131,
        }
    }

    /// How much faster than a hand it breaks the blocks it is made for.
    pub fn speed(self) -> f32 {
        match self.tier {
            Tier::Wood => 2.0,
            Tier::Stone => 4.0,
        }
    }

    /// Health taken from an animal by one hit.
    pub fn damage(self) -> u8 {
        let wood = match self.kind {
            Kind::Sword => 4,
            Kind::Axe => 3,
            Kind::Pickaxe | Kind::Shovel => 2,
        };
        match self.tier {
            Tier::Wood => wood,
            Tier::Stone => wood + 1,
        }
    }

    /// The tool after more use, or nothing if that breaks it.
    pub fn used(self, times: u8) -> Option<Tool> {
        let wear = self.wear.saturating_add(times);
        (wear < self.max_uses()).then_some(Tool { wear, ..self })
    }

    pub fn name(self) -> &'static str {
        match (self.tier, self.kind) {
            (Tier::Wood, Kind::Pickaxe) => "Wooden pickaxe",
            (Tier::Wood, Kind::Axe) => "Wooden axe",
            (Tier::Wood, Kind::Shovel) => "Wooden shovel",
            (Tier::Wood, Kind::Sword) => "Wooden sword",
            (Tier::Stone, Kind::Pickaxe) => "Stone pickaxe",
            (Tier::Stone, Kind::Axe) => "Stone axe",
            (Tier::Stone, Kind::Shovel) => "Stone shovel",
            (Tier::Stone, Kind::Sword) => "Stone sword",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_have_numbers_and_wear_out() {
        for index in 0..Tool::COUNT {
            let tool = Tool::from_index(index).unwrap();
            assert_eq!(tool.index(), index);
        }
        assert_eq!(Tool::from_index(Tool::COUNT), None);
        let tool = Tool::new(Kind::Axe, Tier::Wood);
        assert_eq!(tool.used(58).map(|t| t.wear), Some(58));
        assert_eq!(tool.used(59), None);
        assert_eq!(tool.used(58).unwrap().used(200), None);
    }
}
