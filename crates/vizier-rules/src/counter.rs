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
    // Ordinary named markers (CR 122.1). Counters with intrinsic rules
    // need those rules in the engine before they can join this vocabulary.
    Aim = 64 => "aim",
    Arrowhead = 65 => "arrowhead",
    Awakening = 66 => "awakening",
    Bait = 67 => "bait",
    Blaze = 68 => "blaze",
    Blessing = 69 => "blessing",
    Blight = 70 => "blight",
    Blood = 71 => "blood",
    Bloodline = 72 => "bloodline",
    Bloodstain = 73 => "bloodstain",
    Book = 74 => "book",
    Bore = 75 => "bore",
    Bounty = 76 => "bounty",
    Bribery = 77 => "bribery",
    Brick = 78 => "brick",
    Burden = 79 => "burden",
    Chorus = 80 => "chorus",
    Coin = 81 => "coin",
    Collection = 82 => "collection",
    Component = 83 => "component",
    Conqueror = 84 => "conqueror",
    Contested = 85 => "contested",
    Corruption = 86 => "corruption",
    Currency = 87 => "currency",
    Death = 88 => "death",
    Deceit = 89 => "deceit",
    Delay = 90 => "delay",
    Descent = 91 => "descent",
    Despair = 92 => "despair",
    Devotion = 93 => "devotion",
    Divinity = 94 => "divinity",
    Dont = 95 => "don't",
    Dread = 96 => "dread",
    Dream = 97 => "dream",
    Echo = 98 => "echo",
    Egg = 99 => "egg",
    Elixir = 100 => "elixir",
    Ember = 101 => "ember",
    Enlightened = 102 => "enlightened",
    Eon = 103 => "eon",
    Eruption = 104 => "eruption",
    Everything = 105 => "everything",
    Experience = 106 => "experience",
    Exposure = 107 => "exposure",
    Eyeball = 108 => "eyeball",
    Fate = 109 => "fate",
    Feather = 110 => "feather",
    Feeding = 111 => "feeding",
    Fetch = 112 => "fetch",
    Filibuster = 113 => "filibuster",
    Film = 114 => "film",
    Fire = 115 => "fire",
    Flame = 116 => "flame",
    Flood = 117 => "flood",
    Foreshadow = 118 => "foreshadow",
    Fungus = 119 => "fungus",
    Fury = 120 => "fury",
    Gem = 121 => "gem",
    Ghostform = 122 => "ghostform",
    Glyph = 123 => "glyph",
    Gold = 124 => "gold",
    Gravy = 125 => "gravy",
    Growth = 126 => "growth",
    Harmony = 127 => "harmony",
    Hatchling = 128 => "hatchling",
    Hit = 129 => "hit",
    Hoofprint = 130 => "hoofprint",
    Hope = 131 => "hope",
    Hour = 132 => "hour",
    Hourglass = 133 => "hourglass",
    Impostor = 134 => "impostor",
    Incarnation = 135 => "incarnation",
    Incubation = 136 => "incubation",
    Influence = 137 => "influence",
    Ingenuity = 138 => "ingenuity",
    Ingredient = 139 => "ingredient",
    Intel = 140 => "intel",
    Intervention = 141 => "intervention",
    Invasion = 142 => "invasion",
    Invitation = 143 => "invitation",
    Isolation = 144 => "isolation",
    Judgment = 145 => "judgment",
    Kick = 146 => "kick",
    Knowledge = 147 => "knowledge",
    Landmark = 148 => "landmark",
    Loot = 149 => "loot",
    Luck = 150 => "luck",
    Magnet = 151 => "magnet",
    Matrix = 152 => "matrix",
    Memory = 153 => "memory",
    Midway = 154 => "midway",
    Mine = 155 => "mine",
    Mining = 156 => "mining",
    Muster = 157 => "muster",
    Nest = 158 => "nest",
    Night = 159 => "night",
    Odor = 160 => "odor",
    Omen = 161 => "omen",
    Pain = 162 => "pain",
    Palliation = 163 => "palliation",
    Petal = 164 => "petal",
    Petrification = 165 => "petrification",
    Phyresis = 166 => "phyresis",
    Plan = 167 => "plan",
    Plot = 168 => "plot",
    Point = 169 => "point",
    Polyp = 170 => "polyp",
    Possession = 171 => "possession",
    Pressure = 172 => "pressure",
    Prey = 173 => "prey",
    Promotion = 174 => "promotion",
    Pupa = 175 => "pupa",
    Quest = 176 => "quest",
    Rally = 177 => "rally",
    Rejection = 178 => "rejection",
    Reprieve = 179 => "reprieve",
    Rev = 180 => "rev",
    Ribbon = 181 => "ribbon",
    Ritual = 182 => "ritual",
    Rope = 183 => "rope",
    Rust = 184 => "rust",
    Saurian = 185 => "saurian",
    Scream = 186 => "scream",
    Scroll = 187 => "scroll",
    Shell = 188 => "shell",
    Shred = 189 => "shred",
    Sin = 190 => "sin",
    Skewer = 191 => "skewer",
    Sleep = 192 => "sleep",
    Slime = 193 => "slime",
    Slumber = 194 => "slumber",
    Soot = 195 => "soot",
    Soul = 196 => "soul",
    Spite = 197 => "spite",
    Stash = 198 => "stash",
    Story = 199 => "story",
    Strife = 200 => "strife",
    Study = 201 => "study",
    Style = 202 => "style",
    Supply = 203 => "supply",
    Suspect = 204 => "suspect",
    Takeover = 205 => "takeover",
    Task = 206 => "task",
    Theft = 207 => "theft",
    Tower = 208 => "tower",
    Transformation = 209 => "transformation",
    Trap = 210 => "trap",
    Treasure = 211 => "treasure",
    Unity = 212 => "unity",
    Unlock = 213 => "unlock",
    Velocity = 214 => "velocity",
    Void = 215 => "void",
    Vortex = 216 => "vortex",
    Wage = 217 => "wage",
    Winch = 218 => "winch",
    Wish = 219 => "wish",
    Wreck = 220 => "wreck",
    Training = 221 => "training",
    // Ordinary markers (CR 122.1).
    Acorn = 222 => "acorn",
    Peace = 223 => "peace",
    Valor = 224 => "valor",
    Mannequin = 225 => "mannequin",
    Revival = 226 => "revival",
    Fellowship = 227 => "fellowship",
    // Keyword counters (CR 122.1b).
    Shadow = 228 => "shadow",
    Haste = 229 => "haste",
    // Counters that make a rule of their own (CR 122.1c, 122.1h and 122.1i).
    Shield = 230 => "shield",
    Finality = 231 => "finality",
    Rad = 232 => "rad",
    // Ordinary markers (CR 122.1).
    Aegis = 233 => "aegis",
    Brain = 234 => "brain",
    Cage = 235 => "cage",
    Cell = 236 => "cell",
    Contract = 237 => "contract",
    Croak = 238 => "croak",
    Discovery = 239 => "discovery",
    Duty = 240 => "duty",
    Hatching = 241 => "hatching",
    Manifestation = 242 => "manifestation",
    Necrodermis = 243 => "necrodermis",
    Phylactery = 244 => "phylactery",
    Recording = 245 => "recording",
    Refine = 246 => "refine",
    Silver = 247 => "silver",
    Vow = 248 => "vow",
    Voyage = 249 => "voyage",
    Defense = 250 => "defense",
    // +1/+0 for the creature that the Equipment is attached to (CR 122.1j).
    Hone = 251 => "hone",
    MinusTwoMinusOne = 252 => "-2/-1",
    // Each counter grants a separate triggered ability (CR 122.1b, 702.83).
    Exalted = 253 => "exalted",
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
