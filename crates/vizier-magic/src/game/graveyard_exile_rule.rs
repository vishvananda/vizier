//! "Exile it instead" for a move into a graveyard (rules 614.1a and 614.12a).
//! The predicate of a rule reads the moving object as it is before the move.
//! A move batch derives each permanent's rules once and tests each rule once
//! against each object that would go to a graveyard.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityDefId, BasicLandType, ColorSet, DamageRuleInput, DefinitionCatalog, GrantedKeyword,
    RegionCardType, StaticGraveyardExile, StaticRestriction, SubtypeId, Supertype,
    decode_static_restriction,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{Operation, RegionKind};

use super::evaluator::{PredicateInput, RuntimeQueries, predicate_holds};
use crate::state::{
    CurrentCharacteristics, GameInstanceState, MagicState, ObjectLocation, ObjectReference,
    TargetRef,
};

/// One graveyard replacement of one source, with the facts of the source.
pub(crate) struct GraveyardExileRule {
    source: ObjectId,
    /// The ability of the rule, when it has an event body.
    body: Option<AbilityDefId>,
    controller: Option<PlayerId>,
    current: std::sync::Arc<CurrentCharacteristics>,
    rule: Box<StaticGraveyardExile>,
}

impl GraveyardExileRule {
    pub(crate) const fn source(&self) -> ObjectId {
        self.source
    }

    pub(crate) const fn body(&self) -> Option<AbilityDefId> {
        self.body
    }

    /// The counters that the object has as it arrives in exile.
    pub(crate) fn counters(&self) -> Option<crate::state::CounterBag> {
        let (kind, count) = self.rule.counters?;
        Some(
            std::iter::once((
                super::counter_kind::kind_id(kind),
                crate::state::GameInt::new(i64::from(count)),
            ))
            .collect(),
        )
    }

    /// The rule of the object itself, which applies wherever the object is.
    pub(crate) fn of_source_anywhere(&self) -> bool {
        self.rule.of_source_anywhere()
    }
}

/// The graveyard replacements among the abilities that `source` has.
pub(crate) fn rules_of<'a>(
    catalog: &'a DefinitionCatalog,
    source: ObjectId,
    current: &'a std::sync::Arc<CurrentCharacteristics>,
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
pub(crate) fn dying_to_library(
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
pub(crate) fn source_to_library_shuffled(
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
pub(crate) fn source_leaves_battlefield_exile(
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

/// The owners whose libraries must be shuffled after `batch` commits because
/// a graveyard-bound move was rewritten by `SourceToLibraryShuffled`.
pub(crate) fn shuffled_library_owners(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &crate::state::CharacteristicRules,
    original: &[crate::state::ZoneChangeRequest],
    batch: &crate::state::ZoneChangeBatch,
) -> Result<Vec<PlayerId>, super::EngineFault> {
    if !catalog.programs.replaces_graveyard_moves() {
        return Ok(Vec::new());
    }
    let Some(instance) = state.instances.get(batch.game) else {
        return Ok(Vec::new());
    };
    let mut owners = std::collections::BTreeSet::new();
    for request in original {
        let crate::state::ZoneDestination::Move { game, location, .. } = &request.destination
        else {
            continue;
        };
        if *game != batch.game
            || instance
                .regions
                .get(location.region)
                .is_none_or(|region| region.kind != crate::state::ZoneKind::Graveyard)
        {
            continue;
        }
        let Some(transition) = batch
            .transitions
            .iter()
            .find(|transition| transition.old_object == request.object)
        else {
            continue;
        };
        let Some(destination) = transition
            .successors
            .first()
            .and_then(|successor| instance.regions.get(successor.to.location.region))
        else {
            continue;
        };
        let crate::state::RegionScope::Player(owner) = destination.scope else {
            continue;
        };
        if destination.kind != crate::state::ZoneKind::Library {
            continue;
        }
        let current =
            crate::state::derive_characteristics_shared(state, catalog, rules, request.object)
                .map_err(|_| super::EngineFault::Characteristics)?;
        if source_to_library_shuffled(catalog, &current) {
            owners.insert(owner);
        }
    }
    Ok(owners.into_iter().collect())
}

/// The object that would go to a graveyard. Each query is about it; every
/// other query is unknown, and the decoder refuses a predicate that would ask
/// one.
pub(crate) struct Moving<'a> {
    pub(crate) state: &'a MagicState,
    pub(crate) catalog: &'a DefinitionCatalog,
    pub(crate) game: &'a GameInstanceState,
    pub(crate) object: ObjectId,
    pub(crate) current: &'a CurrentCharacteristics,
    pub(crate) on_battlefield: bool,
    /// Not a token and not a copy of a spell.
    pub(crate) is_card: bool,
}

impl Moving<'_> {
    /// Whether `rule` exiles the object instead. `None` is a fact that the
    /// predicate needs and the state does not have.
    pub(crate) fn exiled_by(&self, rule: &GraveyardExileRule) -> Option<bool> {
        let facts = &rule.rule;
        if (facts.cards_only && !self.is_card) || (facts.from_battlefield && !self.on_battlefield) {
            return Some(false);
        }
        let Some(predicate) = &facts.predicate else {
            return Some(true);
        };
        let source = ObjectReference::Live(rule.source);
        let inputs = facts
            .inputs
            .iter()
            .map(|input| match input {
                DamageRuleInput::Source => Some(PredicateInput::Object(&source)),
                DamageRuleInput::Controller => rule.controller.map(PredicateInput::Player),
                DamageRuleInput::Subtype(name) => Some(PredicateInput::SubtypeName(name)),
            })
            .collect::<Option<Vec<_>>>()?;
        predicate_holds(
            self,
            &ObjectReference::Live(self.object),
            predicate,
            &inputs,
            &rule.current.text_substitutions,
        )
        .ok()
    }
}

impl RuntimeQueries for Moving<'_> {
    fn object_has_any_region_card_type(
        &self,
        _: &ObjectReference,
        types: &[RegionCardType],
    ) -> Option<bool> {
        Some(types.iter().any(|kind| {
            self.catalog
                .registries
                .card_types
                .id_for(kind.oracle_name())
                .is_some_and(|id| self.current.type_line.card_types.contains(&id))
        }))
    }
    fn object_was_damaged_by(
        &self,
        object: &ObjectReference,
        source: &ObjectReference,
    ) -> Option<bool> {
        let record = self.state.objects().get(self.object)?;
        Some(crate::state::characteristics::damaged_by_this_turn(
            self.state, record, object, source,
        ))
    }
    fn object_has_supertype(&self, _: &ObjectReference, supertype: Supertype) -> Option<bool> {
        Some(
            self.catalog
                .registries
                .supertypes
                .id_for(supertype.oracle_name())
                .is_some_and(|id| self.current.type_line.supertypes.contains(&id)),
        )
    }
    fn object_has_any_colors(&self, _: &ObjectReference, colors: ColorSet) -> Option<bool> {
        Some(if colors.bits() == 0 {
            self.current.colors.bits() == 0
        } else {
            self.current.colors.bits() & colors.bits() != 0
        })
    }
    fn object_has_keyword(&self, _: &ObjectReference, keyword: GrantedKeyword) -> Option<bool> {
        Some(
            self.catalog
                .registries
                .keywords
                .id_for(keyword.oracle_name())
                .is_some_and(|id| self.current.keywords.contains(&id)),
        )
    }
    fn object_has_subtype_id(&self, _: &ObjectReference, subtype: SubtypeId) -> Option<bool> {
        Some(self.current.type_line.subtypes.contains(&subtype))
    }
    fn object_has_subtype(&self, object: &ObjectReference, subtype: &str) -> Option<bool> {
        self.catalog
            .registries
            .subtypes
            .id_for(subtype)
            .map_or(Some(false), |id| self.object_has_subtype_id(object, id))
    }
    fn object_is_token(&self, _: &ObjectReference) -> Option<bool> {
        Some(self.state.objects().get(self.object)?.is_token())
    }
    fn object_controller(&self, _: &ObjectReference) -> Option<PlayerId> {
        self.current.controller
    }
    fn object_owner(&self, _: &ObjectReference) -> Option<PlayerId> {
        super::query::owner(self.state, self.object)
    }
    fn players_are_opponents(&self, left: PlayerId, right: PlayerId) -> Option<bool> {
        Some(crate::state::players_are_opponents(self.game, left, right))
    }
    fn object_mana_value(&self, _: &ObjectReference) -> Option<i64> {
        None
    }
    fn object_toughness(&self, _: &ObjectReference) -> Option<i64> {
        None
    }
    fn region(&self, _: RegionKind, _: Option<PlayerId>) -> Option<ObjectLocation> {
        None
    }
    fn target_is_legal(&self, _: u32, _: &TargetRef) -> bool {
        false
    }
    fn target_owner(&self, _: &TargetRef) -> Option<PlayerId> {
        None
    }
    fn players_of_the_game(&self) -> Option<Vec<PlayerId>> {
        None
    }
    fn players_in_turn_order(&self) -> Vec<PlayerId> {
        Vec::new()
    }
    fn object_chosen_basic_land_type(&self, _: &ObjectReference) -> Option<i64> {
        None
    }
    fn object_characteristic_count(&self, _: &ObjectReference, _: i64) -> Option<i64> {
        None
    }
    fn player_life_total(&self, _: PlayerId) -> Option<i64> {
        None
    }
    fn controlled_basic_land_count(&self, _: PlayerId, _: BasicLandType) -> Option<i64> {
        None
    }
    fn player_damage_this_turn(&self, _: PlayerId) -> Option<i64> {
        None
    }
    fn object_counter_count(&self, _: &TargetRef, _: i64) -> Option<i64> {
        None
    }
    fn creatures_died_this_turn(&self) -> Option<i64> {
        None
    }
    fn target_controller(&self, _: &TargetRef) -> Option<PlayerId> {
        None
    }
    fn target_power(&self, _: &TargetRef) -> Option<i64> {
        None
    }
}
