#[cfg(test)]
#[path = "query_library_recruitment_tests.rs"]
pub(super) mod library_recruitment_tests;
use std::collections::BTreeMap;

use vizier_content_magic::{CardDefId, KeywordAbilityId};
use vizier_content_magic::{TargetControllerRelation, TargetPredicate};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::RegionKind;

use super::MagicEngine;

#[path = "query_cost.rs"]
mod cost;
pub(super) use cost::cost_object_matches;

#[path = "query_context.rs"]
pub(super) mod context;
use crate::state::{
    CardComponentId, DecisionAuthority, GameFlowState, GameInstanceState, ObjectLocation,
    ObjectReference, ObjectRole, PlayerState, RelationEndpoint, RelationKind, VariableId, ZoneKind,
};
pub(super) use context::{RulesQuery, ScopedCharacteristicQuery};

pub(super) use super::query_spell_program::CORE_SPELL_PROGRAM;

pub(super) fn numeric_target_matches(
    engine: RulesQuery<'_>,
    object: ObjectId,
    comparison: &vizier_content_magic::TargetNumericComparison,
    variables: Option<&BTreeMap<VariableId, crate::state::GameInt>>,
) -> bool {
    numeric_target::matches(engine, object, comparison, variables)
}

#[path = "query_attached_aura_target.rs"]
pub(super) mod attached_aura_target;
#[path = "query_attachment_target.rs"]
mod attachment_target;
pub(super) use attachment_target::permanent_types_other_than_attached;
#[path = "query_expansion.rs"]
mod expansion;
#[path = "query_gift.rs"]
mod gift;
#[path = "query_numeric_target.rs"]
mod numeric_target;
#[path = "query_present.rs"]
pub(super) mod present;
pub(super) use numeric_target::death_numeric_matches;
#[cfg(test)]
pub(super) use numeric_target::power_tests::{
    power_numeric_target_rejects_noncreatures, power_target_bounds_use_current_power_and_chosen_x,
};
#[path = "query_face_target.rs"]
mod face_target;
#[path = "query_target_player_zone_cards.rs"]
mod player_zone;
#[path = "query_stack_object.rs"]
mod stack_object;
#[path = "query_state_access.rs"]
mod state_access;
#[path = "query_target_helpers.rs"]
mod target_helpers;
#[path = "query_target_union.rs"]
mod target_union;
#[path = "query_targeting_context.rs"]
mod targeting_context;
pub(super) use targeting_context::{TargetObservation, TargetingContext};
#[path = "query_teamwork.rs"]
mod teamwork;
#[path = "query_zone_card_characteristics.rs"]
mod zone_card_characteristics;
pub(super) use expansion::object_has_original_expansion;
pub(super) use state_access::{
    active_flow_id, active_game, active_permanents, location, objects_in, owner, owner_of_object,
    players_are_opponents,
};
pub(super) use target_helpers::permanent_characteristics_match;
pub(super) use target_helpers::reference_characteristics;
use target_helpers::{
    active_player_continuous_creature_without_subtypes, controlled_type_matches,
    permanent_colors_match, permanent_not_enchanted_match, permanent_type_matches,
    permanent_types_matching_target_matches, permanent_without_keyword_match,
    spell_characteristics_match, spell_targeting_source_controller_permanent_matches,
    spell_type_matches, zone_card_matches, zone_card_matches_for_player,
    zone_card_matches_with_subtypes,
};
#[cfg(test)]
pub(super) use zone_card_characteristics::tests::soulshift_zone_target_checks_owner_subtype_and_inclusive_mana_value;

impl MagicEngine {
    /// Returns the match players in frozen seat order.
    #[must_use]
    pub fn players(&self) -> Vec<PlayerId> {
        self.state
            .participants
            .seats
            .iter()
            .map(|seat| seat.player)
            .collect()
    }

    /// Returns the player currently authorized by rules to decide for a
    /// subject player. Authentication remains a host responsibility.
    #[must_use]
    pub fn decision_authority_for(&self, subject: PlayerId) -> Option<PlayerId> {
        self.decision_authority(subject)
    }

    /// Returns the current rules owner of a live object.
    #[must_use]
    pub fn object_owner(&self, object: ObjectId) -> Option<PlayerId> {
        self.owner(object)
    }

    /// Returns the immutable card definition carried by a physical component.
    #[must_use]
    pub fn component_definition(&self, component: CardComponentId) -> Option<CardDefId> {
        self.state
            .components
            .get(component)
            .map(|component| component.definition)
    }

    /// Reports whether a live object belongs to the same physical lineage as
    /// a live or last-known rules reference.
    #[must_use]
    pub fn object_reference_matches(&self, reference: &ObjectReference, object: ObjectId) -> bool {
        self.rules_query()
            .object_reference_matches(reference, object)
    }

    /// Returns the exact object incarnation held by a live or last-known reference.
    #[must_use]
    pub fn object_reference_incarnation(&self, reference: &ObjectReference) -> Option<ObjectId> {
        self.rules_query()
            .reference_object(reference)
            .map(|object| object.id)
    }

    /// Whether an offered choice is the departed incarnation that the card of
    /// `object` was before (rule 609.7a). A record names the card by the
    /// object that it is now. The runner uses it; a player is offered the
    /// incarnation itself.
    #[doc(hidden)]
    #[must_use]
    pub fn departed_choice_matches(&self, candidate: ObjectId, object: ObjectId) -> bool {
        let query = self.rules_query();
        query.object(candidate).is_none()
            && query.object(object).is_some_and(|now| {
                self.state.last_known.iter().any(|(_, known)| {
                    known.object.id == candidate
                        && known.object.provenance.lineage == now.provenance.lineage
                })
            })
    }

    /// Matches a choice's source lineage, including the current retired resolving ability.
    #[doc(hidden)]
    #[must_use]
    pub fn resolution_choice_source_matches(&self, subject: ObjectId, source: ObjectId) -> bool {
        let query = self.rules_query();
        (subject == source && query.resolution_object(subject).is_some())
            || query.resolution_object(subject).is_some_and(|resolving| {
                query.object(source).is_some_and(|candidate| {
                    resolving.provenance.lineage == candidate.provenance.lineage
                })
            })
            || query.object(subject).is_some_and(|object| {
                object
                    .representation
                    .card_like()
                    .and_then(|card| card.copy.as_ref())
                    .is_some_and(|copy| query.object_reference_matches(&copy.copied_from, source))
            })
            || query
                .resolution_ability(subject)
                .is_some_and(|ability| query.object_reference_matches(&ability.source, source))
    }

    #[inline]
    pub(super) fn active_game(&self) -> &GameInstanceState {
        self.state.active_instance()
    }

    #[inline]
    pub(super) fn active_flow(&self) -> &GameFlowState {
        self.state
            .active_flow_context()
            .expect("active flow invariant")
            .flow()
    }

    #[inline]
    pub(super) fn active_flow_id(&self) -> crate::state::FlowId {
        self.state.active_flow_address().flow
    }

    #[inline]
    pub(super) fn player(&self, player: PlayerId) -> Option<&PlayerState> {
        self.state.active_instance().players.get(&player)
    }

    pub(super) fn decision_authority(&self, subject: PlayerId) -> Option<PlayerId> {
        if let Some(authority) = super::controlled_play::decision_authority(self, subject) {
            return Some(authority);
        }
        match self.active_game().decision_authority.get(&subject)? {
            DecisionAuthority::SelfControlled => Some(subject),
            DecisionAuthority::ControlledBy { player, .. } => Some(*player),
        }
    }

    #[inline]
    pub(super) fn location(&self, kind: ZoneKind, player: Option<PlayerId>) -> ObjectLocation {
        self.state
            .active_location(kind, player)
            .expect("required region invariant")
    }

    #[inline]
    pub(super) fn objects_in(&self, location: ObjectLocation) -> &[ObjectId] {
        self.state
            .active_objects_in(location)
            .expect("region and container invariant")
    }

    #[inline]
    pub(super) fn card_definition(&self, object: ObjectId) -> Option<CardDefId> {
        self.rules_query().card_definition(object)
    }

    #[inline]
    pub(super) fn is_card_like(&self, object: ObjectId) -> bool {
        self.state
            .active_object(object)
            .and_then(|object| object.representation.card_like())
            .is_some()
    }

    #[inline]
    pub(super) fn controller(&self, object: ObjectId) -> Option<PlayerId> {
        self.rules_query().controller(object)
    }

    pub(super) fn continuously_controlled_since_controllers_turn(
        &self,
        object: ObjectId,
        player: PlayerId,
    ) -> bool {
        self.rules_query()
            .continuously_controlled_since_controllers_turn(object, player)
    }

    #[inline]
    pub(super) fn owner(&self, object: ObjectId) -> Option<PlayerId> {
        self.rules_query().owner(object)
    }
}

pub(super) fn attached_object(engine: &MagicEngine, source: ObjectId) -> Option<ObjectId> {
    engine.rules_query().attached_object(source)
}

pub(super) fn attached_object_for_reference<'a>(
    engine: impl Into<RulesQuery<'a>>,
    source: &ObjectReference,
) -> Option<ObjectId> {
    let engine = engine.into();
    match source {
        ObjectReference::Live(source) => engine.attached_object(*source),
        ObjectReference::LastKnown(last_known) => {
            let snapshot = engine.last_known(*last_known)?;
            snapshot.relations.iter().find_map(|relation| {
                (relation.kind == RelationKind::Attachment
                    && relation.from == RelationEndpoint::Object(snapshot.object.id))
                .then_some(relation.to)
                .and_then(|endpoint| match endpoint {
                    RelationEndpoint::Object(object) => Some(object),
                    _ => None,
                })
            })
        }
    }
}

pub(super) fn attached_object_in(
    state: &crate::state::MagicState,
    source: ObjectId,
) -> Option<ObjectId> {
    let game = state.objects().get(source)?.game;
    state.relations().in_game(game).find_map(|(_, relation)| {
        (relation.kind == RelationKind::Attachment
            && relation.from == RelationEndpoint::Object(source))
        .then_some(relation.to)
        .and_then(|endpoint| match endpoint {
            RelationEndpoint::Object(object) => Some(object),
            _ => None,
        })
    })
}

#[path = "query_ability_targets.rs"]
mod ability_targets;
pub(super) use ability_targets::{AbilityTargetQueries, stays_with_its_chooser};

pub(super) const fn region_zone(kind: RegionKind) -> ZoneKind {
    match kind {
        RegionKind::Library => ZoneKind::Library,
        RegionKind::Hand => ZoneKind::Hand,
        RegionKind::Graveyard => ZoneKind::Graveyard,
        RegionKind::Battlefield => ZoneKind::Battlefield,
        RegionKind::Stack => ZoneKind::Stack,
        RegionKind::Exile => ZoneKind::Exile,
        RegionKind::Command => ZoneKind::Command,
        RegionKind::Ante => ZoneKind::Ante,
    }
}

pub(super) fn target_matches(
    engine: &MagicEngine,
    predicate: &TargetPredicate,
    source_controller: PlayerId,
    source: &ObjectReference,
    variables: Option<&BTreeMap<VariableId, crate::state::GameInt>>,
    target: &crate::state::TargetRef,
) -> bool {
    target_matches_with_context(
        engine,
        predicate,
        source_controller,
        source,
        variables,
        target,
        TargetingContext::default(),
    )
}

pub(super) fn target_matches_with_context<'a>(
    engine: impl Into<RulesQuery<'a>>,
    predicate: &TargetPredicate,
    source_controller: PlayerId,
    source: &ObjectReference,
    variables: Option<&BTreeMap<VariableId, crate::state::GameInt>>,
    target: &crate::state::TargetRef,
    context: TargetingContext,
) -> bool {
    let engine = engine.into();
    let predicate = predicate.individual();
    if let Some(bounded) = super::query_target_bounds::read(
        engine,
        predicate,
        source_controller,
        source,
        variables,
        context.observation,
    ) {
        return target_matches_with_context(
            engine,
            &bounded,
            source_controller,
            source,
            variables,
            target,
            context,
        );
    }
    if let Some(effective) = teamwork::effective(predicate, context.teamwork_paid) {
        return target_matches_with_context(
            engine,
            &effective,
            source_controller,
            source,
            variables,
            target,
            context,
        );
    }
    if let Some(result) = gift::matches(
        engine,
        predicate,
        source_controller,
        source,
        variables,
        target,
        context,
    ) {
        return result;
    }
    if engine.reference_object(source).is_none() || !target_is_present(engine, target) {
        return false;
    }
    if matches!(
        predicate,
        TargetPredicate::PermanentCharacteristics {
            exclude_source: true,
            ..
        }
    ) && let (
        TargetObservation::AttachedAttacker(Some(attacker)),
        crate::state::TargetRef::Object(target),
    ) = (context.observation, target)
        && *target == attacker
    {
        return false;
    }
    let predicate_satisfied = if let TargetPredicate::ObjectMatching {
        domain,
        predicate,
        inputs,
    } = predicate
    {
        // The source's text substitutions map the predicate's words as it
        // is evaluated.
        match target {
            crate::state::TargetRef::Object(object)
                if is_departed_source_card(engine, source, *object)
                    && excludes_source(predicate, inputs) =>
            {
                false
            }
            crate::state::TargetRef::Object(object) => target_object_matches_for_event(
                engine,
                source_controller,
                (
                    context.observation.event_player(),
                    context.observation.event_object().as_ref(),
                ),
                Some(source),
                *object,
                (*domain, predicate, inputs),
                &super::text_words::substitutions(engine, source),
            ),
            crate::state::TargetRef::Player(player) => {
                domain_admits_player(engine, *domain, source_controller, *player)
            }
            crate::state::TargetRef::Team(_) => false,
        }
    } else if let TargetPredicate::PlayerHolding { program } = predicate {
        // A program that the engine cannot run accepts nobody.
        matches!(target, crate::state::TargetRef::Player(player) if super::condition_program::holds_for_candidate(
            engine,
            *program,
            source,
            source_controller,
            *player,
            context.observation.event_player(),
        )
        .unwrap_or(false))
    } else if let (TargetPredicate::StackObject(filter), crate::state::TargetRef::Object(object)) =
        (predicate, target)
    {
        stack_object::matches(
            engine,
            (
                source,
                source_controller,
                (
                    context.observation.event_player(),
                    context.observation.event_object().as_ref(),
                ),
            ),
            *object,
            filter,
        )
    } else if let TargetPredicate::KindsMatching { kinds, inputs } = predicate {
        matches!(target, crate::state::TargetRef::Object(object) if kinds_match(
            engine,
            (
                source_controller,
                (
                    context.observation.event_player(),
                    context.observation.event_object().as_ref(),
                ),
            ),
            Some(source),
            *object,
            (kinds, inputs),
            &super::text_words::substitutions(engine, source),
        ))
    } else {
        let predicate = super::text_words::target_predicate(engine, source, predicate);
        context_predicate_matches(
            engine,
            predicate.as_ref(),
            source_controller,
            source,
            variables,
            target,
            context,
        )
    };
    if !predicate_satisfied {
        return false;
    }
    match target {
        crate::state::TargetRef::Object(target) => engine.allows_targeting(
            *target,
            source,
            TargetingContext {
                source_controller: Some(source_controller),
                ..context
            },
        ),
        crate::state::TargetRef::Player(player) => {
            engine.allows_player_targeting(*player, source_controller)
                && engine
                    .player_protected_from(*player, source, Some(source_controller))
                    .is_ok_and(|protected| !protected)
        }
        crate::state::TargetRef::Team(_) => true,
    }
}

fn spell_with_single_target_at_chosen_x_half_mana_value(
    engine: RulesQuery<'_>,
    object: ObjectId,
    variables: Option<&BTreeMap<VariableId, crate::state::GameInt>>,
) -> bool {
    let Some(value) = engine.object(object) else {
        return false;
    };
    let ObjectRole::Spell(spell) = &value.role else {
        return false;
    };
    if spell.choices.targets().count() != 1 {
        return false;
    }
    let Some(variables) = variables else {
        return true;
    };
    let Some(chosen_x) = variables.get(&VariableId(0)) else {
        return false;
    };
    super::target_reassignment::spell_target_cost(engine, &crate::state::TargetRef::Object(object))
        .is_some_and(|expected| expected == *chosen_x)
}

fn spell_types_targeting_source_controller_permanent(
    engine: RulesQuery<'_>,
    object: ObjectId,
    card_types: &[vizier_content_magic::CardTypeId],
    aura_subtype: Option<vizier_content_magic::SubtypeId>,
    source_controller: PlayerId,
) -> bool {
    let Some(value) = engine.object(object) else {
        return false;
    };
    let ObjectRole::Spell(spell) = &value.role else {
        return false;
    };
    let matches_card_type = spell_type_matches(engine, object, card_types)
        || engine
            .pack
            .instant_type()
            .is_some_and(|instant| object_copiable_card_has_type(engine, object, instant));
    let matches_aura = aura_subtype.is_some_and(|aura_subtype| {
        engine
            .current_characteristics_shared(object)
            .is_ok_and(|current| current.type_line.subtypes.contains(&aura_subtype))
    }) || aura_subtype.is_some_and(|_| {
        engine
            .pack
            .catalog()
            .registries
            .subtypes
            .id_for("Aura")
            .is_some_and(|aura| object_copiable_has_subtype(engine, object, aura))
    });
    if !matches_card_type && !matches_aura {
        return false;
    }
    spell.choices.targets().any(|target| {
        let crate::state::TargetRef::Object(target) = target else {
            return false;
        };
        engine.object(*target).is_some_and(|target_state| {
            matches!(target_state.role, ObjectRole::Permanent(_))
                && engine.controller(*target) == Some(source_controller)
        })
    })
}

fn creature_combat_relation(
    engine: RulesQuery<'_>,
    predicate: &TargetPredicate,
    source: &ObjectReference,
    target: &crate::state::TargetRef,
) -> bool {
    let crate::state::TargetRef::Object(target) = target else {
        return false;
    };
    if !object_has_type(engine, *target, engine.pack.creature_type()) {
        return false;
    }
    let Some(combat) = engine.active_flow().combat.as_ref() else {
        return false;
    };
    let blocked_by_source = combat.blockers.iter().any(|assignment| {
        engine.object_reference_matches(source, assignment.blocker)
            && assignment.attackers.contains(target)
    }) || combat.attackers.iter().any(|assignment| {
        assignment.attacker == *target && assignment.blockers_seen.contains(source)
    });
    if blocked_by_source
        || !matches!(
            predicate,
            TargetPredicate::CreatureBlockingOrBlockedBySource
        )
    {
        return blocked_by_source;
    }
    combat.blockers.iter().any(|assignment| {
        assignment.blocker == *target
            && assignment
                .attackers
                .iter()
                .any(|attacker| engine.object_reference_matches(source, *attacker))
    }) || combat.attackers.iter().any(|assignment| {
        engine.object_reference_matches(source, assignment.attacker)
            && assignment
                .blockers_seen
                .contains(&ObjectReference::Live(*target))
    })
}

/// Phased-out permanents are absent for both target validation and selection.
/// Apply this before dispatch so even contextual characteristic predicates and
/// unions cannot admit them (CR 702.26b).
fn target_is_present(query: RulesQuery<'_>, target: &crate::state::TargetRef) -> bool {
    match target {
        crate::state::TargetRef::Object(object) => query.object(*object).is_some_and(|object| {
            !matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.phased_out)
        }),
        crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => true,
    }
}

/// An object in the target domain that satisfies a predicate, whose input
/// atoms read the ability's source, controller and typed subtypes. The
/// source's text substitutions map its words. A predicate query the state
/// cannot answer makes the target illegal.
pub(in crate::game) fn target_object_matches(
    engine: RulesQuery<'_>,
    controller: PlayerId,
    source: Option<&crate::state::ObjectReference>,
    object: vizier_core::ObjectId,
    definition: (
        vizier_content_magic::TargetObjectDomain,
        &vizier_rules::ObjectPredicate,
        &[vizier_content_magic::TargetPredicateInput],
    ),
    substitutions: &[crate::state::TextWordSubstitution],
) -> bool {
    target_object_matches_for_event(
        engine,
        controller,
        (None, None),
        source,
        object,
        definition,
        substitutions,
    )
}

/// Whether a target of `domain` can be `player`.
fn domain_admits_player(
    engine: RulesQuery<'_>,
    domain: vizier_content_magic::TargetObjectDomain,
    controller: PlayerId,
    player: PlayerId,
) -> bool {
    use vizier_content_magic::TargetObjectDomain;
    match domain {
        TargetObjectDomain::PermanentOrPlayer | TargetObjectDomain::AnyPermanentOrPlayer => {
            engine.player_is_playing(player)
        }
        TargetObjectDomain::PermanentOrOpponent | TargetObjectDomain::AnyPermanentOrOpponent => {
            engine.player_is_playing(player) && engine.players_are_opponents(controller, player)
        }
        TargetObjectDomain::Permanent
        | TargetObjectDomain::Graveyard
        | TargetObjectDomain::ControllerGraveyard
        | TargetObjectDomain::Spell
        | TargetObjectDomain::SpellOrPermanent
        | TargetObjectDomain::ExiledWithSource
        | TargetObjectDomain::Exile
        | TargetObjectDomain::CommanderIdentity => false,
    }
}

/// `target_object_matches` for a predicate that can read the player of the
/// event (rule 603.2).
fn target_object_matches_for_event(
    engine: RulesQuery<'_>,
    controller: PlayerId,
    event: EventRead<'_>,
    source: Option<&crate::state::ObjectReference>,
    object: vizier_core::ObjectId,
    (domain, predicate, inputs): (
        vizier_content_magic::TargetObjectDomain,
        &vizier_rules::ObjectPredicate,
        &[vizier_content_magic::TargetPredicateInput],
    ),
    substitutions: &[crate::state::TextWordSubstitution],
) -> bool {
    use vizier_content_magic::TargetObjectDomain;
    #[cfg(any(test, feature = "runtime-profiling"))]
    crate::state::profile::record_target_predicate_visit();
    // Recheck membership at resolution as well as during announcement
    // (rule 608.2b). A new object in a different zone is not this target.
    let in_domain = match domain {
        TargetObjectDomain::Permanent
        | TargetObjectDomain::AnyPermanentOrPlayer
        | TargetObjectDomain::AnyPermanentOrOpponent => engine
            .object(object)
            .is_some_and(|state| matches!(state.role, ObjectRole::Permanent(_))),
        TargetObjectDomain::Graveyard => zone_card_matches_with_subtypes(
            engine,
            vizier_content_magic::AbilityZone::Graveyard,
            &[],
            &[],
            &[],
            object,
        ),
        TargetObjectDomain::ControllerGraveyard => source_controller_zone_card_matches(
            engine,
            vizier_content_magic::AbilityZone::Graveyard,
            controller,
            object,
            &[],
            None,
        ),
        TargetObjectDomain::Spell => engine
            .object(object)
            .is_some_and(|state| matches!(state.role, ObjectRole::Spell(_))),
        // "Any target" admits creatures, planeswalkers and battles beside
        // players (rule 115.4). The predicate narrows them.
        TargetObjectDomain::PermanentOrPlayer | TargetObjectDomain::PermanentOrOpponent => {
            damageable_permanent_matches(engine, object)
        }
        TargetObjectDomain::SpellOrPermanent => engine.object(object).is_some_and(|state| {
            matches!(state.role, ObjectRole::Spell(_) | ObjectRole::Permanent(_))
        }),
        TargetObjectDomain::ExiledWithSource => source
            .and_then(|source| super::evaluator::RuntimeQueries::cards_exiled_with(&engine, source))
            .is_some_and(|cards| cards.contains(&crate::state::ObjectReference::Live(object))),
        TargetObjectDomain::Exile => face_up_exiled_card(engine, object),
        // A color identity is no set of targets.
        TargetObjectDomain::CommanderIdentity => false,
    };
    if !in_domain {
        return false;
    }
    bound_predicate_holds_for_event(
        engine,
        controller,
        event,
        source,
        &crate::state::ObjectReference::Live(object),
        (predicate, inputs),
        substitutions,
    )
}

/// One target over several kinds of object: the object is of the domain of
/// one kind and satisfies that kind's predicate (rule 115.1). The kinds are
/// at most four.
fn kinds_match(
    engine: RulesQuery<'_>,
    (controller, event): (PlayerId, EventRead<'_>),
    source: Option<&crate::state::ObjectReference>,
    object: vizier_core::ObjectId,
    (kinds, inputs): (
        &[(
            vizier_content_magic::TargetObjectDomain,
            vizier_rules::ObjectPredicate,
        )],
        &[vizier_content_magic::TargetPredicateInput],
    ),
    substitutions: &[crate::state::TextWordSubstitution],
) -> bool {
    kinds.iter().any(|(domain, predicate)| {
        target_object_matches_for_event(
            engine,
            controller,
            event,
            source,
            object,
            (*domain, predicate, inputs),
            substitutions,
        )
    })
}

/// A card that is face down in exile has no characteristics (rule 406.3).
fn face_up_exiled_card(engine: RulesQuery<'_>, object: vizier_core::ObjectId) -> bool {
    engine.object(object).is_some_and(|state| {
        matches!(state.role, ObjectRole::ZoneCard)
            && engine
                .active_game()
                .regions
                .get(state.location.region)
                .is_some_and(|region| region.kind == crate::state::ZoneKind::Exile)
            && state
                .representation
                .card_like()
                .is_some_and(|card| card.face.face_down.is_none())
    })
}

/// Whether an object satisfies a predicate whose inputs name the ability's
/// source, controller and typed subtypes. A last-known reference answers from
/// its snapshot (rule 603.10a). A query the state cannot answer is no match.
pub(in crate::game) fn bound_predicate_holds(
    engine: RulesQuery<'_>,
    controller: PlayerId,
    source: Option<&crate::state::ObjectReference>,
    object: &crate::state::ObjectReference,
    definition: (
        &vizier_rules::ObjectPredicate,
        &[vizier_content_magic::TargetPredicateInput],
    ),
    substitutions: &[crate::state::TextWordSubstitution],
) -> bool {
    bound_predicate_holds_for_event(
        engine,
        controller,
        (None, None),
        source,
        object,
        definition,
        substitutions,
    )
}

/// The player and the object of the event that a trigger observed, which a
/// target's predicate can read.
pub(super) type EventRead<'a> = (Option<PlayerId>, Option<&'a crate::state::ObjectReference>);

/// The object that `source` became when it left its zone. A source that is
/// still there has no successor.
fn source_successor(
    engine: RulesQuery<'_>,
    source: &crate::state::ObjectReference,
) -> Option<crate::state::ObjectReference> {
    let left = match source {
        crate::state::ObjectReference::LastKnown(id) => engine.last_known(*id)?.object.id,
        crate::state::ObjectReference::Live(id) => {
            if engine.object(*id).is_some() {
                return None;
            }
            *id
        }
    };
    vizier_engine::transition::successor_id(left)
        .ok()
        .map(crate::state::ObjectReference::Live)
}

/// Whether the card is what the departed source became (rule 400.7).
fn is_departed_source_card(
    engine: RulesQuery<'_>,
    source: &crate::state::ObjectReference,
    card: vizier_core::ObjectId,
) -> bool {
    source_successor(engine, source) == Some(crate::state::ObjectReference::Live(card))
        && engine
            .object(card)
            .is_some_and(|card| !matches!(card.role, ObjectRole::Permanent(_)))
}

/// Whether the predicate asks for "another" card than the source. A source
/// that left is still that card: "return another target creature card" cannot
/// take the card that died.
fn excludes_source(
    predicate: &vizier_rules::ObjectPredicate,
    inputs: &[vizier_content_magic::TargetPredicateInput],
) -> bool {
    use vizier_rules::ObjectPredicate as Predicate;
    if let Predicate::All(members) = predicate {
        return members.iter().any(|member| excludes_source(member, inputs));
    }
    let Predicate::Not(excluded) = predicate else {
        return false;
    };
    matches!(excluded.as_ref(), Predicate::SameObject(input)
        if inputs.get(usize::from(*input))
            == Some(&vizier_content_magic::TargetPredicateInput::Source))
}

fn bound_predicate_holds_for_event(
    engine: RulesQuery<'_>,
    controller: PlayerId,
    (event_player, event_object): EventRead<'_>,
    source: Option<&crate::state::ObjectReference>,
    object: &crate::state::ObjectReference,
    (predicate, inputs): (
        &vizier_rules::ObjectPredicate,
        &[vizier_content_magic::TargetPredicateInput],
    ),
    substitutions: &[crate::state::TextWordSubstitution],
) -> bool {
    use super::evaluator::PredicateInput;
    use vizier_content_magic::TargetPredicateInput;
    // A departed source left one successor, which a moved card is again
    // after it leaves that zone too, as a new object (rule 400.7).
    let successor = source.and_then(|source| source_successor(engine, source));
    // A trigger can also store the card that arrived, which is still there.
    let moved = event_object
        .map(|object| source_successor(engine, object).unwrap_or_else(|| object.clone()));
    let Some(inputs) = inputs
        .iter()
        .map(|input| {
            Some(match input {
                TargetPredicateInput::Source => PredicateInput::Object(source?),
                TargetPredicateInput::SourceSuccessor => {
                    PredicateInput::Object(successor.as_ref()?)
                }
                TargetPredicateInput::EventSuccessor => PredicateInput::Object(moved.as_ref()?),
                TargetPredicateInput::Controller => PredicateInput::Player(controller),
                // Only a triggered ability's target check states this.
                TargetPredicateInput::EventPlayer => PredicateInput::Player(event_player?),
                TargetPredicateInput::DefendingPlayer => PredicateInput::Player(
                    super::player_relations::defending_player(engine, source?)?,
                ),
                TargetPredicateInput::ActivePlayer => {
                    PredicateInput::Player(engine.active_player()?)
                }
                TargetPredicateInput::Subtype(subtype) => PredicateInput::Subtype(
                    super::text_words::subtype_id(engine.pack, *subtype, substitutions),
                ),
                // Unlike an announced bound this depends on the target itself.
                // Read the current controller again on revalidation (608.2b).
                TargetPredicateInput::ControllerGraveyardSize => {
                    PredicateInput::Int(super::evaluator::object_number(
                        &engine,
                        object,
                        vizier_rules::ObjectNumber::ControllerGraveyardCardCount,
                    )?)
                }
                // A target's check reads these first (`query_target_bounds`).
                // No other consumer's predicate states one.
                TargetPredicateInput::ChosenX
                | TargetPredicateInput::Counted { .. }
                | TargetPredicateInput::EventObject(_)
                | TargetPredicateInput::SourceTimesKicked
                | TargetPredicateInput::ScaledX { .. }
                | TargetPredicateInput::EventAmount => {
                    return None;
                }
            })
        })
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    super::evaluator::predicate_holds(&engine, object, predicate, &inputs, substitutions)
        .unwrap_or(false)
}

pub(super) fn predicate_matches<'a>(
    engine: impl Into<RulesQuery<'a>>,
    predicate: &TargetPredicate,
    source_controller: PlayerId,
    variables: Option<&BTreeMap<VariableId, crate::state::GameInt>>,
    target: &crate::state::TargetRef,
) -> bool {
    let engine = engine.into();
    if let Some(result) = face_target::precheck(engine, predicate, source_controller, target) {
        return result;
    }
    match (predicate, target) {
        (
            TargetPredicate::Any | TargetPredicate::Player | TargetPredicate::PlayerOrPlaneswalker,
            crate::state::TargetRef::Player(player),
        ) => engine.player_is_playing(*player),
        (
            TargetPredicate::ObjectMatching { domain, .. },
            crate::state::TargetRef::Player(player),
        ) => domain_admits_player(engine, *domain, source_controller, *player),
        (
            TargetPredicate::OpponentPlayer | TargetPredicate::OpponentPlayerOrPlaneswalker,
            crate::state::TargetRef::Player(player),
        ) => {
            // A player who left the game is no legal target (rule 800.4a).
            engine.player_is_playing(*player)
                && engine.players_are_opponents(source_controller, *player)
        }
        (
            TargetPredicate::PlayerOrPlaneswalker | TargetPredicate::OpponentPlayerOrPlaneswalker,
            crate::state::TargetRef::Object(object),
        ) => planeswalker_target_matches(engine, *object),
        (TargetPredicate::CreatureOrPlaneswalker, crate::state::TargetRef::Object(object)) => {
            creature_or_planeswalker_target_matches(engine, *object)
        }
        (TargetPredicate::Any, crate::state::TargetRef::Object(object)) => {
            damageable_permanent_matches(engine, *object)
        }
        (TargetPredicate::Spell, crate::state::TargetRef::Object(object)) => {
            spell_target_matches(engine, *object)
        }
        (TargetPredicate::SpellNoncreature, crate::state::TargetRef::Object(object)) => {
            noncreature_spell_matches(engine, *object)
        }
        (TargetPredicate::Permanent, crate::state::TargetRef::Object(object)) => engine
            .object(*object)
            .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_))),
        (TargetPredicate::NonCommanderCreature, crate::state::TargetRef::Object(object)) => {
            target_helpers::noncommander_creature_matches(engine, *object)
        }
        (TargetPredicate::AnteCard, crate::state::TargetRef::Object(object)) => {
            engine.ante_card_matches(*object)
        }
        (
            TargetPredicate::PermanentEnteredThisTurn {
                card_types,
                tokens_only,
            },
            crate::state::TargetRef::Object(object),
        ) => {
            engine
                .object(*object)
                .is_some_and(|state| !*tokens_only || state.is_token())
                && super::celebration::entered_this_turn(engine, *object) == Some(true)
                && card_types
                    .iter()
                    .copied()
                    .any(|kind| object_has_type(engine, *object, Some(kind)))
        }
        (TargetPredicate::PermanentTypes(card_types), crate::state::TargetRef::Object(object)) => {
            card_types
                .iter()
                .copied()
                .any(|card_type| object_has_type(engine, *object, Some(card_type)))
        }
        (
            TargetPredicate::ObjectMatching {
                domain,
                predicate,
                inputs,
            },
            crate::state::TargetRef::Object(object),
        ) => target_object_matches(
            engine,
            source_controller,
            None,
            *object,
            (*domain, predicate, inputs),
            &[],
        ),
        (
            TargetPredicate::KindsMatching { kinds, inputs },
            crate::state::TargetRef::Object(object),
        ) => kinds_match(
            engine,
            (source_controller, (None, None)),
            None,
            *object,
            (kinds, inputs),
            &[],
        ),
        (TargetPredicate::ActivatedOrTriggeredAbility, crate::state::TargetRef::Object(object)) => {
            engine
                .object(*object)
                .is_some_and(|value| matches!(value.role, ObjectRole::StackAbility(_)))
        }
        (TargetPredicate::SnowLand, crate::state::TargetRef::Object(object)) => {
            snow_land_matches(engine, *object)
        }
        (
            TargetPredicate::ActivatedAbilityFromSourceTypes(card_types),
            crate::state::TargetRef::Object(object),
        ) => target_helpers::activated_ability_source_types_match(engine, *object, card_types),
        (
            filter @ (TargetPredicate::SpellSubtypes(_) | TargetPredicate::SpellTypes(_)),
            crate::state::TargetRef::Object(object),
        ) => target_helpers::spell_filter_matches(engine, *object, filter),
        (TargetPredicate::SourceControllerPermanentTypes(types), target) => {
            controlled_type_matches(engine, source_controller, target, types)
        }
        (
            predicate @ (TargetPredicate::AttackingOrBlockingCreature
            | TargetPredicate::BlockingCreature
            | TargetPredicate::BlockedAttackingCreature
            | TargetPredicate::DefendingPlayerCreature),
            crate::state::TargetRef::Object(object),
        ) => target_helpers::combat_creature_matches(engine, *object, predicate),
        (
            TargetPredicate::BlockingCreatureControlledBy(controller),
            crate::state::TargetRef::Object(object),
        ) => blocking_creature_controller_matches(engine, *object, source_controller, *controller),
        (
            TargetPredicate::AttackingSourceControllerCreature { excluded_keywords },
            crate::state::TargetRef::Object(object),
        ) => attacking_source_controller_creature_matches(
            engine,
            *object,
            source_controller,
            excluded_keywords,
        ),
        (
            predicate @ (TargetPredicate::TappedCreature
            | TargetPredicate::TappedCreatureControlledBy(_)
            | TargetPredicate::UntappedCreatureControlledBy(_)),
            crate::state::TargetRef::Object(object),
        ) => creature_tap_state_controller_matches(
            engine,
            *object,
            source_controller,
            tapped_creature_controller_relation(predicate),
            tapped_creature_state(predicate),
        ),
        (TargetPredicate::PermanentColors(colors), crate::state::TargetRef::Object(object)) => {
            permanent_colors_match(engine, *object, colors)
        }
        (
            TargetPredicate::PermanentTypeColors { card_types, colors },
            crate::state::TargetRef::Object(object),
        ) => permanent_type_colors_match(engine, *object, card_types, colors),
        (
            predicate @ (TargetPredicate::CreaturePowerAtMost(_)
            | TargetPredicate::CreatureToughnessAtMost { .. }),
            crate::state::TargetRef::Object(object),
        ) => creature_stat_limit_matches(engine, *object, predicate, source_controller),
        (
            TargetPredicate::CreaturePowerToughness { power, toughness },
            crate::state::TargetRef::Object(object),
        ) => creature_power_toughness_matches(engine, *object, *power, *toughness),
        (TargetPredicate::PermanentSubtypes(subtypes), crate::state::TargetRef::Object(object)) => {
            target_union::matches_subtypes(engine, *object, subtypes)
        }
        (
            TargetPredicate::PermanentTypesOrSubtypes {
                card_types,
                subtypes,
            },
            crate::state::TargetRef::Object(object),
        ) => target_union::matches(engine, *object, card_types, subtypes),
        (
            TargetPredicate::PermanentWithoutSubtypes(subtypes),
            crate::state::TargetRef::Object(object),
        ) => {
            engine
                .object(*object)
                .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)))
                && engine
                    .current_characteristics_shared(*object)
                    .is_ok_and(|current| {
                        !subtypes
                            .iter()
                            .any(|subtype| current.type_line.subtypes.contains(subtype))
                    })
        }
        (
            TargetPredicate::ActivePlayerContinuousCreatureWithoutSubtypes(subtypes),
            crate::state::TargetRef::Object(object),
        ) => active_player_continuous_creature_without_subtypes(engine, *object, subtypes),
        (
            predicate @ (TargetPredicate::PermanentCharacteristics { .. }
            | TargetPredicate::WhiteEnchantmentWithoutCumulativeUpkeep),
            crate::state::TargetRef::Object(object),
        ) => permanent_characteristics_match(engine, *object, predicate, None, None),
        (
            TargetPredicate::PermanentWithoutKeyword {
                required_types,
                keyword,
            },
            crate::state::TargetRef::Object(object),
        ) => permanent_without_keyword_match(engine, *object, required_types, *keyword),
        (
            predicate @ (TargetPredicate::PermanentAttachedToTypes { .. }
            | TargetPredicate::PermanentAttachedToTypesByController { .. }),
            crate::state::TargetRef::Object(object),
        ) => attachment_target::predicate_matches(engine, predicate, *object, source_controller),
        (
            TargetPredicate::ObjectNumericComparison(comparison),
            crate::state::TargetRef::Object(object),
        ) => numeric_target::matches(engine, *object, comparison, variables),
        (TargetPredicate::SpellColors(colors), crate::state::TargetRef::Object(object)) => {
            colored_spell_matches(engine, *object, colors)
        }
        (TargetPredicate::SpellOrPermanent, crate::state::TargetRef::Object(object)) => {
            engine.object(*object).is_some_and(|value| {
                matches!(value.role, ObjectRole::Spell(_) | ObjectRole::Permanent(_))
            })
        }
        (
            TargetPredicate::SpellOrPermanentColors(colors),
            crate::state::TargetRef::Object(object),
        ) => colored_spell_or_permanent_matches(engine, *object, colors),
        // "Counter target spell if it's red" restricts nothing about the
        // target; its resolution checks the color instead.
        (
            TargetPredicate::SpellOrPermanentColorsConditional(_),
            crate::state::TargetRef::Object(object),
        ) => engine.object(*object).is_some_and(|value| {
            matches!(value.role, ObjectRole::Spell(_) | ObjectRole::Permanent(_))
        }),
        (
            TargetPredicate::SpellOrCreatureColors(colors),
            crate::state::TargetRef::Object(object),
        ) => colored_spell_or_creature_matches(engine, *object, colors),
        (
            predicate @ (TargetPredicate::SourceControllerGraveyardCreatureWithMutate
            | TargetPredicate::SourceControllerZoneCardsWithAnySubtype { .. }
            | TargetPredicate::SourceControllerZoneCards { .. }
            | TargetPredicate::SourceControllerZoneCardsWithColors { .. }
            | TargetPredicate::ZoneCards { .. }),
            crate::state::TargetRef::Object(object),
        ) => zone_card_predicate_matches(engine, predicate, source_controller, *object),
        _ => false,
    }
}

fn spell_target_matches(engine: RulesQuery<'_>, object: ObjectId) -> bool {
    engine
        .object(object)
        .is_some_and(|value| matches!(value.role, ObjectRole::Spell(_)))
}

fn snow_land_matches(engine: RulesQuery<'_>, object: ObjectId) -> bool {
    let Some(land) = engine.pack.catalog().registries.card_types.id_for("Land") else {
        return false;
    };
    let Some(snow) = engine.pack.catalog().registries.supertypes.id_for("Snow") else {
        return false;
    };
    engine
        .object(object)
        .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)))
        && engine
            .current_characteristics_shared(object)
            .is_ok_and(|current| {
                current.type_line.card_types.contains(&land)
                    && current.type_line.supertypes.contains(&snow)
            })
}

pub(super) fn permanent_type_colors_match(
    engine: RulesQuery<'_>,
    object: ObjectId,
    card_types: &[vizier_content_magic::CardTypeId],
    colors: &[vizier_content_magic::ManaColor],
) -> bool {
    engine
        .object(object)
        .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)))
        && engine
            .current_characteristics_shared(object)
            .is_ok_and(|current| {
                card_types
                    .iter()
                    .all(|card_type| current.type_line.card_types.contains(card_type))
                    && colors.iter().any(|color| current.colors.contains(*color))
            })
}

fn combat_history_predicate_matches(
    engine: RulesQuery<'_>,
    predicate: &TargetPredicate,
    target: &crate::state::TargetRef,
) -> Option<bool> {
    match (predicate, target) {
        (TargetPredicate::PlayerAttackedThisTurn, crate::state::TargetRef::Player(player)) => {
            Some(player_attacked_this_turn(engine, *player))
        }
        (TargetPredicate::CreatureDealtDamageThisTurn, crate::state::TargetRef::Object(object)) => {
            Some(creature_dealt_damage_this_turn_matches(engine, *object))
        }
        _ => None,
    }
}

fn creature_dealt_damage_this_turn_matches(engine: RulesQuery<'_>, object: ObjectId) -> bool {
    object_has_type(engine, object, engine.pack.creature_type())
        && super::damage_history::matches_any(engine, &crate::state::ObjectReference::Live(object))
}

pub(super) fn player_attacked_this_turn(engine: RulesQuery<'_>, player: PlayerId) -> bool {
    engine.player_is_playing(player)
        && engine.player(player).is_some_and(|state| {
            state.turn_usage.turn == engine.active_flow().turn.turn
                && state.turn_usage.attacks_declared > 0_i64.into()
        })
}

/// Matches the zone-card predicates, which all name a zone and card types.
fn zone_card_predicate_matches(
    engine: RulesQuery<'_>,
    predicate: &TargetPredicate,
    source_controller: PlayerId,
    object: ObjectId,
) -> bool {
    match predicate {
        TargetPredicate::SourceControllerGraveyardCreatureWithMutate => {
            super::mutate::graveyard_target(engine, object, source_controller)
        }
        TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue {
            zone,
            card_types,
            maximum_mana_value,
        } => {
            source_controller_zone_card_matches(
                engine,
                *zone,
                source_controller,
                object,
                card_types,
                None,
            ) && engine
                .object_reference_mana_value(&ObjectReference::Live(object))
                .is_some_and(|value| value <= i64::from(*maximum_mana_value).into())
        }
        TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
            zone,
            card_types,
            required_subtypes,
            maximum_mana_value,
        } => zone_card_characteristics::matches(
            engine,
            *zone,
            source_controller,
            object,
            card_types,
            required_subtypes,
            *maximum_mana_value,
        ),
        TargetPredicate::SourceControllerZoneCardsWithAnySubtype { zone, subtypes } => {
            source_controller_zone_card_matches(engine, *zone, source_controller, object, &[], None)
                && engine.current_characteristics(object).is_ok_and(|current| {
                    subtypes
                        .iter()
                        .any(|subtype| current.type_line.subtypes.contains(subtype))
                })
        }
        TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype { zone, subtypes } => {
            let Some(creature) = engine
                .pack
                .catalog()
                .registries
                .card_types
                .id_for("Creature")
            else {
                return false;
            };
            source_controller_zone_card_matches(
                engine,
                *zone,
                source_controller,
                object,
                &[creature],
                None,
            ) && engine.current_characteristics(object).is_ok_and(|current| {
                subtypes
                    .iter()
                    .any(|subtype| current.type_line.subtypes.contains(subtype))
            })
        }
        TargetPredicate::SourceControllerZoneCards { zone, card_types } => {
            source_controller_zone_card_matches(
                engine,
                *zone,
                source_controller,
                object,
                card_types,
                None,
            )
        }
        TargetPredicate::SourceControllerZoneCardsWithColors {
            zone,
            card_types,
            colors,
        } => source_controller_zone_card_matches(
            engine,
            *zone,
            source_controller,
            object,
            card_types,
            Some(colors),
        ),
        TargetPredicate::ZoneCards {
            zone,
            card_types,
            required_supertypes,
            required_subtypes,
        } => zone_card_matches_with_subtypes(
            engine,
            *zone,
            card_types,
            required_supertypes,
            required_subtypes,
            object,
        ),
        _ => false,
    }
}

fn defending_player_permanent_types_match(
    engine: RulesQuery<'_>,
    card_types: &[vizier_content_magic::CardTypeId],
    object: ObjectId,
    defender: PlayerId,
) -> bool {
    card_types
        .iter()
        .copied()
        .any(|card_type| object_has_type(engine, object, Some(card_type)))
        && engine
            .object(object)
            .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)))
        && engine.controller(object) == Some(defender)
}

fn colored_spell_or_permanent_matches(
    engine: RulesQuery<'_>,
    object: ObjectId,
    colors: &[vizier_content_magic::ManaColor],
) -> bool {
    engine
        .object(object)
        .is_some_and(|value| matches!(value.role, ObjectRole::Spell(_) | ObjectRole::Permanent(_)))
        && engine
            .current_characteristics_shared(object)
            .is_ok_and(|current| colors.iter().any(|color| current.colors.contains(*color)))
}

fn colored_spell_or_creature_matches(
    engine: RulesQuery<'_>,
    object: ObjectId,
    colors: &[vizier_content_magic::ManaColor],
) -> bool {
    engine
        .object(object)
        .is_some_and(|value| match &value.role {
            ObjectRole::Spell(_) => true,
            ObjectRole::Permanent(_) => {
                engine
                    .current_characteristics_shared(object)
                    .is_ok_and(|current| {
                        engine.pack.creature_type().is_some_and(|creature_type| {
                            current.type_line.card_types.contains(&creature_type)
                        })
                    })
            }
            _ => false,
        })
        && engine
            .current_characteristics_shared(object)
            .is_ok_and(|current| colors.iter().any(|color| current.colors.contains(*color)))
}

fn noncreature_spell_matches(engine: RulesQuery<'_>, object: ObjectId) -> bool {
    // A spell has its card types on the stack (112.1, 205.2a). The
    // permanent filter only sees objects on the battlefield.
    spell_target_matches(engine, object)
        && !object_card_has_type(engine, object, engine.pack.creature_type())
}

pub(super) fn source_controller_zone_card_matches(
    engine: RulesQuery<'_>,
    zone: vizier_content_magic::AbilityZone,
    source_controller: PlayerId,
    object: ObjectId,
    card_types: &[vizier_content_magic::CardTypeId],
    colors: Option<&[vizier_content_magic::ManaColor]>,
) -> bool {
    let location = match zone {
        vizier_content_magic::AbilityZone::Library => {
            Some(engine.location(ZoneKind::Library, Some(source_controller)))
        }
        vizier_content_magic::AbilityZone::Graveyard => {
            Some(engine.location(ZoneKind::Graveyard, Some(source_controller)))
        }
        _ => None,
    };
    location.is_some_and(|location| {
        engine.object(object).is_some_and(|state| {
            state.location == location
                && matches!(state.role, ObjectRole::ZoneCard)
                && (card_types.is_empty()
                    || card_types
                        .iter()
                        .copied()
                        .any(|card_type| object_card_has_type(engine, object, Some(card_type))))
                && colors.is_none_or(|colors| {
                    engine.current_characteristics(object).is_ok_and(|current| {
                        colors.iter().any(|color| match color {
                            vizier_content_magic::ManaColor::Colorless => {
                                current.colors.bits() == 0
                            }
                            _ => current.colors.contains(*color),
                        })
                    })
                })
        })
    })
}

fn planeswalker_target_matches<'a>(engine: impl Into<RulesQuery<'a>>, object: ObjectId) -> bool {
    let engine = engine.into();
    engine
        .object(object)
        .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)))
        && object_has_type(engine, object, engine.pack.planeswalker_type())
}

fn creature_or_planeswalker_target_matches(engine: RulesQuery<'_>, object: ObjectId) -> bool {
    planeswalker_target_matches(engine, object)
        || (engine
            .object(object)
            .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)))
            && object_has_type(engine, object, engine.pack.creature_type()))
}

fn attacking_source_controller_creature_matches<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
    source_controller: PlayerId,
    excluded_keywords: &[KeywordAbilityId],
) -> bool {
    let engine = engine.into();
    object_has_type(engine, object, engine.pack.creature_type())
        && engine
            .object(object)
            .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)))
        && engine.current_characteristics(object).is_ok_and(|current| {
            !excluded_keywords
                .iter()
                .any(|keyword| current.keywords.contains(keyword))
        })
        && engine.active_flow().combat.as_ref().is_some_and(|combat| {
            combat.attackers.iter().any(|attacker| {
                attacker.attacker == object
                    && attacker.current_defender
                        == Some(crate::state::DefenderRef::Player(source_controller))
            })
        })
}

fn creature_stat_limit_matches(
    engine: RulesQuery<'_>,
    object: ObjectId,
    predicate: &TargetPredicate,
    source_controller: PlayerId,
) -> bool {
    let controller_matches = match predicate {
        TargetPredicate::CreaturePowerAtMost(_) => true,
        TargetPredicate::CreatureToughnessAtMost { controller, .. } => match controller {
            TargetControllerRelation::Any => true,
            TargetControllerRelation::SourceController => {
                engine.controller(object) == Some(source_controller)
            }
            TargetControllerRelation::OpponentOfSourceController => engine
                .controller(object)
                .is_some_and(|value| engine.players_are_opponents(source_controller, value)),
            TargetControllerRelation::NotSourceController => {
                target_helpers::different_controller(engine, object, Some(source_controller))
            }
            TargetControllerRelation::ControllerControlsBasicLand(_) => false,
        },
        _ => false,
    };
    controller_matches
        && engine
            .object(object)
            .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)))
        && object_has_type(engine, object, engine.pack.creature_type())
        && engine
            .current_characteristics_shared(object)
            .is_ok_and(|current| {
                let (value, maximum) = match predicate {
                    TargetPredicate::CreaturePowerAtMost(maximum) => (current.power, *maximum),
                    TargetPredicate::CreatureToughnessAtMost { maximum, .. } => {
                        (current.toughness, *maximum)
                    }
                    _ => return false,
                };
                value.is_some_and(|value| value <= crate::state::GameInt::new(maximum))
            })
}

fn creature_power_toughness_matches(
    engine: RulesQuery<'_>,
    object: ObjectId,
    power: i64,
    toughness: i64,
) -> bool {
    engine
        .object(object)
        .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)))
        && object_has_type(engine, object, engine.pack.creature_type())
        && engine
            .current_characteristics_shared(object)
            .is_ok_and(|current| {
                current.power == Some(crate::state::GameInt::new(power))
                    && current.toughness == Some(crate::state::GameInt::new(toughness))
            })
}

fn creature_tap_state_controller_matches(
    engine: RulesQuery<'_>,
    object: ObjectId,
    source_controller: PlayerId,
    relation: TargetControllerRelation,
    tapped: bool,
) -> bool {
    controller_relation_matches(engine, object, source_controller, relation)
        && object_has_type(engine, object, engine.pack.creature_type())
        && engine.object(object).is_some_and(
            |value| matches!(&value.role, ObjectRole::Permanent(permanent) if permanent.tapped == tapped),
        )
}

fn controller_relation_matches(
    engine: RulesQuery<'_>,
    object: ObjectId,
    source_controller: PlayerId,
    relation: TargetControllerRelation,
) -> bool {
    match relation {
        TargetControllerRelation::Any => true,
        TargetControllerRelation::SourceController => {
            engine.controller(object) == Some(source_controller)
        }
        TargetControllerRelation::OpponentOfSourceController => engine
            .controller(object)
            .is_some_and(|controller| engine.players_are_opponents(source_controller, controller)),
        TargetControllerRelation::NotSourceController => {
            target_helpers::different_controller(engine, object, Some(source_controller))
        }
        TargetControllerRelation::ControllerControlsBasicLand(_) => false,
    }
}

fn blocking_creature_controller_matches(
    engine: RulesQuery<'_>,
    object: ObjectId,
    source_controller: PlayerId,
    relation: TargetControllerRelation,
) -> bool {
    target_helpers::combat_creature_matches(engine, object, &TargetPredicate::BlockingCreature)
        && controller_relation_matches(engine, object, source_controller, relation)
}

fn tapped_creature_controller_relation(predicate: &TargetPredicate) -> TargetControllerRelation {
    match predicate {
        TargetPredicate::TappedCreatureControlledBy(relation)
        | TargetPredicate::UntappedCreatureControlledBy(relation) => *relation,
        _ => TargetControllerRelation::Any,
    }
}

fn tapped_creature_state(predicate: &TargetPredicate) -> bool {
    !matches!(predicate, TargetPredicate::UntappedCreatureControlledBy(_))
}

pub(super) fn object_has_type<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
    card_type: Option<vizier_content_magic::CardTypeId>,
) -> bool {
    let engine = engine.into();
    let permanent = engine
        .object(object)
        .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)));
    permanent && object_card_has_type(engine, object, card_type)
}

pub(super) fn object_card_has_type<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
    card_type: Option<vizier_content_magic::CardTypeId>,
) -> bool {
    let engine = engine.into();
    card_type.is_some_and(
        |card_type| match engine.current_characteristics_shared(object) {
            Ok(current) => current.type_line.card_types.contains(&card_type),
            Err(_) => object_copiable_card_has_type(engine, object, card_type),
        },
    )
}

fn object_copiable_card_has_type(
    engine: RulesQuery<'_>,
    object: ObjectId,
    card_type: vizier_content_magic::CardTypeId,
) -> bool {
    let Some(card_like) = engine
        .object(object)
        .and_then(|object| object.representation.card_like())
    else {
        return false;
    };
    if let Some(copy) = &card_like.copy {
        return copy.copiable.type_line.card_types.contains(&card_type);
    }
    if let Some(rule) = card_like.face.face_down {
        return engine
            .characteristic_rules
            .face_down_values(rule)
            .is_some_and(|values| values.type_line.card_types.contains(&card_type));
    }
    match &card_like.substrate {
        crate::state::CardSubstrate::Opaque { .. } => false,
        crate::state::CardSubstrate::Components { definition, .. }
        | crate::state::CardSubstrate::Virtual { definition, .. } => engine
            .pack
            .catalog()
            .face(card_like.face.face)
            .is_some_and(|face| {
                face.card == *definition && face.type_line.card_types.contains(&card_type)
            }),
        crate::state::CardSubstrate::Token { definition, .. } => engine
            .pack
            .catalog()
            .token(*definition)
            .is_some_and(|token| token.type_line.card_types.contains(&card_type)),
    }
}

fn object_copiable_has_subtype(
    engine: RulesQuery<'_>,
    object: ObjectId,
    subtype: vizier_content_magic::SubtypeId,
) -> bool {
    let Some(card_like) = engine
        .object(object)
        .and_then(|object| object.representation.card_like())
    else {
        return false;
    };
    if let Some(copy) = &card_like.copy {
        return copy.copiable.type_line.subtypes.contains(&subtype);
    }
    if let Some(rule) = card_like.face.face_down {
        return engine
            .characteristic_rules
            .face_down_values(rule)
            .is_some_and(|values| values.type_line.subtypes.contains(&subtype));
    }
    let card_like = card_like.top_component();
    match &card_like.substrate {
        crate::state::CardSubstrate::Opaque { .. } => false,
        crate::state::CardSubstrate::Components { definition, .. }
        | crate::state::CardSubstrate::Virtual { definition, .. } => engine
            .pack
            .catalog()
            .face(card_like.face.face)
            .is_some_and(|face| {
                face.card == *definition && face.type_line.subtypes.contains(&subtype)
            }),
        crate::state::CardSubstrate::Token { definition, .. } => engine
            .pack
            .catalog()
            .token(*definition)
            .is_some_and(|token| token.type_line.subtypes.contains(&subtype)),
    }
}

#[cfg(test)]
#[path = "query_tests.rs"]
mod tests;

fn damageable_permanent_matches(engine: RulesQuery<'_>, object: ObjectId) -> bool {
    engine
        .object(object)
        .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)))
        && engine
            .current_characteristics_shared(object)
            .is_ok_and(|current| {
                engine
                    .pack
                    .damageable_types()
                    .iter()
                    .flatten()
                    .any(|card_type| current.type_line.card_types.contains(card_type))
            })
}

fn colored_spell_matches(
    engine: RulesQuery<'_>,
    object: ObjectId,
    colors: &[vizier_content_magic::ManaColor],
) -> bool {
    spell_target_matches(engine, object)
        && engine
            .current_characteristics_shared(object)
            .is_ok_and(|current| colors.iter().any(|color| current.colors.contains(*color)))
}

fn face_down_creature_matches(engine: RulesQuery<'_>, object: vizier_core::ObjectId) -> bool {
    let Some(creature) = engine.pack.creature_type() else {
        return false;
    };
    engine.object(object).is_some_and(|state| {
        matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
            && state
                .representation
                .card_like()
                .is_some_and(|card| card.face.face_down.is_some())
    }) && permanent_type_matches(engine, object, &[creature])
}

fn context_predicate_matches(
    engine: RulesQuery<'_>,
    predicate: &TargetPredicate,
    source_controller: PlayerId,
    source: &ObjectReference,
    variables: Option<&BTreeMap<VariableId, crate::state::GameInt>>,
    target: &crate::state::TargetRef,
    context: TargetingContext,
) -> bool {
    match predicate {
        TargetPredicate::CapturedDamageRecipientCreature => {
            super::captured_damage_recipient_target::matches(
                engine,
                target,
                context.observation.damage(),
            )
        }
        TargetPredicate::CapturedCombatDamageGraveyardSpell => {
            super::token_damage_target::matches(engine, target, context.observation.damage())
        }
        TargetPredicate::DefendingPlayerCreature
            if let TargetObservation::DefendingPlayer(defender) = context.observation =>
        {
            matches!(
                (target, defender),
                (crate::state::TargetRef::Object(object), Some(player))
                    if target_helpers::defending_player_creature(engine, *object, player)
            )
        }
        TargetPredicate::DefendingPlayerPermanentTypes(card_types)
            if let TargetObservation::DefendingPlayer(defender) = context.observation =>
        {
            matches!(
                (target, defender),
                (crate::state::TargetRef::Object(object), Some(player))
                    if defending_player_permanent_types_match(engine, card_types, *object, player)
            )
        }
        TargetPredicate::TargetPlayerZoneCards {
            zone, card_types, ..
        } => player_zone::matches(engine, target, (*zone, card_types), context.target_player),
        TargetPredicate::CreatureWithAttachedAura => {
            attached_aura_target::matches_target(engine, target, source)
        }
        TargetPredicate::PermanentCharacteristics { .. }
        | TargetPredicate::WhiteEnchantmentWithoutCumulativeUpkeep => match target {
            crate::state::TargetRef::Object(object) => permanent_characteristics_match(
                engine,
                *object,
                predicate,
                Some(source_controller),
                Some(source),
            ),
            crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => false,
        },
        TargetPredicate::PermanentWithoutKeyword {
            required_types,
            keyword,
        } => match target {
            crate::state::TargetRef::Object(object) => {
                permanent_without_keyword_match(engine, *object, required_types, *keyword)
            }
            crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => false,
        },
        TargetPredicate::FaceDownCreature => match target {
            crate::state::TargetRef::Object(object) => face_down_creature_matches(engine, *object),
            crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => false,
        },
        TargetPredicate::PermanentNotEnchanted => match target {
            crate::state::TargetRef::Object(object) => {
                permanent_not_enchanted_match(engine, *object)
            }
            crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => false,
        },
        TargetPredicate::Historic => {
            matches!(target, crate::state::TargetRef::Object(object) if super::query_historic_target::matches(engine, *object))
        }
        TargetPredicate::PermanentTypesOtherThanAttachedObject(card_types) => match target {
            crate::state::TargetRef::Object(object) => {
                let attached = attached_object_for_reference(engine, source);
                permanent_types_other_than_attached(engine, card_types, attached, *object)
            }
            crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => false,
        },
        TargetPredicate::SpellCharacteristics {
            required_types,
            controller,
            excluding_abilities_from_other_sources,
        } => match target {
            crate::state::TargetRef::Object(object) => spell_characteristics_match(
                engine,
                *object,
                required_types,
                *controller,
                source_controller,
                source,
                *excluding_abilities_from_other_sources,
            ),
            crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => false,
        },
        TargetPredicate::SpellCardTypesTargetingSourceControllerPermanent {
            card_types,
            aura_subtype,
        } => match target {
            crate::state::TargetRef::Object(object) => {
                spell_types_targeting_source_controller_permanent(
                    engine,
                    *object,
                    card_types,
                    *aura_subtype,
                    source_controller,
                )
            }
            crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => false,
        },
        TargetPredicate::SpellTargetingSource => match target {
            crate::state::TargetRef::Object(object) => engine
                .reference_object(source)
                .zip(engine.object(*object))
                .is_some_and(|(source, value)| match &value.role {
                    ObjectRole::Spell(spell) => spell
                        .choices
                        .targets()
                        .any(|target| target == &crate::state::TargetRef::Object(source.id)),
                    _ => false,
                }),
            _ => false,
        },
        TargetPredicate::SpellTargetingSourceControllerPermanent {
            card_types,
            subtypes,
        } => match target {
            crate::state::TargetRef::Object(object) => {
                spell_targeting_source_controller_permanent_matches(
                    engine,
                    *object,
                    card_types,
                    subtypes,
                    source_controller,
                )
            }
            crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => false,
        },
        TargetPredicate::PermanentTypesMatchingTarget { matching_types, .. } => match target {
            crate::state::TargetRef::Object(object) => context.matching_target.map_or_else(
                || permanent_type_matches(engine, *object, matching_types),
                |matching_target| {
                    permanent_types_matching_target_matches(
                        engine,
                        *object,
                        matching_target,
                        matching_types,
                    )
                },
            ),
            crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => false,
        },
        TargetPredicate::PermanentOtherThanTarget { .. } => match target {
            crate::state::TargetRef::Object(object) => {
                context.matching_target != Some(*object)
                    && engine
                        .object(*object)
                        .is_some_and(|object| matches!(&object.role, ObjectRole::Permanent(_)))
            }
            crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => false,
        },
        TargetPredicate::PermanentTypesOtherThanTarget { card_types, .. } => match target {
            crate::state::TargetRef::Object(object) => {
                context.matching_target != Some(*object)
                    && permanent_type_matches(engine, *object, card_types)
            }
            crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => false,
        },
        TargetPredicate::CreatureWithoutSharedTypesWithTarget { .. } => match target {
            crate::state::TargetRef::Object(object) => context.matching_target.map_or_else(
                || super::fight::is_creature_target(engine, *object),
                |first| super::fight::target_matches(engine, first, *object),
            ),
            crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => false,
        },
        TargetPredicate::SpellWithSingleTargetAtChosenXHalfManaValue => match target {
            crate::state::TargetRef::Object(object) => {
                spell_with_single_target_at_chosen_x_half_mana_value(engine, *object, variables)
            }
            _ => false,
        },
        TargetPredicate::SourceControllerLibraryCardWithSourceManaValue
        | TargetPredicate::SourceControllerLibraryCreatureCardWithSourceManaValue => {
            super::query_transmute::matches(engine, predicate, source_controller, source, target)
        }
        TargetPredicate::CreatureBlockedBySource
        | TargetPredicate::CreatureBlockingOrBlockedBySource => {
            creature_combat_relation(engine, predicate, source, target)
        }
        _ => predicate_matches(engine, predicate, source_controller, variables, target),
    }
}
