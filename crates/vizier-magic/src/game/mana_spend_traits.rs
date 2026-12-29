//! What restricted mana can read about the spell being cast or the source of
//! the ability being activated (CR 106.6, 601.2h), and whether it has one
//! quality that a spending term names.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::{ops::Deref, sync::Arc};

use crate::state::CurrentCharacteristics;
use vizier_content_magic::{
    CardTypeId, ColorSet, KeywordAbilityId, ManaColor, ManaSpendFact, ManaSpendQuality,
    ManaSpendSubjectFact, SpellManaSource, SubtypeId, SupertypeId, TypeLine, TypeList,
};

/// What only a spell being cast has, read as its costs are paid (601.2f-h).
/// An ability's source keeps the defaults, so none of these permits it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each field is one fact that a spending restriction can test"
)]
pub(in crate::game) struct SpellFacts {
    /// With the chosen value of X (202.3e).
    pub(in crate::game) mana_value: Option<i64>,
    /// Its mana cost has {X}.
    pub(in crate::game) variable_cost: bool,
    /// Its X is not chosen yet. The choice precedes payment (601.2b before
    /// 601.2h), so some election can still meet any mana value bound.
    pub(in crate::game) x_open: bool,
    pub(in crate::game) without_abilities: bool,
    /// The commander of the player who casts it.
    pub(in crate::game) commander: bool,
    /// What the spell says of the mana that pays for it.
    pub(in crate::game) paid_only_with: Option<SpellManaSource>,
}

/// What is known of one payment beside the characteristics. A fact that no
/// reader set is unknown, so that neither it nor its negation holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::game) struct SubjectFacts {
    known: u16,
    holds: u16,
}

impl SubjectFacts {
    pub(in crate::game) fn set(&mut self, fact: ManaSpendSubjectFact, value: bool) {
        let bit = 1_u16 << (fact.tag() - 1);
        self.known |= bit;
        if value {
            self.holds |= bit;
        } else {
            self.holds &= !bit;
        }
    }

    pub(in crate::game) fn get(self, fact: ManaSpendSubjectFact) -> Option<bool> {
        let bit = 1_u16 << (fact.tag() - 1);
        (self.known & bit != 0).then_some(self.holds & bit != 0)
    }
}

/// A changeling has every creature type and payment search builds and clones
/// spend kinds for each source it weighs, so the subtypes are shared.
#[derive(Debug, Clone)]
pub(in crate::game) enum SpendSubtypes {
    None,
    /// Those of an object as it is now.
    Current(Arc<CurrentCharacteristics>),
    /// Those of a spell whose types the object does not show yet.
    Chosen(Arc<TypeList<SubtypeId>>),
}

impl Deref for SpendSubtypes {
    type Target = [SubtypeId];

    fn deref(&self) -> &Self::Target {
        match self {
            Self::None => &[],
            Self::Current(current) => current.type_line.subtypes.as_slice(),
            Self::Chosen(subtypes) => subtypes.as_slice(),
        }
    }
}

impl PartialEq for SpendSubtypes {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl Eq for SpendSubtypes {}

impl From<Vec<SubtypeId>> for SpendSubtypes {
    fn from(subtypes: Vec<SubtypeId>) -> Self {
        Self::Chosen(Arc::new(subtypes.into()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) struct SpendTraits {
    /// For an ability, those of a source that is a permanent or, for
    /// alternatives over sources in any zone, of the source card.
    pub(in crate::game) card_types: TypeList<CardTypeId>,
    pub(in crate::game) subtypes: SpendSubtypes,
    pub(in crate::game) supertypes: TypeList<SupertypeId>,
    /// `None` when there are no characteristics to read, so that an unknown
    /// object is never taken to be colorless.
    pub(in crate::game) colors: Option<ColorSet>,
    /// Whether an ability's source is on the battlefield. Unused for spells.
    pub(in crate::game) permanent: bool,
    pub(in crate::game) spell: SpellFacts,
    /// What predicate terms read.
    pub(in crate::game) subject: SubjectFacts,
}

/// Card types alone, with no other known characteristics.
impl From<Vec<CardTypeId>> for SpendTraits {
    fn from(card_types: Vec<CardTypeId>) -> Self {
        Self {
            card_types: card_types.into(),
            subtypes: SpendSubtypes::None,
            supertypes: TypeList::default(),
            colors: None,
            permanent: true,
            spell: SpellFacts::default(),
            subject: SubjectFacts::default(),
        }
    }
}

impl SpendTraits {
    /// A spell's chosen characteristics, which the object does not show yet.
    pub(in crate::game) fn of(type_line: TypeLine, colors: ColorSet) -> Self {
        Self {
            card_types: type_line.card_types,
            subtypes: SpendSubtypes::Chosen(Arc::new(type_line.subtypes)),
            supertypes: type_line.supertypes,
            colors: Some(colors),
            permanent: true,
            spell: SpellFacts::default(),
            subject: SubjectFacts::default(),
        }
    }

    pub(in crate::game) fn current(current: Arc<CurrentCharacteristics>) -> Self {
        Self {
            card_types: current.type_line.card_types.clone(),
            supertypes: current.type_line.supertypes.clone(),
            colors: Some(current.colors),
            permanent: true,
            spell: SpellFacts::default(),
            subject: SubjectFacts::default(),
            subtypes: SpendSubtypes::Current(current),
        }
    }

    pub(in crate::game) fn unknown() -> Self {
        Self::from(Vec::new())
    }

    /// Whether the characteristics read from the object, if any, have no
    /// ability.
    pub(in crate::game) fn current_without_abilities(&self) -> bool {
        match &self.subtypes {
            SpendSubtypes::Current(current) => {
                current.abilities.is_empty() && current.keywords.is_empty()
            }
            SpendSubtypes::None | SpendSubtypes::Chosen(_) => true,
        }
    }

    /// A keyword of the object as it is now, one that was granted included.
    pub(in crate::game) fn current_has_keyword(&self, keyword: KeywordAbilityId) -> bool {
        match &self.subtypes {
            SpendSubtypes::Current(current) => current.keywords.contains(&keyword),
            SpendSubtypes::None | SpendSubtypes::Chosen(_) => false,
        }
    }

    fn has_fact(&self, fact: ManaSpendFact) -> bool {
        match fact {
            ManaSpendFact::ExactColorCount(count) => self
                .colors
                .is_some_and(|colors| colors.bits().count_ones() == u32::from(count)),
            ManaSpendFact::ManaValueAtLeast(bound) => {
                self.spell.x_open
                    || self
                        .spell
                        .mana_value
                        .is_some_and(|value| value >= i64::from(bound))
            }
            ManaSpendFact::VariableCost => self.spell.variable_cost,
            ManaSpendFact::NoAbilities => self.spell.without_abilities,
            ManaSpendFact::Commander => self.spell.commander,
            // A unit carries the chosen subtype itself. With none chosen, it
            // permits nothing.
            ManaSpendFact::ChosenCreatureType => false,
        }
    }

    /// Whether the spell or source has the quality.
    pub(in crate::game) fn has(&self, quality: ManaSpendQuality) -> bool {
        match quality {
            ManaSpendQuality::Any => true,
            ManaSpendQuality::Fact(fact) => self.has_fact(fact),
            ManaSpendQuality::CardType(kind) => self.card_types.contains(&kind),
            ManaSpendQuality::Subtype(kind) => self.subtypes.contains(&kind),
            ManaSpendQuality::Supertype(kind) => self.supertypes.contains(&kind),
            ManaSpendQuality::Color(color) => {
                self.colors.is_some_and(|colors| colors.contains(color))
            }
            ManaSpendQuality::Colorless => self.colors.is_some_and(|colors| colors.bits() == 0),
            ManaSpendQuality::Multicolored => self.colors.is_some_and(|colors| {
                ManaColor::ALL
                    .into_iter()
                    .filter(|color| colors.contains(*color))
                    .nth(1)
                    .is_some()
            }),
        }
    }
}
