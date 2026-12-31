//! Direct step-action enumeration (`HypotheticalPosition::legal_actions`) and
//! lightweight `DirectHandleTable` for settled static-free search boards and
//! simple in-flight target/payment windows.
//!
//! Assigns the exact same deterministic [`AnalysisHandle`] numbering as
//! [`super::simulation_bindings::visible_cards`] without constructing a
//! `ViewerProjection`, `MagicView`, `VisiblePermanent`, or `Context`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use smallvec::SmallVec;
use vizier_content_magic::NumberExpr;
use vizier_core::{Hash256, ObjectId, PlayerId};

use super::HypotheticalPosition;
use super::direct_search::{
    card_has_non_battlefield_activated_ability, collect_stack_named, collect_turn_starts,
    decode_direct_handle, direct_creature_pt, direct_lands_allowed_static_free,
    direct_permanent_class, has_extra_playable_or_face_down, lookup_turn_start,
    stack_all_plain_hand_spells,
};
use super::simulation_actions::{
    MAX_SIMULATION_ACTIONS, SimulationAction, SimulationActionKind, SimulationActions,
    SimulationDamage, SimulationTarget,
};
use super::simulation_combat_actions::{
    Attacker, BlockOption, block_assignments, class_subsets, distributions,
};
use super::simulation_decisions::SimpleManaCandidate;
use crate::state::{
    CardSubstrate, CombatStage, ComponentArrangement, ExecutionState, Layer7Anthem, Layer7PtEffect,
    MatchStatus, ObjectReference, ObjectRole, PriorityState, RegionScope, StackChoices, StepKind,
    VisibilityPolicy, ZoneKind,
};
use crate::{AnalysisHandle, AnalysisIdentity, BlockAssignment, MagicCommand, MagicEngine};

#[inline]
fn knowledge_has_no_grants(knowledge: &crate::state::KnowledgeState) -> bool {
    knowledge.viewers.iter().all(|(&viewer, v)| {
        v.controlled_player_grants
            .iter()
            .all(|g| g.player == viewer)
            && v.object_grants.is_empty()
            && v.component_grants.is_empty()
            && v.region_grants.is_empty()
    })
}

#[inline]
fn floating_unit_is_unrestricted(unit: &crate::state::ManaUnit) -> bool {
    unit.cast_only.is_none()
        && unit.riders.is_empty()
        && unit.restrictions.iter().all(|r| {
            matches!(
                r.definition(),
                Some(vizier_content_magic::ManaSpendRestrictionDefinition::ProducedBy(_))
            )
        })
}

fn plain_mana_can_pay_requirements(
    floating: &[crate::state::ManaUnit],
    pool: &[SimpleManaCandidate],
    requirements: &[crate::state::ManaRequirement],
) -> Option<bool> {
    use super::hypothetical::{MANA_KINDS, mana_kind_index};
    use crate::state::{ManaKind, ManaRequirement};

    let mut available = [0_u64; MANA_KINDS.len()];
    for unit in floating
        .iter()
        .chain(pool.iter().map(|source| &source.unit))
    {
        if !floating_unit_is_unrestricted(unit) {
            return None;
        }
        let count = &mut available[mana_kind_index(unit.kind)];
        *count = count.checked_add(u64::try_from(unit.amount.get()).ok()?)?;
    }
    // Costs may repeat a symbol. Reserve each matching unit exactly once
    // before offering the rest of the pool for generic requirements.
    let mut generic = 0_u64;
    for requirement in requirements {
        let (kind, amount) = match requirement {
            ManaRequirement::Generic(n) => {
                generic = generic.checked_add(u64::try_from(n.get()).ok()?)?;
                continue;
            }
            ManaRequirement::Colored(color, n) => (crate::game::mana::color_kind(*color), n),
            ManaRequirement::Colorless(n) => (ManaKind::Colorless, n),
            ManaRequirement::Hybrid(_, _, _) | ManaRequirement::Snow(_) => return None,
        };
        let count = &mut available[mana_kind_index(kind)];
        let Some(left) = count.checked_sub(u64::try_from(amount.get()).ok()?) else {
            return Some(false);
        };
        *count = left;
    }
    Some(available.into_iter().try_fold(0_u64, u64::checked_add)? >= generic)
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum BindingLocation {
    Battlefield,
    Zone(ZoneKind, Option<PlayerId>),
    Stack(usize),
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct BindingFacts {
    location: BindingLocation,
    identity: AnalysisIdentity,
    owner: PlayerId,
    controller: PlayerId,
    tapped: bool,
    damage: i64,
    power: Option<i64>,
    toughness: Option<i64>,
}

/// Lightweight bidirectional `AnalysisHandle <-> ObjectId` map matching
/// [`super::simulation_bindings::visible_cards`] without constructing a
/// `MagicView` or `ViewerProjection`.
pub(super) struct DirectHandleTable {
    viewer: PlayerId,
    by_handle: Vec<(AnalysisHandle, ObjectId)>,
    by_object: Vec<(ObjectId, AnalysisHandle)>,
}

impl DirectHandleTable {
    pub(super) fn viewer(&self) -> PlayerId {
        self.viewer
    }

    #[inline]
    pub(super) fn handle_for_object(&self, object: ObjectId) -> Option<AnalysisHandle> {
        self.by_object
            .binary_search_by_key(&object, |(obj, _)| *obj)
            .ok()
            .map(|idx| self.by_object[idx].1)
    }

    #[inline]
    pub(super) fn object_for_handle(&self, handle: AnalysisHandle) -> Option<ObjectId> {
        self.by_handle
            .binary_search_by_key(&handle, |(h, _)| *h)
            .ok()
            .map(|idx| self.by_handle[idx].1)
    }

    fn build(
        engine: &MagicEngine,
        root_bindings: &BTreeMap<AnalysisHandle, ObjectId>,
        viewer: PlayerId,
        anthems: &[Layer7Anthem],
        pt_effects: &[Layer7PtEffect],
    ) -> Option<Self> {
        let game = engine.active_game();
        if !knowledge_has_no_grants(&game.knowledge) {
            return None;
        }
        let staged_taps: &[crate::ManaAbilityActivation] = engine
            .in_flight
            .as_ref()
            .filter(|cursor| engine.viewer_controls_player(viewer, cursor.decision_player))
            .map_or(&[], |cursor| cursor.activated_mana_abilities.as_slice());

        let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
        let stack = engine.stack_objects();
        let mut cards: Vec<(BindingFacts, Option<u64>, ObjectId)> =
            Vec::with_capacity(battlefield.len() + stack.len() + 16);

        for &obj in battlefield {
            let st = engine.state.objects().get(obj)?;
            let ObjectRole::Permanent(perm) = &st.role else {
                continue;
            };
            if perm.phased_out {
                return None;
            }
            let card = st.representation.card_like()?;
            if card.copy.is_some() || card.face.face_down.is_some() {
                return None;
            }
            let CardSubstrate::Components {
                definition,
                arrangement: ComponentArrangement::Single { .. },
                ..
            } = &card.substrate
            else {
                return None;
            };
            let face = engine.pack.catalog().face(card.face.face)?;
            if !engine
                .pack
                .face_spell_info(card.face.face)?
                .has_printed_characteristics
            {
                return None;
            }
            let (power, toughness) = match (&face.power, &face.toughness) {
                (None, None) => (None, None),
                (Some(NumberExpr::Constant(p)), Some(NumberExpr::Constant(t))) => {
                    let mut power = *p;
                    let mut toughness = *t;
                    for anthem in anthems {
                        if anthem.matches(obj, perm.base_controller, &face.type_line, face.colors) {
                            power = power.checked_add(anthem.dp)?;
                            toughness = toughness.checked_add(anthem.dt)?;
                        }
                    }
                    for eff in pt_effects {
                        if eff.target == obj {
                            power = power.checked_add(eff.dp)?;
                            toughness = toughness.checked_add(eff.dt)?;
                        }
                    }
                    (Some(power), Some(toughness))
                }
                _ => return None,
            };
            let owner = crate::game::query::owner_of_object(&engine.state, st)?;
            let tapped = perm.tapped || staged_taps.iter().any(|act| act.source == obj);
            cards.push((
                BindingFacts {
                    location: BindingLocation::Battlefield,
                    identity: AnalysisIdentity::Card(*definition),
                    owner,
                    controller: perm.base_controller,
                    tapped,
                    damage: perm.damage.marked.get(),
                    power,
                    toughness,
                },
                Some(perm.battlefield_timestamp.0),
                obj,
            ));
        }

        for (_, region) in game.regions.iter() {
            if !region.containers.is_empty() {
                return None;
            }
            if region.kind == ZoneKind::Battlefield || region.loose_objects.is_empty() {
                continue;
            }
            let region_owner = match region.scope {
                RegionScope::Player(player) => Some(player),
                RegionScope::Shared | RegionScope::Team(_) | RegionScope::Flow(_) => None,
            };
            let visible = match region.kind {
                ZoneKind::Graveyard | ZoneKind::Stack | ZoneKind::Command | ZoneKind::Ante => {
                    if region.visibility != VisibilityPolicy::Public {
                        return None;
                    }
                    true
                }
                ZoneKind::Exile => return None,
                ZoneKind::Hand => {
                    if region_owner == Some(viewer) {
                        if region.visibility != VisibilityPolicy::OwnerOnly {
                            return None;
                        }
                        true
                    } else {
                        false
                    }
                }
                ZoneKind::Library | ZoneKind::Battlefield => false,
            };
            if !visible {
                continue;
            }
            for &obj in &region.loose_objects {
                let st = engine.state.objects().get(obj)?;
                let Some(card) = st.representation.card_like() else {
                    continue;
                };
                if card.copy.is_some() || card.face.face_down.is_some() {
                    return None;
                }
                let CardSubstrate::Components {
                    definition,
                    arrangement: ComponentArrangement::Single { .. },
                    ..
                } = &card.substrate
                else {
                    return None;
                };
                let owner = crate::game::query::owner_of_object(&engine.state, st)?;
                cards.push((
                    BindingFacts {
                        location: BindingLocation::Zone(region.kind, region_owner),
                        identity: AnalysisIdentity::Card(*definition),
                        owner,
                        controller: owner,
                        tapped: false,
                        damage: 0,
                        power: None,
                        toughness: None,
                    },
                    None,
                    obj,
                ));
            }
        }

        for (index, &obj) in stack.iter().enumerate() {
            let st = engine.state.objects().get(obj)?;
            let (def, owner, controller) = match &st.role {
                ObjectRole::Spell(spell) => {
                    let card = st.representation.card_like()?;
                    if card.copy.is_some() || card.face.face_down.is_some() {
                        return None;
                    }
                    let def = card.card_definition()?;
                    (
                        def,
                        crate::game::query::owner_of_object(&engine.state, st)?,
                        spell.controller,
                    )
                }
                ObjectRole::StackAbility(ability) => {
                    let src_def = match ability.source {
                        ObjectReference::Live(src) => engine
                            .state
                            .objects()
                            .get(src)?
                            .representation
                            .card_like()?
                            .card_definition()?,
                        ObjectReference::LastKnown(id) => engine
                            .state
                            .last_known
                            .get(id)?
                            .object
                            .representation
                            .card_like()?
                            .card_definition()?,
                    };
                    (src_def, ability.owner, ability.controller)
                }
                ObjectRole::InherentAbility(_)
                | ObjectRole::ZoneCard
                | ObjectRole::Permanent(_)
                | ObjectRole::Emblem { .. } => return None,
            };
            cards.push((
                BindingFacts {
                    location: BindingLocation::Stack(index),
                    identity: AnalysisIdentity::Card(def),
                    owner,
                    controller,
                    tapped: false,
                    damage: 0,
                    power: None,
                    toughness: None,
                },
                None,
                obj,
            ));
        }

        cards.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));

        let mut next = root_bindings.keys().map(|h| h.0).max().unwrap_or(0);
        let mut root_by_object: SmallVec<[(ObjectId, AnalysisHandle); 16]> =
            root_bindings.iter().map(|(&h, &o)| (o, h)).collect();
        root_by_object.sort_unstable_by_key(|(o, _)| *o);

        let mut by_handle = Vec::with_capacity(cards.len());
        let mut by_object = Vec::with_capacity(cards.len());
        for (_, _, obj) in cards {
            if by_object.iter().any(|(existing, _)| *existing == obj) {
                continue;
            }
            let handle = if let Ok(idx) = root_by_object.binary_search_by_key(&obj, |(o, _)| *o) {
                root_by_object[idx].1
            } else {
                next = next.checked_add(1)?;
                AnalysisHandle(next)
            };
            by_handle.push((handle, obj));
            by_object.push((obj, handle));
        }
        by_handle.sort_unstable_by_key(|(h, _)| *h);
        by_object.sort_unstable_by_key(|(o, _)| *o);
        Some(Self {
            viewer,
            by_handle,
            by_object,
        })
    }
}

// A full decision may use internal object IDs. The stepwise fallback
// joins offers to Context's hand, battlefield and payment bindings, so
// even at an internal node its steps need the projected handle order.
fn ensure_handle_table<'a>(
    position: &'a HypotheticalPosition,
    actor: PlayerId,
    anthems: &[Layer7Anthem],
    pt_effects: &[Layer7PtEffect],
) -> Option<&'a DirectHandleTable> {
    if let Some(table) = position.step_handles.get() {
        if table.viewer() == actor {
            return Some(table);
        }
        return None;
    }
    let table = Arc::new(DirectHandleTable::build(
        &position.engine,
        &position.root_bindings,
        actor,
        anthems,
        pt_effects,
    )?);
    let _ = position.step_handles.set(table);
    let stored = position.step_handles.get()?;
    (stored.viewer() == actor).then_some(stored)
}

/// Attempts direct step-action enumeration for `HypotheticalPosition::legal_actions`
/// on `ExecutionMode::Search` static-free boards, covering settled Priority,
/// `DeclareAttackers`, `DeclareBlockers`, `AssignCombatDamage`, and simple in-flight
/// Targets and Payment windows.
pub(super) fn try_enumerate_step_actions_direct(
    position: &HypotheticalPosition,
    limit: usize,
) -> Option<SimulationActions> {
    if limit > MAX_SIMULATION_ACTIONS {
        return None;
    }
    let engine = &position.engine;
    if engine.execution_mode != crate::ExecutionMode::Search
        || engine.boundary_work.is_some()
        || position.semantic_pending.is_some()
        || engine.cost_query_regions.is_some()
        || engine.state.instances.len() != 1
    {
        return None;
    }
    if !matches!(engine.state.status, MatchStatus::InProgress) {
        return Some(SimulationActions {
            actions: Vec::new(),
            complete: true,
            enumeration_complete: true,
        });
    }
    if !matches!(engine.active_game().execution, ExecutionState::Ready)
        || crate::game::opening_start::chooser(engine).is_some()
        || crate::game::turn::opening_hands_pending(&engine.state)
        || !knowledge_has_no_grants(&engine.active_game().knowledge)
    {
        return None;
    }
    let query = engine.rules_query();
    if !query.has_static_free_battlefield() {
        return None;
    }
    let actor = position.actor();
    let mut seats = engine.seats_of(actor);
    if seats.next() != Some(actor) || seats.next().is_some() {
        return None;
    }
    let game = engine.state.active_game_id();
    let pt_effects = crate::state::summarize_pure_layer7_pt_effects(
        &engine.state,
        game,
        &engine.characteristic_rules,
    )?;
    let anthems = engine.state.layer7_anthems_slice(
        game,
        engine.pack.catalog(),
        &engine.characteristic_rules,
    )?;
    let anthems_slice = anthems.as_slice();

    if let Some(in_flight) = engine.in_flight.as_ref() {
        if in_flight.address != query.address()
            || engine.decision_authority(in_flight.decision_player) != Some(actor)
        {
            return None;
        }
        return match &in_flight.stage {
            crate::game::in_flight::InFlightStage::Targets { groups, choices } => {
                try_direct_in_flight_targets(
                    position,
                    actor,
                    limit,
                    in_flight,
                    groups,
                    choices,
                    anthems_slice,
                    &pt_effects,
                )
            }
            crate::game::in_flight::InFlightStage::Payment(choices) => {
                try_direct_in_flight_payment(
                    position,
                    actor,
                    limit,
                    in_flight,
                    choices,
                    anthems_slice,
                    &pt_effects,
                )
            }
            _ => None,
        };
    }

    if engine.priority_holder() == Some(actor) {
        return try_direct_priority_step_actions(
            position,
            actor,
            limit,
            anthems_slice,
            &pt_effects,
        );
    }

    if !matches!(engine.active_flow().priority, PriorityState::Unavailable)
        || !query.has_vanilla_combat_battlefield()
    {
        return None;
    }
    let combat = engine.active_flow().combat.as_ref()?;
    let handles = ensure_handle_table(position, actor, anthems_slice, &pt_effects)?;
    match (engine.active_flow().turn.step, combat.stage) {
        (Some(StepKind::DeclareAttackers), CombatStage::Beginning)
            if engine.active_player() == Some(actor) && combat.defending_players.len() == 1 =>
        {
            try_direct_attacker_step_actions(
                engine,
                actor,
                combat.defending_players[0],
                limit,
                anthems_slice,
                &pt_effects,
                handles,
            )
        }
        (Some(StepKind::DeclareBlockers), CombatStage::AttackersDeclared)
            if combat.defending_players.as_slice() == [actor]
                && !combat.declared_defenders.contains(&actor) =>
        {
            try_direct_blocker_step_actions(
                engine,
                actor,
                combat,
                limit,
                anthems_slice,
                &pt_effects,
                handles,
            )
        }
        (Some(StepKind::FirstStrikeCombatDamage | StepKind::CombatDamage), CombatStage::Damage) => {
            try_direct_damage_step_actions(
                engine,
                actor,
                combat,
                limit,
                anthems_slice,
                &pt_effects,
                handles,
            )
        }
        _ => None,
    }
}

fn finalize_sorted_actions(
    player: PlayerId,
    mut kinds: Vec<SimulationActionKind>,
    limit: usize,
    mut enumeration_complete: bool,
) -> SimulationActions {
    kinds.sort();
    kinds.dedup();
    enumeration_complete &= kinds.len() <= limit;
    kinds.truncate(limit);
    SimulationActions {
        actions: kinds
            .into_iter()
            .map(|kind| SimulationAction { player, kind })
            .collect(),
        complete: enumeration_complete,
        enumeration_complete,
    }
}

fn finalize_combat_actions(
    player: PlayerId,
    mut kinds: Vec<SimulationActionKind>,
    limit: usize,
    mut enumeration_complete: bool,
) -> SimulationActions {
    let mut seen = BTreeSet::new();
    kinds.retain(|kind| seen.insert(kind.clone()));
    enumeration_complete &= kinds.len() <= limit;
    kinds.truncate(limit);
    SimulationActions {
        actions: kinds
            .into_iter()
            .map(|kind| SimulationAction { player, kind })
            .collect(),
        complete: enumeration_complete,
        enumeration_complete,
    }
}

fn collect_simple_mana_pool_for_step(
    engine: &MagicEngine,
    actor: PlayerId,
    exclude: &[crate::ManaAbilityActivation],
    handles: &DirectHandleTable,
) -> Option<Vec<SimpleManaCandidate>> {
    let query = engine.rules_query();
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let mut candidates = Vec::with_capacity(battlefield.len().min(8));
    for &obj in battlefield {
        let state = engine.state.objects().get(obj)?;
        let ObjectRole::Permanent(perm) = &state.role else {
            continue;
        };
        if perm.phased_out || perm.base_controller != actor {
            continue;
        }
        let card = state.representation.card_like()?;
        if card.copy.is_some() || card.face.face_down.is_some() {
            return None;
        }
        let CardSubstrate::Components {
            definition,
            arrangement: ComponentArrangement::Single { .. },
            ..
        } = &card.substrate
        else {
            return None;
        };
        if !engine.pack.card_may_have_mana_ability(*definition) {
            continue;
        }
        if !state.counters.is_empty()
            || state
                .designations
                .iter()
                .any(|d| !engine.characteristic_rules.history_only(d.kind))
        {
            return None;
        }
        let face_info = engine.pack.face_spell_info(card.face.face)?;
        let tap = face_info.simple_tap_mana?;
        if tap.amount != 1 {
            return None;
        }
        if perm.tapped || exclude.iter().any(|used| used.source == obj) {
            continue;
        }
        if tap.is_creature && !query.continuously_controlled_since_controllers_turn(obj, actor) {
            continue;
        }
        let handle = handles.handle_for_object(obj)?;
        let activation = crate::ManaAbilityActivation {
            source: obj,
            ability_ordinal: tap.ordinal,
            mana_kind: None,
            sacrifice: None,
            counters_removed: None,
        };
        let restrictions = if engine.pack.marks_mana_producers() {
            crate::game::mana_unit_restrictions::simple_producer_restrictions(
                tap.is_basic_land,
                tap.is_creature,
            )?
        } else {
            Vec::new()
        };
        let unit = crate::state::ManaUnit {
            kind: tap.kind,
            amount: crate::state::GameInt::new(tap.amount),
            source: ObjectReference::Live(obj),
            produced_by: engine.state.next_event,
            restrictions,
            cast_only: None,
            riders: Vec::new(),
            snow: tap.is_snow,
            expires: crate::state::ManaExpiry::Step,
        };
        candidates.push(SimpleManaCandidate {
            handle,
            object: obj,
            activation,
            unit,
            group: None,
        });
    }
    Some(candidates)
}

fn try_direct_priority_step_actions(
    position: &HypotheticalPosition,
    actor: PlayerId,
    limit: usize,
    anthems: &[Layer7Anthem],
    pt_effects: &[Layer7PtEffect],
) -> Option<SimulationActions> {
    let engine = &position.engine;
    let stack_empty = engine.stack_objects().is_empty();
    let player_state = engine.player(actor)?;
    if !engine.assumed_unbounded_mana.is_empty()
        || has_extra_playable_or_face_down(engine, actor, true)
        || !engine
            .prohibited_original_expansions()
            .is_ok_and(|p| p.is_empty())
        || (!stack_empty && !stack_all_plain_hand_spells(engine))
    {
        return None;
    }
    let floating = player_state.mana.as_slice();
    if !floating.iter().all(floating_unit_is_unrestricted) {
        return None;
    }
    // Bail if any graveyard card has a non-battlefield activated ability.
    for &obj in engine.objects_in(engine.location(ZoneKind::Graveyard, Some(actor))) {
        let st = engine.state.active_object(obj)?;
        let card = st.representation.card_like()?;
        let CardSubstrate::Components { definition, .. } = &card.substrate else {
            return None;
        };
        if engine
            .pack
            .card_may_have_non_mana_activated_ability(*definition)
            && card_has_non_battlefield_activated_ability(engine, card.face.face)
        {
            return None;
        }
    }
    let handles = ensure_handle_table(position, actor, anthems, pt_effects)?;
    let mana_pool = collect_simple_mana_pool_for_step(engine, actor, &[], handles)?;

    let mut kinds = Vec::with_capacity(mana_pool.len() + 8);
    kinds.push(SimulationActionKind::Pass);
    for cand in &mana_pool {
        kinds.push(SimulationActionKind::ActivateMana {
            source: cand.handle,
            ordinal: cand.activation.ability_ordinal,
            mana: None,
            accepted: None,
        });
    }

    let sorcery = stack_empty && engine.sorcery_timing(actor);
    let mut lands_allowed_cache: Option<bool> = None;
    let spells_allowed = crate::game::spell_casting_prohibition::allowed(engine.rules_query())
        && crate::game::spell_casting_prohibition::within_spell_limit(engine, actor);
    let empty = StackChoices::default();
    let mut spell_castable_cache: SmallVec<[(vizier_content_magic::CardDefId, bool); 8]> =
        SmallVec::new();

    for &obj in engine.objects_in(engine.location(ZoneKind::Hand, Some(actor))) {
        let st = engine.state.active_object(obj)?;
        if !st.counters.is_empty()
            || st
                .designations
                .iter()
                .any(|d| !engine.characteristic_rules.history_only(d.kind))
        {
            return None;
        }
        let card = st.representation.card_like()?;
        if card.copy.is_some() || card.face.face_down.is_some() {
            return None;
        }
        let CardSubstrate::Components {
            definition,
            arrangement: ComponentArrangement::Single { .. },
            ..
        } = &card.substrate
        else {
            return None;
        };
        if engine.pack.cast_back_face(*definition).is_some() {
            return None;
        }
        let face_info = engine.pack.face_spell_info(card.face.face)?;
        if face_info.is_plain_land {
            if engine
                .pack
                .card_may_have_non_mana_activated_ability(*definition)
                && card_has_non_battlefield_activated_ability(engine, card.face.face)
            {
                return None;
            }
            let lands_allowed = *lands_allowed_cache
                .get_or_insert_with(|| direct_lands_allowed_static_free(engine, actor, sorcery));
            if lands_allowed {
                kinds.push(SimulationActionKind::PlayLand(
                    handles.handle_for_object(obj)?,
                ));
            }
            continue;
        }
        let info = engine.plain_hand_spell_info(Some(actor), obj)?;
        if !info.has_fixed_mana_cost
            || !engine
                .pack
                .get(info.card)
                .is_some_and(|c| c.casting_restrictions.is_empty())
            || crate::game::offered_cost::declined(engine, obj)
            || crate::game::controlled_play::is_instructed_cast(
                engine,
                crate::game::in_flight::InFlightSubject::Cast(obj),
            )
            || engine
                .pack
                .card_may_have_non_mana_activated_ability(*definition)
        {
            return None;
        }
        if !spells_allowed || (!sorcery && !info.can_cast_at_instant_speed) {
            continue;
        }
        let castable = if let Some(&(_, cached)) = spell_castable_cache
            .iter()
            .find(|&&(def, _)| def == *definition)
        {
            cached
        } else {
            let subject = crate::game::in_flight::InFlightSubject::Cast(obj);
            let cost_ctx = engine.simple_cast_payment_cost_context(actor, subject, &empty)?;
            let initial = cost_ctx.remaining(&[]);
            if initial.is_empty() {
                return None;
            }
            let payable = plain_mana_can_pay_requirements(floating, &mana_pool, &initial)?;
            let targetable = if !payable {
                false
            } else if info.has_spell_targets {
                let groups = engine.legal_target_groups_for_subject_with_choices(subject, &empty);
                let [group] = groups.as_slice() else {
                    return None;
                };
                if pt_effects.len() >= 2
                    || group.minimum != 1
                    || group.maximum != 1
                    || group.ordered
                    || group.allow_repeated
                    || !group.candidate_partitions.is_empty()
                    || !group.relations.is_empty()
                    || engine.target_division_total(subject, &empty).is_some()
                {
                    return None;
                }
                !group.legal_targets.is_empty()
            } else {
                true
            };
            spell_castable_cache.push((*definition, payable && targetable));
            payable && targetable
        };
        if castable {
            kinds.push(SimulationActionKind::Cast(handles.handle_for_object(obj)?));
        }
    }

    if !engine.rules_query().has_no_activated_permanents() {
        append_direct_step_activated_abilities(
            engine, actor, floating, &mana_pool, handles, &mut kinds,
        )?;
    }

    let mut actions = finalize_sorted_actions(actor, kinds, limit, true);
    // Context bounds the offer before applying the inert-hand policy. All
    // casts on this path come from hand. Keep the original coverage flags.
    if position.inert_hand == Some(actor) {
        actions
            .actions
            .retain(|action| !matches!(action.kind, SimulationActionKind::Cast(_)));
    }
    Some(actions)
}

fn append_direct_step_activated_abilities(
    engine: &MagicEngine,
    actor: PlayerId,
    floating: &[crate::state::ManaUnit],
    mana_pool: &[SimpleManaCandidate],
    handles: &DirectHandleTable,
    kinds: &mut Vec<SimulationActionKind>,
) -> Option<()> {
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let empty = StackChoices::default();
    for &obj in battlefield {
        let Some(state) = engine.state.objects().get(obj) else {
            continue;
        };
        let ObjectRole::Permanent(perm) = &state.role else {
            continue;
        };
        if perm.phased_out {
            continue;
        }
        let card = state.representation.card_like()?;
        let CardSubstrate::Components {
            definition,
            arrangement: ComponentArrangement::Single { .. },
            ..
        } = &card.substrate
        else {
            return None;
        };
        if !engine
            .pack
            .card_may_have_non_mana_activated_ability(*definition)
        {
            continue;
        }
        let abilities = engine.effective_activated_abilities(obj)?;
        for (ordinal, ability) in abilities {
            let activation = crate::AbilityActivation {
                source: obj,
                ability_ordinal: ordinal,
            };
            if !engine.activation_source_can_pay(actor, activation, ability) {
                continue;
            }
            let spec = engine
                .prepare_simple_activated_ability_with_def(actor, activation, ability, true)?;
            if spec
                .target_group
                .as_ref()
                .is_some_and(|g| g.legal_targets.is_empty())
            {
                continue;
            }
            if !spec.free {
                let cost_ctx =
                    engine.simple_activation_payment_cost_context(actor, spec.subject, &empty)?;
                let initial = cost_ctx.remaining(&[]);
                if !initial.is_empty()
                    && !plain_mana_can_pay_requirements(floating, mana_pool, &initial)?
                {
                    continue;
                }
            }
            kinds.push(SimulationActionKind::ActivateAbility {
                source: handles.handle_for_object(obj)?,
                ordinal,
            });
        }
    }
    Some(())
}

fn try_direct_attacker_step_actions(
    engine: &MagicEngine,
    actor: PlayerId,
    defender: PlayerId,
    limit: usize,
    anthems: &[Layer7Anthem],
    pt_effects: &[Layer7PtEffect],
    handles: &DirectHandleTable,
) -> Option<SimulationActions> {
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let pw = engine.pack.planeswalker_type();
    let battle = engine.pack.damageable_types()[2];
    if pw.is_some() || battle.is_some() {
        for &obj in battlefield {
            if let Some(st) = engine.state.objects().get(obj)
                && let ObjectRole::Permanent(perm) = &st.role
                && perm.base_controller == defender
                && let Some(card) = st.representation.card_like()
                && let Some(face) = engine.pack.catalog().face(card.face.face)
                && (pw.is_some_and(|t| face.type_line.card_types.contains(&t))
                    || battle.is_some_and(|t| face.type_line.card_types.contains(&t)))
            {
                return None;
            }
        }
    }
    let stack_named = collect_stack_named(engine);
    let turn_starts = collect_turn_starts(&engine.active_flow().turn.player_turn_starts);
    let turn_start = lookup_turn_start(&turn_starts, actor);
    let mut classes: Vec<(Option<Hash256>, Vec<AnalysisHandle>)> = Vec::new();
    for &obj in battlefield {
        let Some(st) = engine.state.objects().get(obj) else {
            continue;
        };
        let ObjectRole::Permanent(perm) = &st.role else {
            continue;
        };
        if perm.phased_out
            || perm.tapped
            || perm.base_controller != actor
            || turn_start.is_none_or(|ts| perm.controlled_since > ts)
        {
            continue;
        }
        let Some(card) = st.representation.card_like() else {
            continue;
        };
        let CardSubstrate::Components { definition, .. } = &card.substrate else {
            continue;
        };
        if !engine.pack.is_creature(*definition) {
            continue;
        }
        let handle = handles.handle_for_object(obj)?;
        let class =
            direct_permanent_class(engine, obj, anthems, pt_effects, &stack_named, &turn_starts);
        match classes
            .iter_mut()
            .find(|(key, _)| key.is_some() && *key == class)
        {
            Some((_, members)) => members.push(handle),
            None => classes.push((class, vec![handle])),
        }
    }
    for (_, members) in &mut classes {
        members.sort_unstable();
    }
    classes.sort_by_key(|(_, members)| members[0]);
    let grouped: Vec<Vec<AnalysisHandle>> = classes.into_iter().map(|(_, m)| m).collect();
    let mut kinds = Vec::new();
    let complete = class_subsets(&grouped, limit.saturating_add(1), |attackers| {
        kinds.push(SimulationActionKind::Attack {
            attacker_defenders: Vec::new(),
            attackers,
            defender,
        });
    });
    Some(finalize_combat_actions(actor, kinds, limit, complete))
}

fn try_direct_blocker_step_actions(
    engine: &MagicEngine,
    actor: PlayerId,
    combat: &crate::state::CombatState,
    limit: usize,
    anthems: &[Layer7Anthem],
    pt_effects: &[Layer7PtEffect],
    handles: &DirectHandleTable,
) -> Option<SimulationActions> {
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let stack_named = collect_stack_named(engine);
    let turn_starts = collect_turn_starts(&engine.active_flow().turn.player_turn_starts);
    let mut attackers = Vec::with_capacity(combat.attackers.len());
    let mut all_attacker_handles = Vec::with_capacity(combat.attackers.len());
    for assignment in &combat.attackers {
        if assignment.band.is_some() || assignment.defending_player != actor {
            return None;
        }
        let handle = handles.handle_for_object(assignment.attacker)?;
        let (power, _) = direct_creature_pt(engine, assignment.attacker, anthems, pt_effects)?;
        let class = direct_permanent_class(
            engine,
            assignment.attacker,
            anthems,
            pt_effects,
            &stack_named,
            &turn_starts,
        );
        all_attacker_handles.push(handle);
        attackers.push(Attacker {
            handle,
            class,
            power,
        });
    }
    all_attacker_handles.sort_unstable();
    all_attacker_handles.dedup();
    attackers.sort_by_key(|a| (std::cmp::Reverse(a.power), a.handle));

    let mut options = Vec::with_capacity(battlefield.len().min(16));
    for &obj in battlefield {
        let Some(st) = engine.state.objects().get(obj) else {
            continue;
        };
        let ObjectRole::Permanent(perm) = &st.role else {
            continue;
        };
        if perm.phased_out || perm.tapped || perm.base_controller != actor {
            continue;
        }
        let Some(card) = st.representation.card_like() else {
            continue;
        };
        let CardSubstrate::Components { definition, .. } = &card.substrate else {
            continue;
        };
        if !engine.pack.is_creature(*definition) {
            continue;
        }
        let blocker = handles.handle_for_object(obj)?;
        let class =
            direct_permanent_class(engine, obj, anthems, pt_effects, &stack_named, &turn_starts);
        options.push(BlockOption {
            blocker,
            attackers: std::borrow::Cow::Borrowed(&all_attacker_handles),
            required: false,
            class,
        });
    }
    options.sort_by_key(|o| o.blocker);
    let mut kinds = Vec::new();
    let complete = block_assignments(&options, &attackers, limit.saturating_add(1), |blocks| {
        kinds.push(SimulationActionKind::Block(blocks));
    });
    Some(finalize_combat_actions(actor, kinds, limit, complete))
}

fn try_direct_damage_step_actions(
    engine: &MagicEngine,
    actor: PlayerId,
    combat: &crate::state::CombatState,
    limit: usize,
    anthems: &[Layer7Anthem],
    pt_effects: &[Layer7PtEffect],
    handles: &DirectHandleTable,
) -> Option<SimulationActions> {
    let sources = engine.remaining_combat_damage_sources(combat, actor).ok()?;
    if sources.is_empty() {
        return None;
    }
    let mut kinds = Vec::new();
    let mut complete = true;
    for source in sources {
        let remaining_limit = limit.saturating_add(1).saturating_sub(kinds.len());
        if remaining_limit == 0 {
            complete = false;
            break;
        }
        let source_handle = handles.handle_for_object(source)?;
        let (power, _) = direct_creature_pt(engine, source, anthems, pt_effects)?;
        let (obj_recipients, player_recipients) = engine.combat_damage_recipients(combat, source);
        let mut recipients: Vec<(SimulationTarget, i64)> =
            Vec::with_capacity(obj_recipients.len() + player_recipients.len());
        for obj in obj_recipients {
            let state = engine.state.objects().get(obj)?;
            let ObjectRole::Permanent(perm) = &state.role else {
                return None;
            };
            let (_, toughness) = direct_creature_pt(engine, obj, anthems, pt_effects)?;
            let lethal = toughness.saturating_sub(perm.damage.marked.get()).max(0);
            recipients.push((
                SimulationTarget::Card(handles.handle_for_object(obj)?),
                lethal,
            ));
        }
        for player in player_recipients {
            recipients.push((SimulationTarget::Player(player), 0));
        }
        recipients.sort();
        if recipients.is_empty() {
            return None;
        }
        let mut rem = remaining_limit;
        let mut amounts = vec![0_i64; recipients.len()];
        complete &= distributions(power, &mut amounts, 0, &mut rem, &mut |amounts| {
            let tramples = recipients.iter().zip(amounts).any(|((target, _), amount)| {
                matches!(target, SimulationTarget::Player(_)) && *amount > 0
            });
            let blockers_lethal =
                recipients
                    .iter()
                    .zip(amounts)
                    .all(|((target, lethal), amount)| {
                        matches!(target, SimulationTarget::Player(_)) || amount >= lethal
                    });
            if tramples && !blockers_lethal {
                return false;
            }
            kinds.push(SimulationActionKind::Damage(
                recipients
                    .iter()
                    .zip(amounts)
                    .map(|((target, _), amount)| SimulationDamage {
                        source: source_handle,
                        target: target.clone(),
                        amount: *amount,
                    })
                    .collect(),
            ));
            true
        });
    }
    Some(finalize_sorted_actions(actor, kinds, limit, complete))
}

#[expect(
    clippy::too_many_arguments,
    reason = "shares precomputed anthem and P/T summaries across target enumeration"
)]
fn try_direct_in_flight_targets(
    position: &HypotheticalPosition,
    actor: PlayerId,
    limit: usize,
    in_flight: &crate::game::in_flight::InFlightAction,
    groups: &[crate::game::PendingTargetGroup],
    choices: &StackChoices,
    anthems: &[Layer7Anthem],
    pt_effects: &[Layer7PtEffect],
) -> Option<SimulationActions> {
    let engine = &position.engine;
    let [group] = groups else {
        return None;
    };
    if pt_effects.len() >= 2
        || group.minimum != 1
        || group.maximum != 1
        || group.ordered
        || group.allow_repeated
        || !group.candidate_partitions.is_empty()
        || !group.relations.is_empty()
        || crate::game::resolution_evaluation::region_card_move::selected_aura(in_flight).is_some()
        || crate::game::resolution_evaluation::counter_distribution::total(in_flight).is_some()
        || engine
            .target_division_total(in_flight.subject, choices)
            .is_some()
    {
        return None;
    }
    let handles = ensure_handle_table(position, actor, anthems, pt_effects)?;
    let mut stack_named = collect_stack_named(engine);
    // While choosing targets the activation is not on the stack yet.
    // Its source can target itself or a different copy of the same card.
    if let crate::game::in_flight::InFlightSubject::ActivatedAbility(activation) = in_flight.subject
        && !stack_named.contains(&activation.source)
    {
        stack_named.push(activation.source);
    }
    let turn_starts = collect_turn_starts(&engine.active_flow().turn.player_turn_starts);
    let outcomes = if position.prune_targets {
        super::simulation_target_outcome::target_outcomes(engine)
    } else {
        BTreeMap::new()
    };
    let wasted_on_own = match outcomes.get(&group.id) {
        Some(super::simulation_target_outcome::TargetOutcome::Harms) => Some(true),
        Some(super::simulation_target_outcome::TargetOutcome::Helps) => Some(false),
        Some(super::simulation_target_outcome::TargetOutcome::Either) | None => None,
    };
    let mut mapped = Vec::with_capacity(group.legal_targets.len());
    for &raw_target in &group.legal_targets {
        let sim_target = match raw_target {
            crate::Target::Player(p) => SimulationTarget::Player(p),
            crate::Target::Object(obj) => SimulationTarget::Card(handles.handle_for_object(obj)?),
        };
        mapped.push((raw_target, sim_target));
    }
    let surviving: Vec<(crate::Target, SimulationTarget)> = if let Some(wasted) = wasted_on_own {
        let query = engine.rules_query();
        let kept: Vec<_> = mapped
            .iter()
            .filter(|(raw, _)| {
                let controller = match *raw {
                    crate::Target::Player(p) => Some(p),
                    crate::Target::Object(obj) => query.controller(obj),
                };
                controller.is_none_or(|ctrl| (ctrl == actor) != wasted)
            })
            .cloned()
            .collect();
        if kept.is_empty() { mapped } else { kept }
    } else {
        mapped
    };
    let mut seen_classes = BTreeSet::new();
    let mut kinds = Vec::with_capacity(surviving.len() + 1);
    for (raw, sim) in surviving {
        let keep = match raw {
            crate::Target::Object(obj) => {
                direct_permanent_class(engine, obj, anthems, pt_effects, &stack_named, &turn_starts)
                    .is_none_or(|class| seen_classes.insert(class))
            }
            crate::Target::Player(_) => true,
        };
        if keep {
            kinds.push(SimulationActionKind::ChooseTarget(sim));
        }
    }
    let cancelable = in_flight.decision_player == in_flight.meta.player
        && !crate::game::controlled_play::is_instructed_cast(engine, in_flight.subject);
    if cancelable {
        kinds.push(SimulationActionKind::CancelTarget);
    }
    Some(finalize_sorted_actions(actor, kinds, limit, true))
}

fn try_direct_in_flight_payment(
    position: &HypotheticalPosition,
    actor: PlayerId,
    limit: usize,
    in_flight: &crate::game::in_flight::InFlightAction,
    choices: &StackChoices,
    anthems: &[Layer7Anthem],
    pt_effects: &[Layer7PtEffect],
) -> Option<SimulationActions> {
    let engine = &position.engine;
    let crate::game::in_flight::InFlightSubject::Cast(object) = in_flight.subject else {
        return None;
    };
    if in_flight.assist.is_some()
        || in_flight.cast_face.is_some()
        || !in_flight.activated_special_mana.is_empty()
        || !choices.has_no_cost_elections()
        || !choices.ordered_objects.is_empty()
        || !engine.assumed_unbounded_mana.is_empty()
        || engine.plain_hand_spell_info(Some(actor), object).is_none()
        || crate::game::triggers::destroy_unless_paid::payable_life(engine, in_flight.subject)
            .is_some()
        || (engine.pack.has_phyrexian_costs && engine.phyrexian_payment_selection(actor).is_some())
        || engine.payment_additional_costs_satisfied(actor) == Some(false)
    {
        return None;
    }
    let floating = engine.player(actor)?.mana.as_slice();
    if !floating.iter().all(floating_unit_is_unrestricted) {
        return None;
    }
    let (_, remaining, life) = engine.pending_payment_quote()?;
    if life != 0 {
        return None;
    }
    let handles = ensure_handle_table(position, actor, anthems, pt_effects)?;
    let pool = collect_simple_mana_pool_for_step(
        engine,
        actor,
        &in_flight.activated_mana_abilities,
        handles,
    )?;
    let mut kinds = Vec::with_capacity(pool.len() + floating.len() + 2);
    for cand in &pool {
        kinds.push(SimulationActionKind::PaySource {
            source: cand.handle,
            ordinal: cand.activation.ability_ordinal,
            mana: None,
            sacrifice: None,
            counters_removed: None,
            accepted: None,
        });
    }
    if !floating.is_empty() {
        let choosable = engine.choosable_floating();
        for (index, mana) in floating.iter().enumerate() {
            let amount = u64::try_from(mana.amount.get()).unwrap_or(0);
            let unit = u32::try_from(index).unwrap_or(u32::MAX);
            let chosen = in_flight
                .spent_floating
                .iter()
                .filter(|spent| **spent == unit)
                .count() as u64;
            if chosen < amount && choosable.contains(&unit) {
                kinds.push(SimulationActionKind::SpendFloating(unit));
            }
        }
    }
    if remaining.is_empty() {
        kinds.push(SimulationActionKind::CommitPayment);
    }
    kinds.push(SimulationActionKind::CancelPayment);
    Some(finalize_sorted_actions(actor, kinds, limit, true))
}

#[inline]
fn resolve_step_handle(
    position: &HypotheticalPosition,
    player: PlayerId,
    handle: AnalysisHandle,
) -> Option<ObjectId> {
    if let Some(direct) = decode_direct_handle(handle) {
        return Some(direct);
    }
    let table = position.step_handles.get()?;
    if table.viewer() != player {
        return None;
    }
    table.object_for_handle(handle)
}

/// Translates a [`SimulationAction`] straight into a [`MagicCommand`] using
/// `position.step_handles` without constructing a `Context` or `MagicView`.
pub(super) fn try_direct_step_command(
    position: &HypotheticalPosition,
    action: &SimulationAction,
) -> Option<MagicCommand> {
    let engine = &position.engine;
    let player = action.player;
    let resolve = |h: AnalysisHandle| resolve_step_handle(position, player, h);

    if let Some(in_flight) = engine.in_flight.as_ref() {
        use crate::game::in_flight::InFlightStage;
        if engine.decision_authority(in_flight.decision_player) != Some(player) {
            return None;
        }
        return match &action.kind {
            SimulationActionKind::ChooseTarget(target) => {
                let InFlightStage::Targets { groups, .. } = &in_flight.stage else {
                    return None;
                };
                let [group] = groups.as_slice() else {
                    return None;
                };
                let resolved = match target {
                    SimulationTarget::Player(p) => crate::Target::Player(*p),
                    SimulationTarget::Card(h) => crate::Target::Object(resolve(*h)?),
                };
                Some(MagicCommand::ChooseTargets {
                    decision_id: in_flight.decision,
                    decision_revision: in_flight.decision_revision,
                    groups: vec![crate::TargetSelection {
                        group_id: group.id,
                        targets: vec![resolved],
                        divisions: Vec::new(),
                    }],
                })
            }
            SimulationActionKind::CancelTarget => {
                if !matches!(in_flight.stage, InFlightStage::Targets { .. }) {
                    return None;
                }
                Some(MagicCommand::DecisionCancellation {
                    decision_id: in_flight.decision,
                    decision_revision: in_flight.decision_revision,
                })
            }
            SimulationActionKind::CommitPayment => {
                if !matches!(in_flight.stage, InFlightStage::Payment(_)) {
                    return None;
                }
                Some(MagicCommand::ChoosePayment {
                    decision_id: in_flight.decision,
                    decision_revision: in_flight.decision_revision,
                    choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
                        triggered_mana: BTreeMap::new(),
                        phyrexian_life: 0,
                        sources: Vec::new(),
                        special_sources: Vec::new(),
                        floating: Vec::new(),
                        floating_assignments: Vec::new(),
                        sacrifices: Vec::new(),
                        counters: Vec::new(),
                    }),
                })
            }
            SimulationActionKind::CancelPayment => {
                if !matches!(in_flight.stage, InFlightStage::Payment(_)) {
                    return None;
                }
                Some(MagicCommand::ChoosePayment {
                    decision_id: in_flight.decision,
                    decision_revision: in_flight.decision_revision,
                    choice: crate::ManaPaymentChoice::Cancel,
                })
            }
            SimulationActionKind::Pay(selection)
                if selection.assist_player.is_none()
                    && selection.assist_amount.is_none()
                    && selection.special_sources.is_empty()
                    && selection.triggered_mana.is_empty()
                    && selection.sacrifices.is_empty()
                    && selection.counters.is_empty() =>
            {
                if !matches!(in_flight.stage, InFlightStage::Payment(_)) {
                    return None;
                }
                let mut sources = Vec::with_capacity(selection.sources.len());
                for source in &selection.sources {
                    let object = resolve(source.source)?;
                    let sacrifice = match source.sacrifice {
                        Some(h) => Some(resolve(h)?),
                        None => None,
                    };
                    sources.push(crate::ManaAbilityActivation {
                        source: object,
                        ability_ordinal: source.ordinal,
                        mana_kind: source.mana,
                        sacrifice,
                        counters_removed: source.counters_removed,
                    });
                }
                Some(MagicCommand::ChoosePayment {
                    decision_id: in_flight.decision,
                    decision_revision: in_flight.decision_revision,
                    choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
                        triggered_mana: BTreeMap::new(),
                        phyrexian_life: selection.phyrexian_life,
                        sources,
                        special_sources: Vec::new(),
                        floating: selection.floating.clone(),
                        floating_assignments: selection.floating_assignments.clone(),
                        sacrifices: Vec::new(),
                        counters: Vec::new(),
                    }),
                })
            }
            _ => None,
        };
    }

    match &action.kind {
        SimulationActionKind::Pass => Some(MagicCommand::PassPriority),
        SimulationActionKind::PlayLand(h) => Some(MagicCommand::PlayLand {
            object: resolve(*h)?,
        }),
        SimulationActionKind::Cast(h) => Some(MagicCommand::CastSpell {
            object: resolve(*h)?,
        }),
        SimulationActionKind::ActivateMana {
            source,
            ordinal,
            mana,
            accepted: None,
        } => Some(MagicCommand::ActivateManaAbility {
            activation: crate::ManaAbilityActivation {
                source: resolve(*source)?,
                ability_ordinal: *ordinal,
                mana_kind: *mana,
                sacrifice: None,
                counters_removed: None,
            },
        }),
        SimulationActionKind::ActivateAbility { source, ordinal } => {
            Some(MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source: resolve(*source)?,
                    ability_ordinal: *ordinal,
                },
            })
        }
        SimulationActionKind::Attack {
            attacker_defenders,
            attackers,
            defender,
        } if attacker_defenders.is_empty() => {
            let mut objs = Vec::with_capacity(attackers.len());
            for &h in attackers {
                objs.push(resolve(h)?);
            }
            Some(MagicCommand::DeclareAttackers {
                attacker_defenders: Vec::new(),
                attackers: objs,
                defender: *defender,
                bands: Vec::new(),
            })
        }
        SimulationActionKind::Block(pairs) => {
            let mut blocks = Vec::with_capacity(pairs.len());
            for &(blocker, attacker) in pairs {
                blocks.push(BlockAssignment {
                    blocker: resolve(blocker)?,
                    attacker: resolve(attacker)?,
                });
            }
            Some(MagicCommand::DeclareBlockers { blocks })
        }
        SimulationActionKind::Damage(choices) => {
            let mut assignments = Vec::with_capacity(choices.len());
            for choice in choices {
                assignments.push(crate::CombatDamageChoice {
                    source: resolve(choice.source)?,
                    recipient: match choice.target {
                        SimulationTarget::Card(h) => crate::CombatDamageTarget::Object(resolve(h)?),
                        SimulationTarget::Player(p) => crate::CombatDamageTarget::Player(p),
                    },
                    amount: choice.amount,
                });
            }
            Some(MagicCommand::AssignCombatDamage { assignments })
        }
        _ => None,
    }
}

/// Translates a simple [`SimulationActionKind::PaySource`] or `SpendFloating`
/// directly into a [`crate::game::PaymentPart`] using `position.step_handles`.
pub(super) fn try_direct_payment_part(
    position: &HypotheticalPosition,
    part: &SimulationAction,
) -> Option<crate::game::PaymentPart> {
    let resolve = |h: AnalysisHandle| resolve_step_handle(position, part.player, h);
    match &part.kind {
        SimulationActionKind::PaySource {
            source,
            ordinal,
            mana,
            counters_removed,
            sacrifice,
            accepted: None,
        } => {
            let src = resolve(*source)?;
            let sac = match sacrifice {
                Some(h) => Some(resolve(*h)?),
                None => None,
            };
            Some(crate::game::PaymentPart::Source(
                crate::ManaAbilityActivation {
                    source: src,
                    ability_ordinal: *ordinal,
                    mana_kind: *mana,
                    counters_removed: *counters_removed,
                    sacrifice: sac,
                },
            ))
        }
        SimulationActionKind::SpendFloating(unit) => {
            Some(crate::game::PaymentPart::Floating(*unit))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::analysis::SimulationTransition;
    use crate::{CardPack, ExecutionMode, MagicEngine};
    use vizier_core::MatchId;

    #[test]
    fn plain_payments_reserve_each_mana_symbol_once() {
        use crate::state::{Color, ManaExpiry, ManaKind, ManaRequirement, ManaUnit};

        let unit = |kind, amount: i64| ManaUnit {
            kind,
            amount: amount.into(),
            source: ObjectReference::Live(ObjectId::from_parts(0, 1)),
            produced_by: vizier_core::EventSeq(1),
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Step,
        };
        for (kind, symbol) in [
            (
                ManaKind::Black,
                ManaRequirement::Colored(Color::Black, 1_i64.into()),
            ),
            (
                ManaKind::Colorless,
                ManaRequirement::Colorless(1_i64.into()),
            ),
        ] {
            let other = unit(ManaKind::Red, 1);
            let one = unit(kind, 1);
            let two = unit(kind, 2);
            let repeated = [symbol, symbol];
            let mixed = [ManaRequirement::Generic(1_i64.into()), symbol, symbol];
            assert_eq!(
                plain_mana_can_pay_requirements(&[one, other.clone()], &[], &repeated),
                Some(false)
            );
            assert_eq!(
                plain_mana_can_pay_requirements(std::slice::from_ref(&two), &[], &repeated),
                Some(true)
            );
            assert_eq!(
                plain_mana_can_pay_requirements(std::slice::from_ref(&two), &[], &mixed),
                Some(false)
            );
            assert_eq!(
                plain_mana_can_pay_requirements(&[two, other], &[], &mixed),
                Some(true)
            );
        }
    }

    #[test]
    fn direct_step_actions_fire_and_match_context_across_priority_floating_targets_payment() {
        let _verify = crate::state::MemoVerification::enter();
        let pack = CardPack::from_artifact(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/analysis/targeted-spells.vzc"
        )))
        .unwrap();
        let mountain = pack.id_for_name("Mountain").unwrap();
        let forest = pack.id_for_name("Forest").unwrap();
        let bolt = pack.id_for_name("Lightning Bolt").unwrap();
        let bears = pack.id_for_name("Grizzly Bears").unwrap();
        let mut p1 = vec![mountain, mountain, bolt, bolt, mountain, mountain, mountain];
        p1.resize(20, mountain);
        let mut p2 = vec![forest, forest, bears, bears, forest, forest, forest];
        p2.resize(20, forest);
        // Library top is at the end, so reverse the opening hand prefix.
        p1.reverse();
        p2.reverse();
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId(*b"direct-step-test"),
            [7; 32],
            pack,
            [(PlayerId(1), p1), (PlayerId(2), p2)],
            7,
        )
        .unwrap();
        engine.set_execution_mode(ExecutionMode::Search);
        let mut pos = HypotheticalPosition::from_engine(engine);
        // Advance past opening setup to P1's first main phase.
        for _ in 0..32 {
            let acts = pos.legal_actions(64).unwrap();
            if acts
                .actions
                .iter()
                .any(|a| matches!(a.kind, SimulationActionKind::PlayLand(_)))
            {
                break;
            }
            let next = acts
                .actions
                .iter()
                .find(|a| {
                    matches!(
                        a.kind,
                        SimulationActionKind::Keep
                            | SimulationActionKind::Pass
                            | SimulationActionKind::ChooseStartingPlayer { on_play: true }
                    )
                })
                .unwrap();
            let SimulationTransition::Complete { position, .. } =
                pos.fork_after(next, 4096).unwrap()
            else {
                panic!("expected transition");
            };
            pos = position;
        }
        // 1. Main-phase Priority: must hit direct path AND match Context (via MemoVerification).
        let main_acts = pos.legal_actions(64).unwrap();
        assert!(
            try_enumerate_step_actions_direct(&pos, 64).is_some(),
            "priority direct step enumeration should fire"
        );
        let play_land = main_acts
            .actions
            .iter()
            .find(|a| matches!(a.kind, SimulationActionKind::PlayLand(_)))
            .unwrap()
            .clone();
        assert!(try_direct_step_command(&pos, &play_land).is_some());
        let SimulationTransition::Complete { position: pos, .. } =
            pos.fork_after(&play_land, 4096).unwrap()
        else {
            panic!("play land failed");
        };
        // 2. Priority with Cast + ActivateMana: must fire direct path.
        let cast_acts = pos.legal_actions(64).unwrap();
        assert!(try_enumerate_step_actions_direct(&pos, 64).is_some());
        let internal = pos.clone().with_direct_handles();
        let steps = try_enumerate_step_actions_direct(&internal, 64).unwrap();
        assert_eq!(steps.actions, cast_acts.actions);
        assert_eq!(steps.complete, cast_acts.complete);
        assert_eq!(steps.enumeration_complete, cast_acts.enumeration_complete);
        // A removed cast must not pull a later action into a bounded prefix.
        let inert = pos.clone().with_inert_hand(pos.actor());
        assert!(cast_acts.complete);
        assert!(
            cast_acts
                .actions
                .iter()
                .any(|action| matches!(action.kind, SimulationActionKind::Cast(_)))
        );
        for limit in 0..=cast_acts.actions.len() {
            let direct = try_enumerate_step_actions_direct(&inert, limit).unwrap();
            let projected = inert.legal_actions(limit).unwrap();
            assert_eq!(direct.actions, projected.actions);
            assert_eq!(direct.complete, projected.complete);
            assert_eq!(direct.enumeration_complete, projected.enumeration_complete);
        }
        // 3. Tap Mountain for floating mana, then re-enumerate with floating mana!
        let tap_mana = cast_acts
            .actions
            .iter()
            .find(|a| matches!(a.kind, SimulationActionKind::ActivateMana { .. }))
            .unwrap()
            .clone();
        assert!(try_direct_step_command(&pos, &tap_mana).is_some());
        let SimulationTransition::Complete {
            position: floating_pos,
            ..
        } = pos.fork_after(&tap_mana, 4096).unwrap()
        else {
            panic!("tap mana failed");
        };
        let floating_acts = floating_pos.legal_actions(64).unwrap();
        assert!(
            try_enumerate_step_actions_direct(&floating_pos, 64).is_some(),
            "priority with floating mana should fire direct step enumeration"
        );
        // 4. Cast Bolt from floating-mana state -> Targets -> Payment -> CommitPayment.
        let cast_bolt = floating_acts
            .actions
            .iter()
            .find(|a| matches!(a.kind, SimulationActionKind::Cast(_)))
            .unwrap()
            .clone();
        let SimulationTransition::Complete {
            position: target_pos,
            ..
        } = floating_pos.fork_after(&cast_bolt, 4096).unwrap()
        else {
            panic!("cast bolt failed");
        };
        let target_acts = target_pos.legal_actions(64).unwrap();
        assert!(
            try_enumerate_step_actions_direct(&target_pos, 64).is_some(),
            "in-flight targets should fire direct step enumeration"
        );
        let choose_p2 = target_acts
            .actions
            .iter()
            .find(|a| {
                matches!(
                    a.kind,
                    SimulationActionKind::ChooseTarget(SimulationTarget::Player(PlayerId(2)))
                )
            })
            .unwrap()
            .clone();
        assert!(try_direct_step_command(&target_pos, &choose_p2).is_some());
        let SimulationTransition::Complete {
            position: pay_pos, ..
        } = target_pos.fork_after(&choose_p2, 4096).unwrap()
        else {
            panic!("choose target failed");
        };
        let pay_acts = pay_pos.legal_actions(64).unwrap();
        assert!(
            try_enumerate_step_actions_direct(&pay_pos, 64).is_some(),
            "in-flight payment with floating mana should fire direct step enumeration"
        );
        let spend_float = pay_acts
            .actions
            .iter()
            .find(|a| matches!(a.kind, SimulationActionKind::SpendFloating(_)))
            .unwrap()
            .clone();
        let SimulationTransition::Complete {
            position: commit_pos,
            ..
        } = pay_pos.fork_after(&spend_float, 4096).unwrap()
        else {
            panic!("spend floating failed");
        };
        let commit_acts = commit_pos.legal_actions(64).unwrap();
        assert!(try_enumerate_step_actions_direct(&commit_pos, 64).is_some());
        let commit = commit_acts
            .actions
            .iter()
            .find(|a| matches!(a.kind, SimulationActionKind::CommitPayment))
            .unwrap()
            .clone();
        assert!(try_direct_step_command(&commit_pos, &commit).is_some());
        let SimulationTransition::Complete {
            position: after_cast,
            ..
        } = commit_pos.fork_after(&commit, 4096).unwrap()
        else {
            panic!("commit payment failed");
        };
        let _ = after_cast.legal_actions(64).unwrap();
        assert!(
            try_enumerate_step_actions_direct(&after_cast, 64).is_some(),
            "priority with spell on stack should fire direct step enumeration"
        );
    }
}
