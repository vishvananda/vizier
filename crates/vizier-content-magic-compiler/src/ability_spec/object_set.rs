use crate::PermanentType;

pub use vizier_rules::ObjectRelationKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectSetOperand {
    AnnouncedTargets,
    Region(Box<ObjectSetSelector>),
    Before(u32),
    After(u32),
    InRegion {
        objects: Box<Self>,
        region: vizier_rules::RegionKind,
    },
}

impl ObjectSetOperand {
    pub(crate) fn region_selector(&self) -> Option<&ObjectSetSelector> {
        match self {
            Self::Region(selector) => Some(selector),
            Self::InRegion { objects, .. } => objects.region_selector(),
            Self::AnnouncedTargets | Self::Before(_) | Self::After(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectRecipient {
    Target,
    /// The distinct objects in all surviving announced target groups.
    AnnouncedTargets,
    /// The object captured by the triggering event, independent of the source.
    TriggerEventObject,
    Source,
    /// Every battlefield creature except the damage source incarnation.
    OtherCreatures,
    AdditionalCostObject,
    AttachedObject,
    AbilityController,
    /// The controller of the permanent that granted this ability.
    GrantingSourceController,
    /// Every player, visited in turn order when resolving the effect.
    AllPlayers,
    /// An object-set controller relation; the player parameter remains the ability controller.
    OpponentsOfAbilityController,
    /// An object-set relation that includes teammates controlled by another player.
    NotAbilityController,
    SubjectController,
    TriggerEventPlayer,
    /// The object that caused this trigger, independent of later attachment changes.
    ActivePlayer,
    TargetController,
    ChosenPlayer {
        slot: u16,
    },
    ResolutionObject {
        index: u16,
    },
    TargetCannotBePreventedOrRedirectedIfCreature,
}

impl crate::EffectSpec {
    pub(crate) fn uses_announced_target_set(&self) -> bool {
        matches!(
            self,
            Self::SetTapped {
                recipient: EffectRecipient::AnnouncedTargets,
                ..
            } | Self::DestroyObject {
                recipient: EffectRecipient::AnnouncedTargets,
                ..
            } | Self::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
                recipient: EffectRecipient::AnnouncedTargets,
                ..
            })
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectNumericValue {
    Power,
    ManaValue,
    Toughness,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectSetExtremum {
    LeastPower,
}

/// The turn-history predicate applied after ordinary permanent-set filters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectSetTapHistory {
    Any,
    ForAbilityThisTurn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectPlayer {
    TriggerEventPlayer,
    SourceOwner,
    AbilityController,
    Target,
    OpponentOfAbilityController,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectSetSelector {
    pub color: Option<crate::PermanentSetColor>,
    pub color_negated: bool,
    pub region: vizier_rules::RegionKind,
    pub region_owner: Option<EffectPlayer>,
    pub permanent_types: Vec<PermanentType>,
    pub controller: Option<EffectRecipient>,
    pub owner: Option<EffectPlayer>,
    pub required_subtypes: Vec<String>,
    pub excluded_subtypes: Vec<String>,
    pub excluded_keywords: Vec<crate::GrantedKeyword>,
    pub nontoken: bool,
    pub tapped: Option<bool>,
    pub tap_history: ObjectSetTapHistory,
    pub original_expansion: Option<crate::ExpansionCode>,
    pub exclude_source: bool,
}

/// An effect that consumes a resolution-time count or its scaled value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectCountConsumer {
    Draw,
    DamageTarget,
    MillTarget,
    GainLife {
        to_target: bool,
    },
    CreateTokens {
        token: Box<crate::TokenSpec>,
    },
    ModifyPowerToughness {
        toughness: ObjectCountAmount,
        recipient: EffectRecipient,
    },
}

/// A resolution-time count of a bounded selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectCount {
    Battlefield {
        selection: ObjectSetSelector,
        comparison: Option<ObjectCountComparison>,
        names: Option<vizier_content_magic::bound_library_search::NameFilter>,
    },
    PlayerCards {
        region: vizier_rules::RegionKind,
        owner: EffectPlayer,
        card_types: Vec<vizier_content_magic::RegionCardType>,
        names: Option<vizier_content_magic::bound_library_search::NameFilter>,
    },
    AllGraveyardCards {
        owned_by_controller: bool,
        card_types: Vec<vizier_content_magic::RegionCardType>,
        names: Option<vizier_content_magic::bound_library_search::NameFilter>,
    },
    SharedCards {
        region: vizier_rules::RegionKind,
        owned_by_controller: bool,
        card_types: Vec<vizier_content_magic::RegionCardType>,
        names: Option<vizier_content_magic::bound_library_search::NameFilter>,
    },
    ControllerHandSize,
    TransitionBefore {
        result: u32,
        selection: Box<ObjectSetSelector>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectCountAmount {
    Constant(u32),
    Count(Box<ObjectCount>),
    Add(Box<Self>, Box<Self>),
    Scaled(Box<Self>, std::num::NonZeroU32),
    Divided {
        numerator: Box<Self>,
        divisor: std::num::NonZeroU32,
        rounding: vizier_rules::IntegerDivisionRounding,
    },
    Negated(Box<Self>),
}

impl ObjectCountAmount {
    pub(crate) fn any_count(&self, matches: impl Fn(&ObjectCount) -> bool) -> bool {
        self.match_count(&matches)
    }

    pub(crate) fn collect_card_names<'a>(&'a self, names: &mut Vec<&'a str>) {
        match self {
            Self::Constant(_) => {}
            Self::Count(count) => {
                let filter = match count.as_ref() {
                    ObjectCount::Battlefield { names, .. }
                    | ObjectCount::PlayerCards { names, .. }
                    | ObjectCount::AllGraveyardCards { names, .. }
                    | ObjectCount::SharedCards { names, .. } => names.as_ref(),
                    ObjectCount::ControllerHandSize | ObjectCount::TransitionBefore { .. } => None,
                };
                if let Some(filter) = filter {
                    names.extend(filter.names.iter().map(String::as_str));
                }
            }
            Self::Add(left, right) => {
                left.collect_card_names(names);
                right.collect_card_names(names);
            }
            Self::Scaled(amount, _)
            | Self::Divided {
                numerator: amount, ..
            }
            | Self::Negated(amount) => amount.collect_card_names(names),
        }
    }

    fn match_count(&self, matches: &impl Fn(&ObjectCount) -> bool) -> bool {
        match self {
            Self::Constant(_) => false,
            Self::Count(count) => matches(count),
            Self::Add(left, right) => left.match_count(matches) || right.match_count(matches),
            Self::Scaled(amount, _)
            | Self::Divided {
                numerator: amount, ..
            }
            | Self::Negated(amount) => amount.match_count(matches),
        }
    }
}

impl ObjectCount {
    pub(crate) fn uses_player_target(&self) -> bool {
        matches!(self, Self::Battlefield { selection, .. }
            if selection.controller == Some(EffectRecipient::Target))
            || matches!(self, Self::TransitionBefore { selection, .. }
                if selection.controller == Some(EffectRecipient::Target))
            || matches!(
                self,
                Self::PlayerCards {
                    owner: EffectPlayer::Target,
                    ..
                }
            )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectCountComparison {
    pub property: ObjectNumericValue,
    pub comparison: vizier_rules::IntegerComparison,
    pub value: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelatedObjectSetSelector {
    pub subject: EffectRecipient,
    pub relation: ObjectRelationKind,
    pub filters: Vec<ObjectSetFilter>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectSetFilter {
    BlockedOnlyByThisCombat { blocker: EffectRecipient },
    BlockingThisCombat,
    WithCardType(crate::PermanentType),
    WithoutSubtype(String),
}

/// A selected scalar object or objects reached through a typed relation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectSetSelection {
    Single(EffectRecipient),
    Related(RelatedObjectSetSelector),
}
