//! Typed counter identities and activation costs.

#[cfg(test)]
#[path = "counter_aura_tests.rs"]
mod aura_tests;
#[cfg(test)]
pub(crate) mod crystal_tests;
#[cfg(test)]
pub(crate) mod oil_tests;
#[cfg(test)]
pub(crate) mod ore_tests;

// One table owns the source vocabulary and stable content/IR tags. Engine
// counter IDs belong to the match-state boundary and are not these tags.
macro_rules! counter_kinds {
    ($($kind:ident = $tag:literal => $name:literal),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum CounterKind { $($kind),+ }

        impl CounterKind {
            pub const ALL: &'static [Self] = &[$(Self::$kind),+];

            #[must_use]
            pub const fn tag(self) -> u8 {
                match self { $(Self::$kind => $tag),+ }
            }

            #[must_use]
            pub const fn runtime_tag(self) -> i64 {
                match self { $(Self::$kind => $tag),+ }
            }

            #[must_use]
            pub const fn from_runtime_tag(tag: i64) -> Option<Self> {
                match tag { $($tag => Some(Self::$kind),)+ _ => None }
            }

            #[must_use]
            pub const fn source_name(self) -> &'static str {
                match self { $(Self::$kind => $name),+ }
            }

            #[must_use]
            pub const fn source_phrase(self) -> &'static str {
                match self { $(Self::$kind => concat!($name, " counter")),+ }
            }

            #[must_use]
            pub const fn source_article(self) -> &'static str {
                match self.source_name().as_bytes().first() {
                    Some(b'a' | b'e' | b'i' | b'o' | b'u') => "an ",
                    _ => "a ",
                }
            }
        }
    };
}

counter_kinds! {
    PlusOnePlusOne = 1 => "+1/+1",
    PlusTwoPlusTwo = 14 => "+2/+2",
    PlusOnePlusZero = 2 => "+1/+0",
    PlusZeroPlusOne = 17 => "+0/+1",
    PlusTwoPlusZero = 23 => "+2/+0",
    PlusZeroPlusTwo = 24 => "+0/+2",
    MinusOneMinusOne = 5 => "-1/-1",
    MinusTwoMinusTwo = 27 => "-2/-2",
    MinusZeroMinusOne = 18 => "-0/-1",
    Corpse = 3 => "corpse",
    Vitality = 4 => "vitality",
    Doom = 6 => "doom",
    Wind = 7 => "wind",
    Age = 8 => "age",
    Music = 9 => "music",
    Time = 10 => "time",
    Sleight = 11 => "sleight",
    Healing = 12 => "healing",
    Charge = 13 => "charge",
    Depletion = 15 => "depletion",
    Ice = 16 => "ice",
    Storage = 19 => "storage",
    Poison = 20 => "poison",
    Hunger = 21 => "hunger",
    Credit = 25 => "credit",
    Javelin = 26 => "javelin",
    Spore = 22 => "spore",
    PlusOnePlusTwo = 28 => "+1/+2",
    Net = 29 => "net",
    Tide = 30 => "tide",
    Cube = 31 => "cube",
    Carrion = 32 => "carrion",
    Paralyzation = 33 => "paralyzation",
    MinusZeroMinusTwo = 34 => "-0/-2",
    Mire = 35 => "mire",
    Pin = 36 => "pin",
    Loyalty = 37 => "loyalty",
    DoubleStrike = 38 => "double strike",
    Lore = 39 => "lore",
    Level = 40 => "level",
    Fade = 41 => "fade",
    Energy = 42 => "energy",
    Lifelink = 43 => "lifelink",
    Reach = 44 => "reach",
    Trample = 45 => "trample",
    Verse = 46 => "verse",
    Ki = 47 => "ki",
    Stun = 48 => "stun",
    Oil = 49 => "oil",
    Arrow = 50 => "arrow",
    Crystal = 51 => "crystal",
    Ore = 52 => "ore",
    Fuse = 53 => "fuse",
    Infection = 54 => "infection",
    Page = 55 => "page",
    Plague = 56 => "plague",
    Flying = 57 => "flying",
    FirstStrike = 58 => "first strike",
    Deathtouch = 59 => "deathtouch",
    Hexproof = 60 => "hexproof",
    Menace = 61 => "menace",
    Vigilance = 62 => "vigilance",
    Indestructible = 63 => "indestructible",
}

impl CounterKind {
    const CHOICE_TAG_FLAG: i64 = 1 << 24;

    /// Packs up to three distinct counter kinds into the typed entry-counter
    /// operand. Single-kind entry counters continue to use `runtime_tag()`.
    #[must_use]
    pub fn runtime_choice_tag(kinds: &[Self]) -> Option<i64> {
        if kinds.is_empty() || kinds.len() > 3 {
            return None;
        }
        let mut seen = std::collections::BTreeSet::new();
        let mut tag = Self::CHOICE_TAG_FLAG;
        for (index, kind) in kinds.iter().copied().enumerate() {
            let value = kind.runtime_tag();
            if !(1..=u8::MAX.into()).contains(&value) || !seen.insert(kind) {
                return None;
            }
            tag |= value << (index * 8);
        }
        Some(tag)
    }

    /// Decodes a multi-option entry-counter operand produced by
    /// `runtime_choice_tag()`.
    #[must_use]
    pub fn from_runtime_choice_tag(tag: i64) -> Option<Vec<Self>> {
        if tag & !0x01ff_ffff != 0 || tag & Self::CHOICE_TAG_FLAG == 0 {
            return None;
        }
        let mut kinds = Vec::new();
        let mut ended = false;
        for index in 0..3 {
            let value = (tag >> (index * 8)) & 0xff;
            if value == 0 {
                ended = true;
                continue;
            }
            if ended {
                return None;
            }
            let kind = Self::from_runtime_tag(value)?;
            if kinds.contains(&kind) {
                return None;
            }
            kinds.push(kind);
        }
        (!kinds.is_empty()).then_some(kinds)
    }
}
