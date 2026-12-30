//! "Exile it instead" for a move into a graveyard (rules 614.1a and 614.12a).
//! Pure rule decoding lives in `vizier_magic_state::graveyard_exile_rule`;
//! this module supplies the `RuntimeQueries` evaluator adapter and library
//! shuffle helper.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    BasicLandType, ColorSet, DefinitionCatalog, GrantedKeyword, GraveyardExileInput,
    RegionCardType, SubtypeId, Supertype,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::RegionKind;

use super::evaluator::{PredicateInput, RuntimeQueries, predicate_holds};
use crate::state::{
    CurrentCharacteristics, GameInstanceState, MagicState, ObjectLocation, ObjectReference,
    ObjectRole, TargetRef,
};

pub(crate) use vizier_magic_state::graveyard_exile_rule::{
    GraveyardExileRule, dying_to_library, source_to_library_shuffled,
};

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

struct MovingQuery<'a> {
    state: &'a MagicState,
    catalog: &'a DefinitionCatalog,
    game: &'a GameInstanceState,
    object: ObjectId,
    current: &'a CurrentCharacteristics,
}

#[expect(
    clippy::too_many_arguments,
    reason = "matches StateRuleHost::graveyard_exile_matches across the state/engine boundary"
)]
pub(crate) fn eval_graveyard_exile_match(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    game: &GameInstanceState,
    rule: &GraveyardExileRule,
    object: ObjectId,
    current: &CurrentCharacteristics,
    on_battlefield: bool,
    is_card: bool,
) -> Option<bool> {
    let facts = &rule.rule;
    if (facts.cards_only && !is_card) || (facts.from_battlefield && !on_battlefield) {
        return Some(false);
    }
    let Some(predicate) = &facts.predicate else {
        return Some(true);
    };
    let source = ObjectReference::Live(rule.source);
    // Resolve the relation in the pre-move state, not when the rule was
    // created: an attachment can move to a different permanent this turn.
    let attached = super::query::attached_object_in(state, rule.source)
        .filter(|attached| {
            let Some(attachment) = state.objects().get(rule.source) else {
                return false;
            };
            let Some(host) = state.objects().get(*attached) else {
                return false;
            };
            matches!(attachment.role, ObjectRole::Permanent(_))
                && matches!(host.role, ObjectRole::Permanent(_))
                && attachment.game == host.game
        })
        .map(ObjectReference::Live);
    let mut inputs = Vec::with_capacity(facts.inputs.len());
    for input in &facts.inputs {
        inputs.push(match input {
            GraveyardExileInput::Source => PredicateInput::Object(&source),
            GraveyardExileInput::Controller => PredicateInput::Player(rule.controller?),
            GraveyardExileInput::Subtype(name) => PredicateInput::SubtypeName(name),
            GraveyardExileInput::AttachedObject => {
                if !on_battlefield {
                    return Some(false);
                }
                let Some(attached) = attached.as_ref() else {
                    return Some(false);
                };
                PredicateInput::Object(attached)
            }
        });
    }
    let query = MovingQuery {
        state,
        catalog,
        game,
        object,
        current,
    };
    predicate_holds(
        &query,
        &ObjectReference::Live(object),
        predicate,
        &inputs,
        &rule.current.text_substitutions,
    )
    .ok()
}

impl RuntimeQueries for MovingQuery<'_> {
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
