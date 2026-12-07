use crate::BasicLandType;

/// The land subtype vocabulary in CR 205.3i, including types absent from a pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum LandType {
    Plains = 1,
    Island = 2,
    Swamp = 3,
    Mountain = 4,
    Forest = 5,
    Cave = 6,
    Desert = 7,
    Gate = 8,
    Lair = 9,
    Locus = 10,
    Mine = 11,
    Planet = 12,
    PowerPlant = 13,
    Sphere = 14,
    Tower = 15,
    Town = 16,
    Urzas = 17,
}

impl LandType {
    pub const ALL: [Self; 17] = [
        Self::Plains,
        Self::Island,
        Self::Swamp,
        Self::Mountain,
        Self::Forest,
        Self::Cave,
        Self::Desert,
        Self::Gate,
        Self::Lair,
        Self::Locus,
        Self::Mine,
        Self::Planet,
        Self::PowerPlant,
        Self::Sphere,
        Self::Tower,
        Self::Town,
        Self::Urzas,
    ];

    #[must_use]
    pub const fn tag(self) -> u8 {
        self as u8
    }

    #[must_use]
    pub fn from_tag(tag: u8) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|land_type| land_type.tag() == tag)
    }

    #[must_use]
    pub fn from_runtime_tag(tag: i64) -> Option<Self> {
        Self::from_tag(u8::try_from(tag).ok()?)
    }

    #[must_use]
    pub const fn oracle_name(self) -> &'static str {
        match self {
            Self::Plains => "Plains",
            Self::Island => "Island",
            Self::Swamp => "Swamp",
            Self::Mountain => "Mountain",
            Self::Forest => "Forest",
            Self::Cave => "Cave",
            Self::Desert => "Desert",
            Self::Gate => "Gate",
            Self::Lair => "Lair",
            Self::Locus => "Locus",
            Self::Mine => "Mine",
            Self::Planet => "Planet",
            Self::PowerPlant => "Power-Plant",
            Self::Sphere => "Sphere",
            Self::Tower => "Tower",
            Self::Town => "Town",
            Self::Urzas => "Urza's",
        }
    }

    #[must_use]
    pub fn from_oracle_name(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|land_type| land_type.oracle_name() == value)
    }
}

impl From<BasicLandType> for LandType {
    fn from(value: BasicLandType) -> Self {
        match value {
            BasicLandType::Plains => Self::Plains,
            BasicLandType::Island => Self::Island,
            BasicLandType::Swamp => Self::Swamp,
            BasicLandType::Mountain => Self::Mountain,
            BasicLandType::Forest => Self::Forest,
        }
    }
}

#[must_use]
pub fn is_land_subtype(value: &str) -> bool {
    LandType::from_oracle_name(value).is_some()
}
