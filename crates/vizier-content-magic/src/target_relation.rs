//! A relation that a target group states, beside the condition of each
//! target (rules 115.3 and 601.2c).

/// The characteristic that a total limit sums.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetTotal {
    Power,
    Toughness,
    ManaValue,
}

/// The most that a total can be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetLimit<I> {
    Constant(i32),
    /// The chosen X or a computed number, read as the targets are chosen.
    Input(I),
}

/// How the targets of one group relate. The engine reads it over the chosen
/// targets when they are announced and again as the ability resolves
/// (rule 608.2b).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetRelation<I> {
    DifferentNames,
    DifferentControllers,
    DifferentOwners,
    DifferentManaValues,
    DifferentPowers,
    /// All share one card type.
    SharedCardType,
    /// All share one creature type.
    SharedCreatureType,
    /// Each takes a card type of its own.
    OneOfEachCardType,
    TotalAtMost {
        property: TargetTotal,
        limit: TargetLimit<I>,
    },
    /// "Another target": none is a target of the named earlier group.
    OtherThanTargets {
        target_group: u16,
    },
    /// The group holds exactly the number that the input reads as the
    /// targets are chosen (rules 601.2b and 601.2c): "X target creatures".
    ExactCount(I),
    /// Add one target to the printed minimum for each multikicker election
    /// (rules 601.2b–c and 702.33). Only announcement checks this count.
    AdditionalPerKick,
    /// "That player controls": each is controlled by the player that the
    /// named earlier group chose, or by the controller of the permanent that
    /// it chose.
    ControlledByTargetPlayer {
        target_group: u16,
    },
    /// "Shares a card type with it": each shares a type with the target of
    /// the named earlier group. With `permanent`, only a permanent type
    /// counts, which kindred is not (rule 110.4).
    SharesTypeWithTargets {
        target_group: u16,
        permanent: bool,
        /// "Shares one of those types": only these permanent types count,
        /// one bit for each in [`PermanentType`] order. Zero counts all.
        listed: u8,
    },
    /// "Attached to that creature": each is attached to the target of the
    /// named earlier group.
    AttachedToTargets {
        target_group: u16,
    },
    /// Each takes a color of its own: "up to one card of each color". A
    /// colorless object takes none.
    OneOfEachColor,
    /// "Who controls more creatures than you do as you activate this
    /// ability": the test of the player that the relation wraps is made as
    /// the target is chosen (rule 602.2b). As the ability resolves the
    /// target only has to be an opponent still (rule 608.2b).
    AtAnnouncement,
    /// "With equal or lesser mana value": the number of each is no greater
    /// than that of the target of the named earlier group.
    AtMostTargets {
        target_group: u16,
        number: TargetTotal,
    },
}

impl<I> TargetRelation<I> {
    /// The tag that both the content bytes and the hashes write first.
    #[must_use]
    pub const fn tag(&self) -> u8 {
        match self {
            Self::DifferentNames => 1,
            Self::DifferentControllers => 2,
            Self::DifferentOwners => 3,
            Self::DifferentManaValues => 4,
            Self::DifferentPowers => 5,
            Self::SharedCardType => 6,
            Self::SharedCreatureType => 7,
            Self::OneOfEachCardType => 8,
            Self::TotalAtMost { .. } => 9,
            Self::OtherThanTargets { .. } => 10,
            Self::ExactCount(_) => 11,
            Self::AdditionalPerKick => 56,
            Self::ControlledByTargetPlayer { .. } => 12,
            Self::SharesTypeWithTargets {
                listed: 0,
                permanent: false,
                ..
            } => 13,
            Self::SharesTypeWithTargets {
                listed: 0,
                permanent: true,
                ..
            } => 14,
            Self::SharesTypeWithTargets { .. } => 35,
            Self::AttachedToTargets { .. } => 15,
            Self::OneOfEachColor => 16,
            Self::AtAnnouncement => 17,
            Self::AtMostTargets { .. } => 55,
        }
    }

    /// The relation of a tag that states no operand.
    #[must_use]
    pub const fn plain(tag: u8) -> Option<Self> {
        Some(match tag {
            1 => Self::DifferentNames,
            2 => Self::DifferentControllers,
            3 => Self::DifferentOwners,
            4 => Self::DifferentManaValues,
            5 => Self::DifferentPowers,
            6 => Self::SharedCardType,
            7 => Self::SharedCreatureType,
            8 => Self::OneOfEachCardType,
            16 => Self::OneOfEachColor,
            17 => Self::AtAnnouncement,
            56 => Self::AdditionalPerKick,
            _ => return None,
        })
    }

    /// The input that a total limit reads.
    #[must_use]
    pub const fn input(&self) -> Option<&I> {
        match self {
            Self::TotalAtMost {
                limit: TargetLimit::Input(input),
                ..
            }
            | Self::ExactCount(input) => Some(input),
            Self::TotalAtMost {
                limit: TargetLimit::Constant(_),
                ..
            }
            | Self::AdditionalPerKick
            | Self::DifferentNames
            | Self::DifferentControllers
            | Self::DifferentOwners
            | Self::DifferentManaValues
            | Self::DifferentPowers
            | Self::SharedCardType
            | Self::SharedCreatureType
            | Self::OneOfEachCardType
            | Self::OtherThanTargets { .. }
            | Self::ControlledByTargetPlayer { .. }
            | Self::SharesTypeWithTargets { .. }
            | Self::AttachedToTargets { .. }
            | Self::OneOfEachColor
            | Self::AtAnnouncement
            | Self::AtMostTargets { .. } => None,
        }
    }

    /// The same relation over another input type.
    ///
    /// # Errors
    /// Returns the error of `map`.
    pub fn try_map<J, E>(
        &self,
        map: impl FnOnce(&I) -> Result<J, E>,
    ) -> Result<TargetRelation<J>, E> {
        Ok(match self {
            Self::DifferentNames => TargetRelation::DifferentNames,
            Self::DifferentControllers => TargetRelation::DifferentControllers,
            Self::DifferentOwners => TargetRelation::DifferentOwners,
            Self::DifferentManaValues => TargetRelation::DifferentManaValues,
            Self::DifferentPowers => TargetRelation::DifferentPowers,
            Self::SharedCardType => TargetRelation::SharedCardType,
            Self::SharedCreatureType => TargetRelation::SharedCreatureType,
            Self::OneOfEachCardType => TargetRelation::OneOfEachCardType,
            Self::OneOfEachColor => TargetRelation::OneOfEachColor,
            Self::AtAnnouncement => TargetRelation::AtAnnouncement,
            Self::TotalAtMost { property, limit } => TargetRelation::TotalAtMost {
                property: *property,
                limit: match limit {
                    TargetLimit::Constant(limit) => TargetLimit::Constant(*limit),
                    TargetLimit::Input(input) => TargetLimit::Input(map(input)?),
                },
            },
            Self::OtherThanTargets { target_group } => TargetRelation::OtherThanTargets {
                target_group: *target_group,
            },
            Self::ExactCount(input) => TargetRelation::ExactCount(map(input)?),
            Self::AdditionalPerKick => TargetRelation::AdditionalPerKick,
            Self::ControlledByTargetPlayer { target_group } => {
                TargetRelation::ControlledByTargetPlayer {
                    target_group: *target_group,
                }
            }
            Self::SharesTypeWithTargets {
                target_group,
                permanent,
                listed,
            } => TargetRelation::SharesTypeWithTargets {
                target_group: *target_group,
                permanent: *permanent,
                listed: *listed,
            },
            Self::AttachedToTargets { target_group } => TargetRelation::AttachedToTargets {
                target_group: *target_group,
            },
            Self::AtMostTargets {
                target_group,
                number,
            } => TargetRelation::AtMostTargets {
                target_group: *target_group,
                number: *number,
            },
        })
    }
}

impl TargetTotal {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Power => 1,
            Self::Toughness => 2,
            Self::ManaValue => 3,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        Some(match tag {
            1 => Self::Power,
            2 => Self::Toughness,
            3 => Self::ManaValue,
            _ => return None,
        })
    }
}

impl crate::TargetPredicate {
    /// The predicate of each target, without what the group states about
    /// the targets together.
    #[must_use]
    pub fn individual(&self) -> &Self {
        let mut predicate = self;
        while let Self::SameController(inner)
        | Self::SameOwner(inner)
        | Self::Related { inner, .. }
        | Self::UpToCount { inner, .. } = predicate
        {
            predicate = inner;
        }
        predicate
    }
}
