//! The zones whose objects a static ability describes (rules 113.6 and 613.1).

#![forbid(clippy::wildcard_enum_match_arm)]

/// A set of zones. A phased-out permanent is in none of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StaticZones(u8);

impl StaticZones {
    pub const GRAVEYARD: Self = Self(1);
    pub const HAND: Self = Self(1 << 1);
    pub const LIBRARY: Self = Self(1 << 2);
    pub const EXILE: Self = Self(1 << 3);
    pub const STACK: Self = Self(1 << 4);
    pub const COMMAND: Self = Self(1 << 5);
    pub const BATTLEFIELD: Self = Self(1 << 6);
    /// Each zone that a card can be in other than the battlefield.
    pub const OFF_BATTLEFIELD: Self = Self(0b11_1111);

    const ALL: u8 = 0b111_1111;

    /// The set with these bits, or `None` when it is empty or has a bit of
    /// no zone.
    #[must_use]
    pub const fn from_bits(bits: u8) -> Option<Self> {
        if bits == 0 || bits & !Self::ALL != 0 {
            None
        } else {
            Some(Self(bits))
        }
    }

    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Whether the set names a zone other than the battlefield.
    #[must_use]
    pub const fn leaves_the_battlefield(self) -> bool {
        self.0 & Self::OFF_BATTLEFIELD.0 != 0
    }
}

/// Which objects of the zones are described.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StaticZoneSubject {
    /// Each object, with tokens and copies of spells.
    Objects,
    /// Cards only (rule 108.2).
    Cards,
    /// The source alone, as its own text describes it.
    Source,
}

impl StaticZoneSubject {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Objects => 1,
            Self::Cards => 2,
            Self::Source => 3,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Objects),
            2 => Some(Self::Cards),
            3 => Some(Self::Source),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StaticZoneDomain {
    pub zones: StaticZones,
    pub subject: StaticZoneSubject,
}

impl StaticZoneDomain {
    /// Whether the domain describes an object of `zone`. `card` says that the
    /// object is a card, and `source` that it is the source itself.
    #[must_use]
    pub const fn admits(self, zone: StaticZones, card: bool, source: bool) -> bool {
        let subject = match self.subject {
            StaticZoneSubject::Objects => true,
            StaticZoneSubject::Cards => card,
            StaticZoneSubject::Source => source,
        };
        subject && self.zones.contains(zone)
    }
}

impl super::StaticObjectRelation {
    /// The zone domain of a relation that names one.
    #[must_use]
    pub const fn zone_domain(self) -> Option<StaticZoneDomain> {
        match self {
            Self::InZones(domain) => Some(domain),
            Self::Any
            | Self::Source
            | Self::OtherThanSource
            | Self::Token
            | Self::OtherTokenThanSource
            | Self::Nontoken
            | Self::OtherNontokenThanSource
            | Self::AttachedToSource
            | Self::ChosenCreatureType
            | Self::PairedWithSource
            | Self::ChosenObject
            | Self::EnchantedByAnyAura
            | Self::EquippedByAnyEquipment
            | Self::SpellsCastBySourceController(_)
            | Self::CardsInSourceControllerGraveyard
            | Self::ChosenColor => None,
        }
    }

    /// Whether the relation describes no object other than the source.
    #[must_use]
    pub const fn describes_source_alone(self) -> bool {
        matches!(
            self,
            Self::Source
                | Self::InZones(StaticZoneDomain {
                    subject: StaticZoneSubject::Source,
                    ..
                })
        )
    }
}
