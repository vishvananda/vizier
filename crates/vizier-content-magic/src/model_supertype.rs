#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Supertype {
    Snow,
    Legendary,
    Basic,
    Ongoing,
    World,
}

impl Supertype {
    pub const ALL: [Self; 5] = [
        Self::Snow,
        Self::Legendary,
        Self::Basic,
        Self::Ongoing,
        Self::World,
    ];

    #[must_use]
    pub const fn oracle_name(self) -> &'static str {
        match self {
            Self::Snow => "Snow",
            Self::Legendary => "Legendary",
            Self::Basic => "Basic",
            Self::Ongoing => "Ongoing",
            Self::World => "World",
        }
    }

    #[must_use]
    pub const fn runtime_tag(self) -> i64 {
        match self {
            Self::Snow => 1,
            Self::Legendary => 2,
            Self::Basic => 3,
            Self::Ongoing => 4,
            Self::World => 5,
        }
    }

    #[must_use]
    pub const fn from_runtime_tag(tag: i64) -> Option<Self> {
        match tag {
            1 => Some(Self::Snow),
            2 => Some(Self::Legendary),
            3 => Some(Self::Basic),
            4 => Some(Self::Ongoing),
            5 => Some(Self::World),
            _ => None,
        }
    }
}
