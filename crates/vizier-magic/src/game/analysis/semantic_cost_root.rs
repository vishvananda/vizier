//! Sparse cost roots hold observed objects and exact hidden-zone cardinalities.
//! They use the shared root reducer, but do not start a synthetic rules boundary.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::{BTreeMap, BTreeSet};

use super::{
    SemanticReferenceGraph, SemanticRootHypothesis, SemanticSetup, retained::Successor, setup_error,
};
use crate::state::{
    COMBAT_DAMAGE_PREVENTION_PREDICATE, DAMAGE_PREVENTION_REPLACEMENT_CLASS, Duration, EffectKind,
    LastKnownId, ObjectReference, RuleQueryKind, TypedValue, ZoneKind,
};
use crate::{
    AnalysisHandle, CardPack, MagicEngine, RecipientPaymentFacts, RegionObjectKnowledge,
    SemanticCostSource, SemanticDesignation, SemanticIncarnation, SemanticObjectReference,
    SemanticObjectState, SemanticSnapshotHandle, SemanticSnapshotIdentity, SemanticStackReferences,
    SimulationError,
};
use vizier_content_magic::CardDefId;
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_rules::ProposalKind;

#[path = "semantic_cost_effects.rs"]
mod effects;

#[derive(Clone, Copy)]
pub(super) enum RootCompletion<'a> {
    Complete,
    Cost(&'a RecipientPaymentFacts),
}

impl RootCompletion<'_> {
    pub(super) fn bind_inspection(
        self,
        engine: &MagicEngine,
        graph: &SemanticReferenceGraph,
        hypothesis: &SemanticRootHypothesis,
        bindings: &mut BTreeMap<AnalysisHandle, ObjectId>,
    ) -> Result<(), SimulationError> {
        super::inspection::bind(engine, graph, hypothesis, bindings, self)
    }

    pub(super) fn library_object(
        self,
        engine: &MagicEngine,
        hypothesis: &SemanticRootHypothesis,
        owner: PlayerId,
        depth: u32,
    ) -> Result<ObjectId, SimulationError> {
        let hidden = hypothesis
            .libraries
            .get(&owner)
            .ok_or(SimulationError::InvalidObservation)?
            .len();
        let library = engine.objects_in(engine.location(ZoneKind::Library, Some(owner)));
        let library = library
            .get(..hidden)
            .ok_or(SimulationError::InvalidObservation)?;
        let rank = match self {
            Self::Complete => usize::try_from(depth).map_err(|_| SimulationError::WorkBudget)?,
            Self::Cost(facts) => {
                let inventory = facts
                    .library(owner)
                    .ok_or(SimulationError::InvalidObservation)?;
                if inventory.complete_order().is_some() {
                    usize::try_from(depth).map_err(|_| SimulationError::WorkBudget)?
                } else {
                    if library.len() < inventory.positions().len() {
                        return Err(SimulationError::InvalidObservation);
                    }
                    inventory
                        .positions()
                        .keys()
                        .position(|position| *position == depth)
                        .ok_or(SimulationError::InvalidObservation)?
                }
            }
        };
        library
            .iter()
            .rev()
            .nth(rank)
            .copied()
            .ok_or(SimulationError::InvalidObservation)
    }

    fn retained_cards(
        self,
        graph: &SemanticReferenceGraph,
    ) -> Result<Vec<&SemanticSnapshotIdentity>, SimulationError> {
        if matches!(self, Self::Complete) {
            return Ok(Vec::new());
        }
        let mut incarnations = BTreeSet::new();
        let mut cards = Vec::new();
        for snapshot in &graph.snapshots {
            let SemanticIncarnation::Departed(incarnation) = snapshot.incarnation else {
                continue;
            };
            // One witness stands for the explicitly shared incarnation. Its
            // additional captures are installed before that witness retires.
            if !incarnations.insert(incarnation) {
                if snapshot.representation.leaves_no_card() {
                    return Err(SimulationError::IncompleteKnowledge);
                }
                continue;
            }
            if !snapshot.representation.leaves_no_card() && !super::opaque::cost_row(self, snapshot)
            {
                snapshot
                    .representation
                    .card_definition()
                    .ok_or(SimulationError::IncompleteKnowledge)?;
                cards.push(snapshot);
            }
        }
        Ok(cards)
    }

    pub(super) fn append_retained_witnesses(
        self,
        graph: &SemanticReferenceGraph,
        decks: &mut [(PlayerId, Vec<CardDefId>)],
    ) -> Result<(), SimulationError> {
        for snapshot in self.retained_cards(graph)? {
            let (_, deck) = decks
                .iter_mut()
                .find(|(player, _)| *player == snapshot.owner)
                .ok_or(SimulationError::InvalidObservation)?;
            deck.push(
                snapshot
                    .representation
                    .card_definition()
                    .ok_or(SimulationError::IncompleteKnowledge)?,
            );
        }
        Ok(())
    }

    pub(super) fn bind_retained_witnesses<'a>(
        self,
        engine: &MagicEngine,
        graph: &'a SemanticReferenceGraph,
        successors: Vec<(&'a SemanticSnapshotIdentity, Successor<'a>)>,
    ) -> Result<Vec<(&'a SemanticSnapshotIdentity, Successor<'a>)>, SimulationError> {
        if matches!(self, Self::Complete) {
            return Ok(successors);
        }
        let cards = self.retained_cards(graph)?;
        if !cards.is_empty()
            || graph.snapshots.iter().any(|snapshot| {
                super::opaque::cost_row(self, snapshot)
                    && matches!(snapshot.incarnation, SemanticIncarnation::Departed(_))
            })
        {
            require_frozen_source_coverage(engine, graph)?;
        }
        let mut offsets = BTreeMap::<PlayerId, usize>::new();
        let mut result = Vec::new();
        for snapshot in cards.iter().rev() {
            let library =
                engine.objects_in(engine.location(ZoneKind::Library, Some(snapshot.owner)));
            let offset = offsets.entry(snapshot.owner).or_default();
            let object = library
                .iter()
                .rev()
                .nth(*offset)
                .copied()
                .ok_or(SimulationError::Construction)?;
            *offset += 1;
            let definition = snapshot
                .representation
                .card_definition()
                .ok_or(SimulationError::IncompleteKnowledge)?;
            if engine.card_definition(object) != Some(definition)
                || engine.owner(object) != Some(snapshot.owner)
            {
                return Err(SimulationError::Construction);
            }
            result.push((
                *snapshot,
                Successor::Independent {
                    object,
                    owner: snapshot.owner,
                    definition,
                },
            ));
        }
        result.reverse();
        Ok(result)
    }

    pub(super) fn finish(
        self,
        setup: SemanticSetup,
        graph: &SemanticReferenceGraph,
        snapshots: &BTreeMap<SemanticSnapshotHandle, LastKnownId>,
    ) -> Result<MagicEngine, SimulationError> {
        match self {
            Self::Complete => super::finish_setup(setup, graph),
            Self::Cost(facts) => {
                let mut engine = setup.finish_at_observed_boundary().map_err(setup_error)?;
                let mut regions = BTreeMap::new();
                for player in &graph.players {
                    for (kind, inventory) in [
                        (ZoneKind::Library, facts.library(player.id)),
                        (ZoneKind::Hand, facts.hand(player.id)),
                    ] {
                        let inventory = inventory.ok_or(SimulationError::InvalidObservation)?;
                        let location = engine.location(kind, Some(player.id));
                        let objects = engine
                            .objects_in(location)
                            .iter()
                            .copied()
                            .map(ObjectReference::Live)
                            .collect::<Vec<_>>();
                        let knowledge = if usize::try_from(inventory.count()).ok()
                            == Some(objects.len())
                            && (kind != ZoneKind::Library
                                || (inventory.complete_order().is_some()
                                    && !facts.has_unpositioned_member_identity(graph, player.id)))
                        {
                            RegionObjectKnowledge::complete(objects)
                        } else {
                            let mut positions = BTreeMap::new();
                            if kind == ZoneKind::Library {
                                if objects.len() < inventory.positions().len() {
                                    return Err(SimulationError::IncompleteKnowledge);
                                }
                                for ((depth, definition), object) in inventory
                                    .positions()
                                    .iter()
                                    .zip(engine.objects_in(location).iter().rev())
                                {
                                    if engine.card_definition(*object) != Some(*definition) {
                                        return Err(SimulationError::InvalidObservation);
                                    }
                                    positions.insert(*depth, ObjectReference::Live(*object));
                                }
                            }
                            RegionObjectKnowledge::partial(inventory.count(), objects, positions)
                                .ok_or(SimulationError::InvalidObservation)?
                        };
                        regions.insert(location, knowledge);
                    }
                }
                engine.install_cost_query_regions(regions)?;
                let unlinked = self
                    .retained_cards(graph)?
                    .into_iter()
                    .chain(graph.snapshots.iter().filter(|snapshot| {
                        super::opaque::cost_row(self, snapshot)
                            && matches!(snapshot.incarnation, SemanticIncarnation::Departed(_))
                    }))
                    .map(|snapshot| {
                        let id = snapshots
                            .get(&snapshot.handle)
                            .ok_or(SimulationError::Construction)?;
                        engine
                            .rules_query()
                            .last_known(*id)
                            .map(|known| known.object.id)
                            .ok_or(SimulationError::Construction)
                    })
                    .collect::<Result<_, _>>()?;
                engine.install_cost_unlinked_sources(unlinked)?;
                engine.install_cost_outside_game_counts(
                    graph
                        .players
                        .iter()
                        .filter(|player| player.id != graph.viewer && player.outside_game != 0)
                        .map(|player| (player.id, player.outside_game))
                        .collect(),
                )?;
                Ok(engine)
            }
        }
    }
}

/// The first unlinked-source slice covers floating mana and exact incarnation
/// history. Native physical-lineage readers in other current families still
/// need checked query ports before these roots can admit them. The shared
/// binder restores combat and live relations from recipient references
/// without replaying their causes or following a retained source to its
/// physical successor.
fn require_frozen_source_coverage(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
) -> Result<(), SimulationError> {
    let mut independent_abilities = BTreeSet::new();
    for effect in &graph.effects {
        if !(source_independent_life_paid_mana(effect)
            || source_independent_combat_prevention(effect)
            || source_independent_captured_rule(engine, effect)
            || effects::admits(engine, effect))
        {
            return Err(SimulationError::IncompleteKnowledge);
        }
        if let SemanticCostSource::Ability(handle) = effect.source {
            independent_abilities.insert(handle);
        }
    }
    // A stored scalar reads its recorded value, without following the ability
    // source to a current physical successor. Retain the occurrence as
    // provenance; construction still validates its complete pinned payload.
    let scalar_designations = graph
        .battlefield
        .iter()
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
        .filter(|row| source_independent_stored_designations(row))
        .map(|row| &row.designations)
        .chain(
            graph
                .snapshots
                .iter()
                .filter(|row| source_independent_stored_designations(row))
                .map(|row| &row.designations),
        )
        .flatten();
    independent_abilities.extend(scalar_designations.filter_map(|designation| {
        if let SemanticCostSource::Ability(handle) = designation.source {
            Some(handle)
        } else {
            None
        }
    }));
    if graph.stack.iter().any(stack_needs_linked_source)
        || graph
            .ability_snapshots
            .iter()
            .any(|ability| !independent_abilities.contains(&ability.handle))
        || graph.pending_trigger_order.is_some()
        || graph.players.iter().any(|player| {
            player.designations.iter().any(|designation| {
                !crate::game::ability_resolutions::per_ability_use(designation.kind)
                    && !crate::game::analysis::semantic_designations::combat_opponent(designation)
                    && !source_independent_player_fact(designation)
            })
        })
        || graph
            .battlefield
            .iter()
            .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
            .any(|row| {
                !source_independent_stored_designations(row)
                    || row.references.source.is_some()
                    || row.references.activated.is_some()
                    || row.references.triggered.is_some()
                    || !row.references.target_groups.is_empty()
                    || !row.references.ordered.is_empty()
            })
    {
        return Err(SimulationError::IncompleteKnowledge);
    }
    Ok(())
}

/// A fact that a rule gives to a player, such as the monarch (rule 725), the
/// city's blessing, a prowl type or the player that this player attacked (rule
/// 508.5), holds a plain value. It never asks for the object that caused it.
fn source_independent_player_fact(designation: &SemanticDesignation) -> bool {
    matches!(designation.source, SemanticCostSource::Rule(_))
        && matches!(
            designation.value,
            TypedValue::Bool(_)
                | TypedValue::Integer(_)
                | TypedValue::CreatureType(_)
                | TypedValue::Player(_)
                // The Ring-bearer (rule 701.54a) is a creature on the
                // battlefield, bound as any other row of the graph.
                | TypedValue::Object(SemanticObjectReference::Present(_))
        )
        && matches!(
            designation.duration,
            Duration::Permanent | Duration::UntilEndOfTurn(_) | Duration::UntilEndOfCombat(_)
        )
}

/// Scalar choices read their recorded value and exact source identity. The
/// binder restores that occurrence (including a resolved ability); neither
/// Permanent nor turn duration asks for its physical successor. Phasing's
/// information designation also names its explicit snapshot; the capture
/// owner validates that snapshot against this same current incarnation.
fn source_independent_stored_designations<H>(row: &SemanticObjectState<H>) -> bool {
    row.designations.iter().all(|designation| {
        // A row that the layers read holds a plain value and names a rule.
        if crate::game::analysis::semantic_references::layered_row_admitted(designation) {
            return true;
        }
        // A record of exiled cards names each exact card and never follows a
        // departed card to its physical successor.
        // Room doors use the kind of craft materials, with another rule.
        if let Some(rule) = crate::state::exile_record::entry_rule(designation.kind)
            && designation.source == SemanticCostSource::Rule(rule)
        {
            return matches!(designation.value, TypedValue::Object(_))
                && designation.duration == Duration::Permanent;
        }
        // A prepared copy names the permanent that it copies a face of (rule
        // 722). A payment reads no value of that permanent.
        if designation.kind == crate::state::PREPARED_SOURCE_DESIGNATION {
            return designation.slot == 0
                && designation.source
                    == SemanticCostSource::Rule(crate::game::prepared::PREPARATION_RULE)
                && matches!(designation.value, TypedValue::Object(_))
                && designation.duration == Duration::Permanent;
        }
        // The declaration record of an attacked permanent is read as it is.
        if crate::game::analysis::semantic_designations::declared_permanent(designation) {
            return true;
        }
        // The object that this one chose as it entered is named by its handle
        // while it stays. A payment reads no value of it.
        if crate::game::analysis::semantic_designations::chosen_object(designation) {
            return true;
        }
        // A source of spent mana is named by its handle and followed nowhere
        // else (rule 106.7).
        if crate::game::analysis::semantic_designations::mana_source(designation) {
            return true;
        }
        // The writing ability of a noted player is a definition of the card.
        // A payment reads neither it nor the player (rule 607.2).
        if designation.kind == crate::game::remembered_player::MARKER {
            return matches!(
                designation.value,
                TypedValue::AbilityDefinition(_) | TypedValue::Player(_)
            ) && designation.duration == Duration::Permanent;
        }
        if designation.kind == crate::game::activation::GRANTED_ACTIVATION_MARKER {
            return crate::game::analysis::semantic_designations::granted_activation(designation);
        }
        if designation.kind == crate::game::modes_chosen::MARKER {
            return crate::game::analysis::semantic_designations::chosen_mode(designation);
        }
        if designation.kind == crate::game::trigger_once_each_turn::MARKER {
            // An allowance belongs to this recorded ability and grant occurrence.
            return crate::game::analysis::semantic_designations::trigger_limit(designation);
        }
        if designation.kind == crate::game::craft_activated::USED {
            return designation.slot == 0
                && matches!(designation.value, TypedValue::AbilityDefinition(_))
                && matches!(designation.duration, Duration::UntilEndOfTurn(_))
                && matches!(designation.source, SemanticCostSource::Object(_));
        }
        if designation.kind == crate::state::LAST_AVAILABLE_INFORMATION_DESIGNATION {
            return matches!(
                designation.value,
                TypedValue::Object(SemanticObjectReference::Snapshot(_))
            ) && matches!(designation.duration, Duration::Permanent);
        }
        matches!(
            designation.value,
            TypedValue::CreatureType(_)
                | TypedValue::CardName(_)
                | TypedValue::CardType(_)
                | TypedValue::BasicLandType(_)
                | TypedValue::Color(_)
                | TypedValue::Integer(_)
                | TypedValue::Player(_)
                | TypedValue::Bool(_)
        ) && matches!(
            designation.duration,
            // A suspected creature holds its record while it stays (rule
            // 701.60a).
            Duration::Permanent
                | Duration::UntilEndOfTurn(_)
                // An exerted creature stays tapped in the next untap step
                // (rule 701.43a).
                | Duration::UntilNextStep { .. }
                | Duration::WhileSource(SemanticObjectReference::Present(_))
        )
    })
}

/// Cost-only preparation leaves the stack unresolved. An activated ability
/// may retain its departed source as a last-known snapshot without linking
/// that source to a current card. A trigger may use the same last-known source
/// with object captures. Cost preparation leaves that trigger unresolved, and
/// the shared binder maps each capture to its retained snapshot.
fn stack_needs_linked_source(entry: &SemanticStackReferences) -> bool {
    if entry.references.inherent.is_some() {
        return entry.spell.is_some() || !entry.references.valid_inherent_shape();
    }
    if entry.spell.is_some() {
        return false;
    }
    !matches!(
        (
            &entry.references.source,
            &entry.references.activated,
            &entry.references.triggered,
        ),
        (
            Some(SemanticObjectReference::Present(_) | SemanticObjectReference::Snapshot(_)),
            Some(_),
            None,
        ) | (
            Some(SemanticObjectReference::Present(_) | SemanticObjectReference::Snapshot(_)),
            None,
            Some(_),
        )
    )
}

/// This production permission reads its captured cost/output and controller.
/// Its source remains last-known provenance for the mana unit; the rule never
/// follows that source to a current physical card. Other effect families may
/// read the missing successor and stay outside this cost-root profile.
fn source_independent_life_paid_mana(effect: &crate::SemanticEffectState) -> bool {
    let EffectKind::Query(query) = &effect.kind else {
        return false;
    };
    query.kind == RuleQueryKind::Permission
        && query.query == crate::game::life_paid_mana::LIFE_PAID_MANA_ACTION_RULE
        && query.predicate.is_none()
        && query.priority == 0
        && effect.controller.is_some()
        && matches!(effect.duration, Duration::UntilEndOfTurn(_))
        && matches!(
            effect.source,
            SemanticCostSource::Object(SemanticObjectReference::Snapshot(_))
        )
        && matches!(
            effect.captured.as_slice(),
            [TypedValue::Integer(life), TypedValue::Integer(kind), TypedValue::Integer(amount)]
                if u32::try_from(life.get()).is_ok_and(|value| value > 0)
                    && crate::game::mana::mana_kind_from_tag(kind.get()).is_some()
                    && u32::try_from(amount.get()).is_ok_and(|value| value > 0)
        )
}

/// A global combat shield reads its recorded predicate and shield, not the
/// current physical successor of the spell that created it. The departed
/// source remains a last-known provenance binding in the reconstructed root.
fn source_independent_combat_prevention(effect: &crate::SemanticEffectState) -> bool {
    let EffectKind::Prevention(prevention) = &effect.kind else {
        return false;
    };
    prevention.proposal_kind == ProposalKind::Damage
        && prevention.predicate == Some(COMBAT_DAMAGE_PREVENTION_PREDICATE)
        && prevention.priority == DAMAGE_PREVENTION_REPLACEMENT_CLASS
        && prevention.shield.get() > 0
        && effect.controller.is_some()
        && matches!(effect.duration, Duration::UntilEndOfTurn(_))
        && matches!(
            effect.source,
            SemanticCostSource::Object(SemanticObjectReference::Snapshot(_))
        )
        && effect.captured.is_empty()
}

/// Captured-subject rules read the recorded recipient and exact damage history.
/// Their effect source is provenance only: none follows a physical successor.
/// Keep admission at the shared query family, with its typed subject contract,
/// rather than making each new combat restriction another payment profile.
fn source_independent_captured_rule(
    engine: &MagicEngine,
    effect: &crate::SemanticEffectState,
) -> bool {
    use crate::game::{
        attack_requirement, forced_blocking, regeneration_prohibition, rule_query_effect,
    };

    let EffectKind::Query(query) = &effect.kind else {
        return false;
    };
    if query.query == crate::game::player_rule_effect::PLAYER_STATIC_RULE
        && let [TypedValue::Player(controller), TypedValue::Bool(_)] = effect.captured.as_slice()
    {
        return query.kind == RuleQueryKind::Restriction
            && query.predicate.is_none()
            && query.priority == 0
            && effect.controller == Some(*controller)
            && matches!(effect.duration, Duration::UntilNextTurn { player, .. } if player == *controller)
            && matches!(
                engine
                    .pack
                    .catalog()
                    .program(effect.program)
                    .and_then(vizier_content_magic::decode_player_rule_contribution),
                Some((
                    _,
                    vizier_content_magic::PlayerRuleContribution::AttackDirection(_)
                ))
            );
    }
    let subject = match (query.kind, query.query) {
        (RuleQueryKind::Requirement, attack_requirement::ATTACK_IF_ABLE) => matches!(
            effect.captured.as_slice(),
            [TypedValue::Player(_) | TypedValue::Object(_)]
                | [TypedValue::Object(_), TypedValue::Player(_)]
        ),
        (RuleQueryKind::Restriction, rule_query_effect::CANT_ATTACK) => matches!(
            effect.captured.as_slice(),
            [TypedValue::Player(_) | TypedValue::Object(_)]
        ),
        (RuleQueryKind::Restriction, crate::game::live_rules::LIVE_RULE) => {
            matches!(effect.captured.as_slice(), [TypedValue::Player(_), named @ ..]
                if named.len() <= 2
                    && named.iter().all(|value| matches!(
                        value,
                        TypedValue::Player(_) | TypedValue::Object(_) | TypedValue::Integer(_)
                    )))
        }
        (
            RuleQueryKind::Restriction,
            crate::state::DAMAGE_CANT_BE_PREVENTED
            | crate::state::SOURCE_DAMAGE_CANT_BE_PREVENTED,
        ) => {
            effect.captured.is_empty()
        }
        (RuleQueryKind::Permission, rule_query_effect::CAST_SPELLS_AS_THOUGH_FLASH)
        | (RuleQueryKind::Restriction, rule_query_effect::EXILE_CONTROLLED_UNTIL_END_STEP) => {
            matches!(effect.captured.as_slice(), [TypedValue::Player(player)]
                if effect.controller == Some(*player))
        }
        (
            RuleQueryKind::Permission,
            rule_query_effect::CONTROL_BLOCKERS | rule_query_effect::CONTROL_OPPOSING_BLOCKERS,
        )
        | (
            RuleQueryKind::Restriction,
            rule_query_effect::PLAYER_LIFE_TOTAL_LOCKED
            | rule_query_effect::PLAYER_PROTECTION_FROM_EVERYTHING
            // A rule about players names its player in the capture.
            | crate::game::player_rule_effect::PLAYER_STATIC_RULE
            | rule_query_effect::EXILE_DYING_CREATURES
            | rule_query_effect::EXILE_DYING_OPPOSING_CREATURES
            | rule_query_effect::EXILE_OWNED_CARDS_INSTEAD_OF_GRAVEYARD
            | crate::state::PLANESWALK_BY_DIE_IS_CHAOS
            | crate::state::BLANK_PLANAR_ROLLS_ARE_CHAOS,
        ) => {
            matches!(effect.captured.as_slice(), [TypedValue::Player(_)])
                || query.query == crate::game::player_rule_effect::PLAYER_STATIC_RULE
                    && matches!(
                        effect.captured.as_slice(),
                        [TypedValue::Player(_), TypedValue::Color(_)]
                    )
        }
        (
            RuleQueryKind::Requirement,
            forced_blocking::BLOCKED_IF_ABLE_REQUIREMENT
            | forced_blocking::ALL_ABLE_BLOCK_REQUIREMENT
            | forced_blocking::BLOCK_IF_ABLE_REQUIREMENT
            | crate::game::unblockable::TIMED_BLOCK_REQUIREMENT,
        )
        | (
            RuleQueryKind::Restriction,
            rule_query_effect::CANT_BLOCK
            | rule_query_effect::ASSIGNS_NO_COMBAT_DAMAGE
            | crate::game::unblockable::CANT_BE_BLOCKED
            | crate::game::unblockable::CANT_BE_BLOCKED_BY_DESCRIBED
            | crate::game::unblockable::TIMED_OBJECT_RULE
            | rule_query_effect::CANT_PREVENT_OR_REDIRECT_DAMAGE_TO_OBJECT
            | rule_query_effect::EXILE_DAMAGED_BY_SOURCE_INSTEAD_OF_DYING
            | rule_query_effect::EXILE_DAMAGED_PERMANENTS_INSTEAD_OF_DYING
            | regeneration_prohibition::CANT_BE_REGENERATED
            | regeneration_prohibition::CANT_BE_REGENERATED_BY_SOURCE,
        ) => matches!(effect.captured.as_slice(), [TypedValue::Object(_)]),
        (
            RuleQueryKind::Permission | RuleQueryKind::Restriction | RuleQueryKind::Requirement,
            _,
        ) => false,
    };
    subject
        && query.predicate.is_none()
        && query.priority == 0
        && (matches!(effect.duration, Duration::UntilEndOfTurn(_))
            || (query.kind == RuleQueryKind::Restriction
                && query.query == crate::game::unblockable::TIMED_OBJECT_RULE
                && matches!(effect.duration, Duration::UntilEndOfCombat(_))
                && engine.pack.catalog().program(effect.program).is_some_and(|program| {
                    matches!(
                        vizier_content_magic::decode_timed_object_rule(program),
                        Some((_, vizier_content_magic::StaticRestriction::CantBeBlockedByGreaterPower))
                    )
                }))
            || (matches!(
                query.query,
                rule_query_effect::PLAYER_LIFE_TOTAL_LOCKED
                    | rule_query_effect::PLAYER_PROTECTION_FROM_EVERYTHING
                    | crate::state::PLANESWALK_BY_DIE_IS_CHAOS
            ) && matches!(effect.duration, Duration::UntilNextTurn { .. }))
            || (query.query == crate::state::BLANK_PLANAR_ROLLS_ARE_CHAOS
                && matches!(effect.duration, Duration::UntilOccurrence { .. })))
}

impl MagicEngine {
    pub(in crate::game) fn from_payment_facts_with_bindings(
        match_id: MatchId,
        seed: [u8; 32],
        pack: CardPack,
        graph: &SemanticReferenceGraph,
        facts: &RecipientPaymentFacts,
    ) -> Result<(Self, BTreeMap<AnalysisHandle, ObjectId>), SimulationError> {
        let hypothesis = facts.materialized_hypothesis(graph)?;
        Self::build_semantic_root(
            match_id,
            seed,
            pack,
            graph,
            &hypothesis,
            RootCompletion::Cost(facts),
        )
    }
}
