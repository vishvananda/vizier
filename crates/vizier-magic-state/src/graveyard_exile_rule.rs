//! "Exile it instead" for a move into a graveyard (rules 614.1a and 614.12a).
//! Pure decoding and replacement metadata owned by `vizier-magic-state`;
//! predicate evaluation delegates to `CharacteristicRules::rule_host()`.

#![forbid(clippy::wildcard_enum_match_arm)]

use std::sync::Arc;

use vizier_content_magic::{
    AbilityDefId, DefinitionCatalog, StaticGraveyardExile, StaticRestriction,
    decode_static_restriction,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::Operation;

use crate::state::{
    CharacteristicRules, CounterBag, CurrentCharacteristics, GameInstanceState, GameInt, MagicState,
};

/// One graveyard replacement of one source, with the facts of the source.
pub struct GraveyardExileRule {
    pub source: ObjectId,
    /// The ability of the rule, when it has an event body.
    pub body: Option<AbilityDefId>,
    pub controller: Option<PlayerId>,
    pub current: Arc<CurrentCharacteristics>,
    pub rule: Box<StaticGraveyardExile>,
}

impl GraveyardExileRule {
    #[must_use]
    pub const fn source(&self) -> ObjectId {
        self.source
    }

    #[must_use]
    pub const fn body(&self) -> Option<AbilityDefId> {
        self.body
    }

    /// The counters that the object has as it arrives in exile.
    #[must_use]
    pub fn counters(&self) -> Option<CounterBag> {
        let (kind, count) = self.rule.counters?;
        Some(
            std::iter::once((
                crate::counter_kind::kind_id(kind),
                GameInt::new(i64::from(count)),
            ))
            .collect(),
        )
    }

    /// The rule of the object itself, which applies wherever the object is.
    #[must_use]
    pub fn of_source_anywhere(&self) -> bool {
        self.rule.of_source_anywhere()
    }
}

/// The graveyard replacements among the abilities that `source` has.
pub fn rules_of<'a>(
    catalog: &'a DefinitionCatalog,
    source: ObjectId,
    current: &'a Arc<CurrentCharacteristics>,
) -> impl Iterator<Item = GraveyardExileRule> + 'a {
    current
        .abilities
        .iter()
        .filter_map(move |id| catalog.ability(*id))
        .flat_map(|ability| {
            let body = ability.programs.event_body.map(|_| ability.id);
            ability
                .programs
                .continuous
                .iter()
                .map(move |program| (body, *program))
        })
        .filter_map(move |(body, id)| Some((body, catalog.program(id)?)))
        .filter(|(_, program)| {
            program
                .operations
                .iter()
                .any(|operation| matches!(operation, Operation::EmitGraveyardExile { .. }))
        })
        .filter_map(move |(body, program)| {
            let Ok(StaticRestriction::GraveyardExile(rule)) = decode_static_restriction(program)
            else {
                return None;
            };
            Some(GraveyardExileRule {
                source,
                body,
                controller: current.controller,
                current: current.clone(),
                rule,
            })
        })
}

/// Whether `current` puts its own object into its owner's library instead of
/// dying, and if so whether on the bottom.
#[must_use]
pub fn dying_to_library(
    catalog: &DefinitionCatalog,
    current: &CurrentCharacteristics,
) -> Option<bool> {
    current
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .flat_map(|ability| ability.programs.continuous.iter().copied())
        .filter_map(|id| catalog.program(id))
        .find_map(|program| match decode_static_restriction(program) {
            Ok(StaticRestriction::DyingSourceToLibrary { bottom }) => Some(bottom),
            _ => None,
        })
}

/// Whether `current` reveals and shuffles itself into its owner's library
/// instead of being put into a graveyard from anywhere.
#[must_use]
pub fn source_to_library_shuffled(
    catalog: &DefinitionCatalog,
    current: &CurrentCharacteristics,
) -> bool {
    current
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .flat_map(|ability| ability.programs.continuous.iter().copied())
        .filter_map(|id| catalog.program(id))
        .any(|program| {
            matches!(
                decode_static_restriction(program),
                Ok(StaticRestriction::SourceToLibraryShuffled)
            )
        })
}

/// Whether `current` exiles itself instead of leaving the battlefield to any
/// other zone (rules 614.1a and 614.6).
#[must_use]
pub fn source_leaves_battlefield_exile(
    catalog: &DefinitionCatalog,
    current: &CurrentCharacteristics,
) -> bool {
    current
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .flat_map(|ability| ability.programs.continuous.iter().copied())
        .filter_map(|id| catalog.program(id))
        .any(|program| {
            matches!(
                decode_static_restriction(program),
                Ok(StaticRestriction::SourceLeavesBattlefieldExile)
            )
        })
}

/// The object that would go to a graveyard.
pub struct Moving<'a> {
    pub state: &'a MagicState,
    pub catalog: &'a DefinitionCatalog,
    pub rules: &'a CharacteristicRules,
    pub game: &'a GameInstanceState,
    pub object: ObjectId,
    pub current: &'a CurrentCharacteristics,
    pub on_battlefield: bool,
    /// Not a token and not a copy of a spell.
    pub is_card: bool,
}

impl Moving<'_> {
    /// Whether `rule` exiles the object instead. `None` is a fact that the
    /// predicate needs and the state does not have.
    #[must_use]
    pub fn exiled_by(&self, rule: &GraveyardExileRule) -> Option<bool> {
        let facts = &rule.rule;
        if (facts.cards_only && !self.is_card) || (facts.from_battlefield && !self.on_battlefield) {
            return Some(false);
        }
        if facts.predicate.is_none() {
            return Some(true);
        }
        let host = self.rules.rule_host()?;
        host.graveyard_exile_matches(
            self.state,
            self.catalog,
            self.game,
            rule,
            self.object,
            self.current,
            self.on_battlefield,
            self.is_card,
        )
    }
}
