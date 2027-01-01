use std::collections::{BTreeMap, BTreeSet};

use vizier_core::{CheckedI64, PlayerId};

use super::EngineFault;
use super::query::{active_game, location, objects_in, owner};
use super::query_environment::RulesEnvironment;
use super::triggers::ObservedTrigger;
use super::variant_deck::state_based_requests as scheme_requests;
use crate::CardPack;
use crate::state::{
    AffectedSetPolicy, CharacteristicQuery, CharacteristicRules, EffectKind, EndReason,
    LOYALTY_COUNTER, MagicEventKind, MagicState, MatchStatus, ObjectLocation, ObjectReference,
    ObjectRole, PlayerOutcome, PlayerParticipation, RegionPlacement, RegionScope, RelationEndpoint,
    RelationKind, RuleTag, TeamId, TeamParticipation, TypedValue, WinLossDraw, ZoneChangeContext,
    ZoneChangeRequest, ZoneKind, derive_characteristics_shared, derive_controller, duration_active,
    propose_zone_changes,
};
use vizier_content_magic::TargetPredicate;

#[path = "state_based_aura.rs"]
mod aura;
pub(super) use aura::aura_target_legal;

#[path = "state_based_deathtouch.rs"]
pub(super) mod deathtouch;

#[path = "state_based_counter_cancellation.rs"]
pub(super) mod counter_cancellation;

pub(in crate::game) const STATE_BASED_RULE: RuleTag = RuleTag(704);

/// The state-based mutations after a command's own events, when they may
/// have changed anything the actions read. A command begins at a state
/// whose last check found nothing; when its events preserve those inputs,
/// the same check would find nothing again, so it is not made. A checked
/// engine makes it anyway, and so does a test, to prove it empty.
pub(super) fn mutations_after(
    transaction: &crate::state::EventTransaction<'_>,
    queries: RulesEnvironment<'_>,
    checked: bool,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if transaction.preserves_state_based_inputs() && !checked {
        #[cfg(test)]
        assert!(
            mutations(transaction.state(), queries, checked)?.is_empty()
                && pending_legend_choice(transaction.state(), queries, checked)?.is_none(),
            "a transaction preserving state-based inputs left actions to take"
        );
        return Ok(Vec::new());
    }
    mutations(transaction.state(), queries, checked)
}

pub(super) fn mutations(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    checked: bool,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let preparation = preparatory_mutations(state, queries, checked)?;
    if !preparation.is_empty() {
        return Ok(preparation);
    }
    mutations_with_legend_victims(state, queries, checked, &BTreeSet::new())
}

/// Whether a state-based action would be performed in `state`, with or
/// without a choice of a player.
pub(super) fn would_act(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    checked: bool,
) -> Result<bool, EngineFault> {
    if !preparatory_mutations(state, queries, checked)?.is_empty()
        || matches!(
            super::state_based_choice::derive(state, queries, checked, &[], &[])?,
            super::state_based_choice::Derived::Pending(_)
        )
    {
        return Ok(true);
    }
    match mutations_with_choices(
        state,
        queries,
        checked,
        &BTreeSet::new(),
        (&[], None, false),
        &BTreeSet::new(),
        &[],
    ) {
        Ok(changes) => Ok(!changes.is_empty()),
        Err(ActionError::Fault(fault)) => Err(fault),
        Err(ActionError::Destruction { .. } | ActionError::Death(_)) => Ok(true),
    }
}

pub(super) fn preparatory_mutations(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    checked: bool,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if matches!(
        state.active_instance().status,
        crate::state::GameInstanceStatus::Complete { .. }
    ) || super::turn::in_opening_setup(state)
    {
        return Ok(Vec::new());
    }
    let (pack, rules) = (queries.pack, queries.rules);
    if state.has_objects_with_designations() {
        let limits = super::trigger_once_each_turn::expired(state, queries)?;
        if !limits.is_empty() {
            return Ok(limits);
        }
    }
    if state.has_objects_cast_with(crate::state::BESTOW_CAST) {
        let bestow = super::bestow::end_mutations(state, queries)?;
        if !bestow.is_empty() {
            return Ok(bestow);
        }
    }
    if !state.active_instance().dungeons.is_empty() {
        let dungeons = super::dungeon::state_based_mutations(state, queries)?;
        if !dungeons.is_empty() {
            return Ok(dungeons);
        }
    }
    if pack.storied_keyword.is_some() {
        let storied = super::storied::permanent_mutations(state, pack, rules, checked)?;
        if !storied.is_empty() {
            return Ok(storied);
        }
    }
    if pack.ascend_keyword.is_some() {
        let ascend = super::ascend::permanent_mutations(state, pack, rules, checked)?;
        if !ascend.is_empty() {
            return Ok(ascend);
        }
    }
    let mut changes = if state.effects().is_empty() {
        Vec::new()
    } else {
        let mut changes = expired_conditional_effects(state, pack, rules)?;
        changes.extend(super::linked_exile::release_mutations(state, pack, rules)?);
        changes
    };
    if !state.relations().is_empty() {
        changes.extend(super::soulbond::invalid_relations(state, pack, rules)?);
    }
    Ok(changes)
}

pub(super) enum ActionError {
    Fault(EngineFault),
    Destruction {
        target: vizier_core::ObjectId,
        options: Vec<super::umbra_armor::Protection>,
    },
    Death(super::damage_death_replacement::DeathChoice),
}

impl From<EngineFault> for ActionError {
    fn from(fault: EngineFault) -> Self {
        Self::Fault(fault)
    }
}

type ReplacementAnswers<'a> = (
    &'a [(vizier_core::ObjectId, super::umbra_armor::Protection)],
    Option<&'a [super::damage_death_replacement::DeathAnswer]>,
    bool,
);

pub(super) fn mutations_with_legend_victims(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    checked: bool,
    legend_victims: &BTreeSet<vizier_core::ObjectId>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    mutations_with_choices(
        state,
        queries,
        checked,
        legend_victims,
        (&[], None, false),
        &BTreeSet::new(),
        &[],
    )
    .map_err(|error| match error {
        ActionError::Fault(fault) => fault,
        ActionError::Destruction { .. } | ActionError::Death(_) => EngineFault::DecisionRouting,
    })
}

fn to_graveyard(
    state: &MagicState,
    object: vizier_core::ObjectId,
) -> Result<ZoneChangeRequest, ActionError> {
    let owner = owner(state, object).ok_or(EngineFault::CreatureOwner)?;
    Ok(ZoneChangeRequest::move_to(
        object,
        state.active_game_id(),
        location(state, ZoneKind::Graveyard, Some(owner)),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    ))
}

/// A token that is not on the battlefield ceases to exist (rule 704.5d).
fn token_retirements(
    state: &MagicState,
    battlefield: ObjectLocation,
    checked: bool,
) -> Vec<ZoneChangeRequest> {
    let tokens = state.token_objects_in(state.active_game_id());
    if checked {
        assert_eq!(
            tokens,
            state
                .active_objects()
                .filter_map(|(id, object)| object.is_token().then_some(id))
                .collect::<Vec<_>>(),
            "token index must match the complete state-based scan"
        );
    }
    tokens
        .into_iter()
        .filter_map(|object| {
            state
                .active_object(object)
                .filter(|value| value.location != battlefield)
                .map(|_| ZoneChangeRequest::retire(object))
        })
        .collect()
}

enum DirectPermanentSba {
    Safe,
    ZeroToughness,
    LethalDamage,
}

type CreatureSbaTypes = (
    Option<vizier_content_magic::CardTypeId>,
    Option<vizier_content_magic::CardTypeId>,
    Option<vizier_content_magic::SupertypeId>,
    Option<vizier_content_magic::SubtypeId>,
    Option<vizier_content_magic::SubtypeId>,
);

#[expect(
    clippy::too_many_arguments,
    reason = "shares precomputed type IDs and Layer-7 summaries across SBA scan"
)]
fn try_direct_plain_permanent_sba(
    object_state: &crate::state::ObjectState,
    permanent: &crate::state::PermanentState,
    object: vizier_core::ObjectId,
    pack: &CardPack,
    rules: &CharacteristicRules,
    types: CreatureSbaTypes,
    anthems: &[crate::state::Layer7Anthem],
    pt_effects: &[crate::state::Layer7PtEffect],
) -> Option<DirectPermanentSba> {
    let (creature_type, planeswalker_type, world, aura_type, saga_type) = types;
    if !permanent.damage.deathtouch_sources.is_empty()
        || !object_state.counters.is_empty()
        || object_state
            .designations
            .iter()
            .any(|d| !rules.history_only(d.kind))
    {
        return None;
    }
    let card = object_state.representation.card_like()?;
    if card.copy.is_some() || card.face.face_down.is_some() {
        return None;
    }
    let face = pack.catalog().face(card.face.face)?;
    if !pack
        .face_spell_info(card.face.face)?
        .has_printed_characteristics
    {
        return None;
    }
    if world.is_some_and(|w| face.type_line.supertypes.contains(&w))
        || saga_type.is_some_and(|s| face.type_line.subtypes.contains(&s))
        || aura_type.is_some_and(|a| face.type_line.subtypes.contains(&a))
        || planeswalker_type.is_some_and(|p| face.type_line.card_types.contains(&p))
        || super::battle::is_battle(pack, &face.type_line)
    {
        return None;
    }
    if !creature_type.is_some_and(|c| face.type_line.card_types.contains(&c)) {
        return Some(DirectPermanentSba::Safe);
    }
    let Some(vizier_content_magic::NumberExpr::Constant(mut toughness)) = face.toughness else {
        return None;
    };
    for anthem in anthems {
        if anthem.matches(
            object,
            permanent.base_controller,
            &face.type_line,
            face.colors,
        ) {
            toughness = toughness.checked_add(anthem.dt)?;
        }
    }
    for eff in pt_effects {
        if eff.target == object {
            toughness = toughness.checked_add(eff.dt)?;
        }
    }
    Some(if toughness <= 0 {
        DirectPermanentSba::ZeroToughness
    } else if permanent.damage.marked.get() >= toughness {
        DirectPermanentSba::LethalDamage
    } else {
        DirectPermanentSba::Safe
    })
}

fn initial_state_based_requests(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    battlefield: crate::state::ObjectLocation,
    checked: bool,
    waiting: &[ObservedTrigger],
) -> Result<Vec<ZoneChangeRequest>, ActionError> {
    let has_tokens = checked || state.has_tokens_in(state.active_game_id());
    let mut requests = if has_tokens {
        token_retirements(state, battlefield, checked)
    } else {
        Vec::new()
    };
    if state.has_objects_cast_with(super::prepared::PREPARED_COPY) {
        requests.extend(super::prepared::unlinked_copies(state));
    }
    if state
        .active_flow_context()
        .ok()
        .and_then(|flow| flow.location(ZoneKind::Command, None))
        .is_some_and(|command| !objects_in(state, command).is_empty())
    {
        requests.extend(scheme_requests(state, queries, waiting)?);
    }
    if has_tokens {
        requests.extend(super::token_role::state_based_requests(
            state, queries, checked,
        )?);
    }
    Ok(requests)
}

pub(super) fn mutations_with_choices(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    checked: bool,
    legend_victims: &BTreeSet<vizier_core::ObjectId>,
    (destruction_answers, death_answers, effect_choices): ReplacementAnswers<'_>,
    deferred: &BTreeSet<vizier_core::ObjectId>,
    waiting: &[ObservedTrigger],
) -> Result<Vec<MagicEventKind>, ActionError> {
    let (pack, rules) = (queries.pack, queries.rules);
    if matches!(
        state.active_instance().status,
        crate::state::GameInstanceStatus::Complete { .. }
    ) {
        return Ok(Vec::new());
    }
    let terminal = terminal_mutations(state, queries)?;
    if super::turn::in_opening_setup(state) {
        return Ok(terminal);
    }
    let mutations = if pack.has_start_your_engines() {
        super::speed::starting_mutations(state, pack, rules, checked)?
    } else {
        Vec::new()
    };
    let invalid_equipment = if state.relations().is_empty() {
        Vec::new()
    } else {
        super::equipment_attachment::invalid_relations(state, pack, rules)?
    };
    let creature_type = pack.creature_type();
    let planeswalker_type = pack.planeswalker_type();
    let battlefield = location(state, ZoneKind::Battlefield, None);
    let world = pack.supertype_id(vizier_content_magic::Supertype::World);
    let aura_type = pack.aura_subtype();
    let saga_type = pack.saga_subtype();
    let mut cancellations = Vec::new();
    let mut worlds = Vec::new();
    let mut requests = initial_state_based_requests(state, queries, battlefield, checked, waiting)?;
    let mut query = CharacteristicQuery::cached(state, pack.catalog(), rules, checked);
    // One record for the whole pass: every regeneration in it removes its
    // creature from the same combat, and each event must follow the last.
    let mut destroyed = Vec::new();
    let mut recorded = Vec::new();
    let sba_subset = if !checked
        && !crate::state::verifying_memos()
        && state.no_other_state_based_candidates(
            state.active_game_id(),
            super::prepared::PREPARED_COPY,
            rules,
        ) {
        state.sba_unsafe_permanent_candidates(state.active_game_id(), pack.catalog(), rules)
    } else {
        None
    };
    let scan = match &sba_subset {
        Some(candidates) => candidates.as_slice(),
        None => objects_in(state, battlefield),
    };
    let direct_static_free = !checked
        && !crate::state::verifying_memos()
        && !scan.is_empty()
        && state.has_static_free_battlefield(state.active_game_id(), pack.catalog(), rules);
    let direct_layer7 = if direct_static_free {
        let game = state.active_game_id();
        state.layer7_anthems_slice(game, pack.catalog(), rules).zip(
            crate::state::summarize_pure_layer7_pt_effects(state, game, rules),
        )
    } else {
        None
    };
    for object in scan {
        recorded.extend(deathtouch::record(state, *object));
        if deferred.contains(object) {
            continue;
        }
        let Some(object_state) = state.objects().get(*object) else {
            continue;
        };
        let ObjectRole::Permanent(permanent) = &object_state.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        if let Some((anthems, pt_effects)) = &direct_layer7
            && !legend_victims.contains(object)
            && let Some(action) = try_direct_plain_permanent_sba(
                object_state,
                permanent,
                *object,
                pack,
                rules,
                (
                    creature_type,
                    planeswalker_type,
                    world,
                    aura_type,
                    saga_type,
                ),
                anthems.as_slice(),
                pt_effects,
            )
        {
            match action {
                DirectPermanentSba::Safe => {}
                DirectPermanentSba::ZeroToughness => requests.push(to_graveyard(state, *object)?),
                DirectPermanentSba::LethalDamage => destroyed.push(*object),
            }
            continue;
        }
        let characteristics = query
            .derive_shared(*object)
            .map_err(|_| EngineFault::Characteristics)?;
        if let Some(cancellation) = counter_cancellation::mutations(object_state) {
            cancellations.push((*object, cancellation));
        }
        if world.is_some_and(|world| characteristics.type_line.supertypes.contains(&world)) {
            worlds.push((*object, permanent.battlefield_timestamp));
        }
        if saga_type.is_some_and(|saga| characteristics.type_line.subtypes.contains(&saga))
            && let Some(request) = super::saga::completion_request(
                queries.query(state),
                object_state,
                &characteristics,
                waiting,
            )?
        {
            // Sacrifice sends the Saga away even when lethal damage would
            // destroy it too. Regeneration only replaces destruction.
            requests.push(request);
            continue;
        }
        if legend_victims.contains(object) {
            requests.push(to_graveyard(state, *object)?);
            continue;
        }
        let face = object_state
            .representation
            .card_like()
            // A token copy of an Aura enchants as the card does (rule 707.2).
            // Other tokens that are Auras are Roles.
            .and_then(|card| {
                (card.card_definition().is_some() || card.copy.is_some()).then_some(card.face.face)
            });
        if let Some(face) = face
            && aura_type.is_some_and(|aura| characteristics.type_line.subtypes.contains(&aura))
            && !valid_aura_attachment(state, queries, *object, face)?
        {
            requests.push(to_graveyard(state, *object)?);
            continue;
        }
        if planeswalker_type.is_some_and(|planeswalker| {
            characteristics.type_line.card_types.contains(&planeswalker)
        }) && object_state
            .counters
            .get(&LOYALTY_COUNTER)
            .copied()
            .unwrap_or(CheckedI64::ZERO)
            <= CheckedI64::ZERO
            && !keeps_zero_loyalty(state, pack, queries, *object)?
        {
            requests.push(to_graveyard(state, *object)?);
            continue;
        }
        if super::battle::is_battle(pack, &characteristics.type_line)
            && super::battle::is_lost(
                queries.query(state),
                *object,
                &object_state.counters,
                waiting,
            )
        {
            requests.push(to_graveyard(state, *object)?);
            continue;
        }
        if creature_type.is_none_or(|creature_type| {
            !characteristics
                .type_line
                .card_types
                .contains(&creature_type)
        }) {
            continue;
        }
        let Some(toughness) = characteristics.toughness else {
            continue;
        };
        if toughness.get() > 0 {
            let threshold = queries.query(state).lethal_damage_threshold(
                *object,
                characteristics.power,
                characteristics.toughness,
            )?;
            let destroyed_by_damage = (permanent.damage.marked > CheckedI64::ZERO
                && threshold.is_some_and(|threshold| permanent.damage.marked >= threshold))
                || !permanent.damage.deathtouch_sources.is_empty();
            if !destroyed_by_damage {
                continue;
            }
            destroyed.push(*object);
            continue;
        }
        requests.push(to_graveyard(state, *object)?);
    }
    if !worlds.is_empty() {
        super::world_rule::append_requests(state, &worlds, &mut requests);
    }
    if state.has_objects_with_designations() {
        super::commander_return::append_moves(state, &mut requests);
    }
    if destroyed.is_empty()
        && requests.is_empty()
        && cancellations.is_empty()
        && recorded.is_empty()
        && invalid_equipment.is_empty()
        && terminal.is_empty()
    {
        return Ok(mutations);
    }
    finalize_state_based_mutations(
        state,
        queries,
        (destruction_answers, death_answers, effect_choices),
        mutations,
        destroyed,
        requests,
        cancellations,
        recorded,
        invalid_equipment,
        terminal,
    )
}

#[cold]
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "outlined slow finalizer when state-based actions occur"
)]
fn finalize_state_based_mutations(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    (destruction_answers, death_answers, effect_choices): ReplacementAnswers<'_>,
    mut mutations: Vec<MagicEventKind>,
    destroyed: Vec<vizier_core::ObjectId>,
    mut requests: Vec<ZoneChangeRequest>,
    cancellations: Vec<(vizier_core::ObjectId, [MagicEventKind; 2])>,
    recorded: Vec<(vizier_core::ObjectId, crate::state::DamageState)>,
    invalid_equipment: Vec<MagicEventKind>,
    terminal: Vec<MagicEventKind>,
) -> Result<Vec<MagicEventKind>, ActionError> {
    let (pack, rules) = (queries.pack, queries.rules);
    if !destroyed.is_empty() {
        let plain_destruction = destruction_answers.is_empty()
            && state.effects().is_empty()
            && state.relations().is_empty()
            && !pack.has_destruction_protection()
            && destroyed.iter().all(|object| {
                state
                    .objects()
                    .get(*object)
                    .is_some_and(|row| row.counters.is_empty())
            });
        if plain_destruction {
            for object in destroyed {
                requests.push(to_graveyard(state, object)?);
            }
        } else {
            let mut combat = super::regeneration::CombatProgress::new();
            let destruction = super::umbra_armor::plan_with_protections(
                queries.query(state),
                destroyed,
                true,
                &mut combat,
                destruction_answers,
                effect_choices,
                false,
            )
            .map_err(|error| match error {
                super::umbra_armor::PlanError::Fault(fault) => ActionError::Fault(fault),
                super::umbra_armor::PlanError::Choice { target, options } => {
                    ActionError::Destruction { target, options }
                }
            })?;
            mutations.extend(destruction.mutations);
            requests.extend(destruction.requests);
        }
    }
    let mut seen = BTreeSet::new();
    requests.retain(|request| seen.insert(request.object));
    if !requests.is_empty()
        && (death_answers.is_some_and(|answers| !answers.is_empty())
            || !state.effects().is_empty()
            || !state.relations().is_empty()
            || pack.catalog().programs.replaces_graveyard_moves()
            || requests.iter().any(|request| {
                state
                    .objects()
                    .get(request.object)
                    .is_some_and(|row| !row.counters.is_empty())
            }))
    {
        requests = match super::damage_death_replacement::plan(
            state,
            pack,
            rules,
            &requests,
            death_answers,
        )? {
            super::damage_death_replacement::DeathPlan::Complete(requests) => requests,
            super::damage_death_replacement::DeathPlan::Choice(choice) => {
                return Err(ActionError::Death(choice));
            }
        };
    }
    let context = ZoneChangeContext {
        catalog: pack.catalog(),
        characteristic_rules: rules,
    };
    // The exiles are applied here so that the bodies of their rules are read
    // from the state before the move.
    let original = requests;
    let requests = if original.is_empty() {
        Vec::new()
    } else {
        crate::state::replace_graveyard_requests(state, &context, &original)
            .map_err(|_| EngineFault::ZoneChange)?
            .into_owned()
    };
    let mut shuffle_owners = Vec::new();
    let departures = if requests.is_empty() {
        None
    } else {
        let batch = propose_zone_changes(state, &context, &requests)
            .map_err(|_| EngineFault::ZoneChange)?;
        if pack.catalog().programs.replaces_graveyard_moves() {
            shuffle_owners = super::graveyard_exile_rule::shuffled_library_owners(
                state,
                pack.catalog(),
                rules,
                &original,
                &batch,
            )?;
        }
        seen = batch
            .transitions
            .iter()
            .map(|transition| transition.old_object)
            .collect();
        Some(batch)
    };
    // The departure record retains both counts for rule 704.8. Only
    // surviving incarnations receive counter mutations. Stage those before
    // the zone event so its live observers see the final counter bags.
    for (object, pair) in cancellations {
        if !seen.contains(&object) {
            mutations.extend(pair);
        }
    }
    let shuffles = if !shuffle_owners.is_empty()
        && let Some(batch) = departures.as_ref()
    {
        library_shuffle_events(state, batch, &shuffle_owners)?
    } else {
        Vec::new()
    };
    let records = if pack.reads_exile_record() {
        departures.as_ref().map(|batch| {
            super::exile_record::state_based(state, &requests, batch, &seen).collect::<Vec<_>>()
        })
    } else {
        None
    };
    if let Some(batch) = departures {
        let returns = if state.effects().is_empty() {
            Vec::new()
        } else {
            super::damage_death_replacement::registrations(queries.query(state), &requests, &batch)?
        };
        mutations.push(MagicEventKind::ZoneChanged(batch));
        mutations.extend(returns);
    }
    mutations.extend(records.into_iter().flatten());
    mutations.extend(shuffles);
    deathtouch::forget(recorded, &seen, &mut mutations);
    // Departures already remove attachments that touch their old occurrences.
    mutations.extend(
        invalid_equipment
            .into_iter()
            .filter(|event| !joined_departed(event, &seen)),
    );
    mutations.extend(terminal);
    if pack.has_event_bodies() {
        Ok(super::event_body::exiles_first(
            queries.query(state),
            mutations,
            &requests,
        )?)
    } else {
        Ok(mutations)
    }
}

fn library_shuffle_events(
    state: &MagicState,
    batch: &crate::state::ZoneChangeBatch,
    shuffle_owners: &[PlayerId],
) -> Result<Vec<MagicEventKind>, ActionError> {
    let mut scratch = state.clone();
    crate::state::apply_zone_change_batch_in_event(&mut scratch, batch)
        .map_err(|_| EngineFault::ZoneChange)?;
    let mut events = Vec::with_capacity(shuffle_owners.len());
    for &owner in shuffle_owners {
        let event = super::shuffle::library_event(&scratch, owner)?;
        if let MagicEventKind::RegionShuffled(shuffled) = &event {
            if let Some(region) = scratch
                .instances
                .get_mut(shuffled.game)
                .and_then(|instance| instance.regions.get_mut(shuffled.region))
            {
                region.loose_objects.replace_from_slice(&shuffled.after);
                region.identity_epoch = shuffled.after_identity_epoch;
            }
            scratch.rng = shuffled.rng_after;
        }
        events.push(event);
    }
    Ok(events)
}

fn joined_departed(event: &MagicEventKind, departed: &BTreeSet<vizier_core::ObjectId>) -> bool {
    let MagicEventKind::RelationRemoved { before, .. } = event else {
        return false;
    };
    [before.from, before.to].iter().any(|endpoint| {
        matches!(endpoint, RelationEndpoint::Object(object) if departed.contains(object))
    })
}

/// Continue after preparatory actions found a stable state. The choice pass
/// derives the complete simultaneous batch as well as any pending answer;
/// return that batch instead of asking the rule engine to derive it again.
pub(super) fn prepared_actions(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    checked: bool,
    waiting: &[ObservedTrigger],
) -> Result<super::state_based_choice::Derived, EngineFault> {
    if matches!(
        state.active_instance().status,
        crate::state::GameInstanceStatus::Complete { .. }
    ) || matches!(state.status, MatchStatus::Ended { .. })
        || super::turn::in_opening_setup(state)
    {
        return mutations_with_legend_victims(state, queries, checked, &BTreeSet::new())
            .map(super::state_based_choice::Derived::Complete);
    }
    // A return that asks waits before every other action.
    if !state.effects().is_empty()
        && let Some((controller, card)) = super::linked_exile::entry::waiting(state, queries)?
    {
        return Ok(super::state_based_choice::Derived::Pending(
            super::state_based_choice::Choice {
                controller,
                anchor: card,
                action: super::state_based_choice::Action::ReturnEntry,
            },
        ));
    }
    // A permanent that was just turned face up makes its choice first.
    if state.has_objects_with_designations()
        && let Some((controller, choice)) = super::face_up_choice::choice(state, queries)
    {
        return Ok(super::state_based_choice::Derived::Pending(
            super::state_based_choice::Choice {
                controller,
                anchor: choice.candidates[0],
                action: super::state_based_choice::Action::FaceUpHost(choice),
            },
        ));
    }
    // Preparation already handled conditional effects and designations.
    // With only stable permanents and no nonbattlefield candidates, the
    // only remaining actions are player and team outcomes. Checked still
    // derives the complete batch and compares it, including any choices.
    let game = state.active_game_id();
    let stable = state.has_sba_safe_battlefield(game, queries.pack.catalog(), queries.rules)
        && state.no_other_state_based_candidates(
            game,
            super::prepared::PREPARED_COPY,
            queries.rules,
        );
    if stable {
        let terminal = terminal_mutations(state, queries)?;
        if checked {
            let full = super::state_based_choice::derive(state, queries, true, &[], waiting)?;
            assert!(
                matches!(full, super::state_based_choice::Derived::Complete(events) if events == terminal),
                "stable battlefield disagrees with state-based derivation"
            );
        }
        return Ok(super::state_based_choice::Derived::Complete(terminal));
    }
    if state.has_objects_with_designations()
        && let Some((controller, choice)) = super::commander_return::choice(state, queries)
    {
        return Ok(super::state_based_choice::Derived::Pending(
            super::state_based_choice::Choice {
                controller,
                anchor: choice.candidates[0],
                action: super::state_based_choice::Action::CommanderReturn(choice),
            },
        ));
    }
    super::state_based_choice::derive(state, queries, checked, &[], waiting)
}

/// Whether a rule of the controller keeps this planeswalker on the
/// battlefield with zero loyalty (rule 704.5i).
fn keeps_zero_loyalty(
    state: &MagicState,
    pack: &CardPack,
    queries: RulesEnvironment<'_>,
    object: vizier_core::ObjectId,
) -> Result<bool, EngineFault> {
    let controller = derive_controller(state, pack.catalog(), queries.rules, object)
        .map_err(|_| EngineFault::Characteristics)?;
    let Some(controller) = controller else {
        return Ok(false);
    };
    super::loss::has_restriction(
        queries.query(state),
        controller,
        &vizier_content_magic::StaticRestriction::ControllerPlaneswalkersKeepZeroLoyalty,
    )
}

/// The legend-rule group whose controller must choose a survivor, if the
/// simultaneous state-based batch requires survivor answers.
/// The common driver asks before applying any of that batch's actions.
#[cfg(test)]
pub(super) fn pending_legend_choice(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    checked: bool,
) -> Result<Option<super::state_based_choice::Choice>, EngineFault> {
    if matches!(
        state.active_instance().status,
        crate::state::GameInstanceStatus::Complete { .. }
    ) || matches!(state.status, MatchStatus::Ended { .. })
        || super::turn::in_opening_setup(state)
    {
        return Ok(None);
    }
    Ok(
        match super::state_based_choice::derive(state, queries, checked, &[], &[])? {
            super::state_based_choice::Derived::Pending(choice) => Some(choice),
            super::state_based_choice::Derived::Complete(_) => None,
        },
    )
}

fn expired_conditional_effects(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut removals = Vec::new();
    for id in state.conditional_duration_effect_candidates(state.active_game_id()) {
        let effect = state
            .effects()
            .get(id)
            .ok_or(EngineFault::Characteristics)?;
        if effect.game != state.active_game_id() {
            continue;
        }
        // Rule 611.2b. An effect of any kind that lasts while its controller
        // controls an object ends once that is no longer so.
        if let crate::state::Duration::WhileSourceControlled(source) = &effect.duration {
            let controlled = match source {
                ObjectReference::Live(source) if state.objects().get(*source).is_some() => {
                    derive_controller(state, pack.catalog(), rules, *source)
                        .map_err(|_| EngineFault::Characteristics)?
                        == effect.controller
                }
                ObjectReference::Live(_) | ObjectReference::LastKnown(_) => false,
            };
            if !controlled {
                removals.push(MagicEventKind::EffectRemoved {
                    effect: id,
                    before: Box::new(effect.clone()),
                });
            }
            continue;
        }
        let EffectKind::Continuous(continuous) = &effect.kind else {
            super::untap_step_restriction::expire_counter_bound(state, effect, &mut removals)?;
            continue;
        };
        let conditions = &continuous.duration_conditions;
        if conditions.is_empty() {
            return Err(EngineFault::Characteristics);
        }
        let source = match &effect.duration {
            crate::state::Duration::WhileSource(ObjectReference::Live(source))
            | crate::state::Duration::WhileSourceRemainsTapped {
                source: ObjectReference::Live(source),
                ..
            } => *source,
            crate::state::Duration::Permanent
            | crate::state::Duration::UntilEndOfTurn(_)
            | crate::state::Duration::UntilEndOfCombat(_)
            | crate::state::Duration::UntilNextTurn { .. }
            | crate::state::Duration::UntilNextStep { .. }
            | crate::state::Duration::UntilControllerUntap(_)
            | crate::state::Duration::WhileSource(ObjectReference::LastKnown(_))
            | crate::state::Duration::WhileSourceControlled(_)
            | crate::state::Duration::DuringNextTurn { .. }
            | crate::state::Duration::WhileSourceRemainsTapped {
                source: ObjectReference::LastKnown(_),
                ..
            }
            | crate::state::Duration::UntilEvent(_)
            | crate::state::Duration::UntilOccurrence { .. }
            | crate::state::Duration::Uses(_)
            | crate::state::Duration::ForecastReveal { .. }
            | crate::state::Duration::MiracleReveal { .. } => {
                return Err(EngineFault::Characteristics);
            }
        };
        let holds = duration_active(state, &effect.duration)
            && conditions.iter().try_fold(true, |holds, condition| {
                if !holds {
                    return Ok(false);
                }
                duration_condition_holds(
                    state,
                    pack,
                    rules,
                    effect.controller,
                    source,
                    &continuous.affected,
                    *condition,
                )
            })?;
        if !holds {
            removals.push(MagicEventKind::EffectRemoved {
                effect: id,
                before: Box::new(effect.clone()),
            });
        }
    }
    Ok(removals)
}

fn duration_condition_holds(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    effect_controller: Option<PlayerId>,
    source: vizier_core::ObjectId,
    affected: &AffectedSetPolicy,
    condition: vizier_rules::DurationCondition,
) -> Result<bool, EngineFault> {
    match condition {
        vizier_rules::DurationCondition::ObjectHasCounter { object, counter } => {
            let counter = super::source_counter::kind_id(counter);
            Ok(duration_objects(affected, source, object)?
                .iter()
                .all(|object| {
                    state
                        .objects()
                        .get(*object)
                        .and_then(|object| object.counters.get(&counter))
                        .is_some_and(|count| count.get() > 0)
                }))
        }
        vizier_rules::DurationCondition::ObjectIsTapped { object } => {
            Ok(duration_objects(affected, source, object)?
                .iter()
                .all(|object| {
                    state.objects().get(*object).is_some_and(|state| {
                    matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.tapped)
                })
                }))
        }
        vizier_rules::DurationCondition::ObjectControlledBy { object, player } => {
            let player = match player {
                vizier_rules::DurationPlayer::EffectController => {
                    effect_controller.ok_or(EngineFault::Characteristics)?
                }
                vizier_rules::DurationPlayer::PermittedPlayer => {
                    return Err(EngineFault::Characteristics);
                }
            };
            duration_objects(affected, source, object)?
                .into_iter()
                .try_fold(true, |holds, object| {
                    if !holds {
                        return Ok(false);
                    }
                    derive_controller(state, pack.catalog(), rules, object)
                        .map(|controller| controller == Some(player))
                        .map_err(|_| EngineFault::Characteristics)
                })
        }
        vizier_rules::DurationCondition::ObjectInState { object, fact } => {
            duration_objects(affected, source, object)?
                .into_iter()
                .try_fold(true, |holds, object| {
                    if !holds || state.objects().get(object).is_none() {
                        return Ok(false);
                    }
                    crate::state::characteristics::settled_object_state(
                        state,
                        pack.catalog(),
                        rules,
                        object,
                        fact,
                    )
                    .map_err(|_| EngineFault::Characteristics)?
                    .ok_or(EngineFault::Characteristics)
                })
        }
        vizier_rules::DurationCondition::CompareCharacteristics {
            left_object,
            left,
            comparison,
            right_object,
            right,
        } => {
            let left_objects = duration_objects(affected, source, left_object)?;
            let right_objects = duration_objects(affected, source, right_object)?;
            for left_object in left_objects {
                let left = duration_characteristic(state, pack, rules, left_object, left)?;
                for right_object in &right_objects {
                    let right = duration_characteristic(state, pack, rules, *right_object, right)?;
                    if !match comparison {
                        vizier_rules::DurationComparison::LessThanOrEqual => left <= right,
                    } {
                        return Ok(false);
                    }
                }
            }
            Ok(true)
        }
    }
}

fn duration_objects(
    affected: &AffectedSetPolicy,
    source: vizier_core::ObjectId,
    object: vizier_rules::DurationObject,
) -> Result<Vec<vizier_core::ObjectId>, EngineFault> {
    match object {
        vizier_rules::DurationObject::Source => Ok(vec![source]),
        vizier_rules::DurationObject::Affected => match affected {
            AffectedSetPolicy::Locked(objects)
            | AffectedSetPolicy::LockedSpellToPermanent(objects) => objects
                .iter()
                .map(|object| match object {
                    ObjectReference::Live(object) => Ok(*object),
                    ObjectReference::LastKnown(_) => Err(EngineFault::Characteristics),
                })
                .collect(),
            AffectedSetPolicy::Dynamic(_) | AffectedSetPolicy::PerPart(_) => {
                Err(EngineFault::Characteristics)
            }
        },
    }
}

fn duration_characteristic(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    object: vizier_core::ObjectId,
    characteristic: vizier_rules::DurationCharacteristic,
) -> Result<crate::state::GameInt, EngineFault> {
    let characteristics = derive_characteristics_shared(state, pack.catalog(), rules, object)
        .map_err(|_| EngineFault::Characteristics)?;
    match characteristic {
        // A live noncreature can lack power. Rule 107.2 supplies zero for the comparison.
        vizier_rules::DurationCharacteristic::Power => {
            Ok(characteristics.power.unwrap_or(crate::state::GameInt::ZERO))
        }
    }
}

pub(super) fn valid_aura_attachment(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    aura: vizier_core::ObjectId,
    aura_face: vizier_content_magic::FaceDefId,
) -> Result<bool, EngineFault> {
    let pack = queries.pack;
    if super::licid::active(state, aura) {
        return valid_aura_attachment_by_current_ability(state, queries, aura);
    }
    // A copy of an Aura enchants what the copied card enchants (CR 707.2).
    let copied = state
        .objects()
        .get(aura)
        .and_then(|object| object.representation.card_like())
        .is_some_and(|card| card.copy.is_some());
    let ability = if copied {
        queries.query(state).aura_spell_ability(aura)
    } else {
        pack.aura_spell_ability_of_face(aura_face)
    };
    // A permanent that became an Aura has the enchant ability that the
    // effect gave it, not one of its face (rules 303.4c and 702.5).
    let Some(ability) = ability else {
        return valid_aura_attachment_by_current_ability(state, queries, aura);
    };
    let Some(predicate) = ability.targets.first().map(|target| &target.predicate) else {
        return Ok(false);
    };
    valid_aura_attachment_with_predicate(state, queries, aura, predicate)
}

/// The attachment against the enchant ability that the permanent has now.
fn valid_aura_attachment_by_current_ability(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    aura: vizier_core::ObjectId,
) -> Result<bool, EngineFault> {
    let pack = queries.pack;
    let current = derive_characteristics_shared(state, pack.catalog(), queries.rules, aura)
        .map_err(|_| EngineFault::Characteristics)?;
    let enchant = current
        .abilities
        .iter()
        .filter_map(|id| pack.catalog().ability(*id))
        .find(|ability| {
            ability
                .traits
                .contains(&vizier_content_magic::AbilityTrait::AuraSpell)
        });
    let Some(predicate) = enchant
        .and_then(|ability| ability.targets.first())
        .map(|target| &target.predicate)
    else {
        return Ok(false);
    };
    valid_aura_attachment_with_predicate(state, queries, aura, predicate)
}

pub(super) fn valid_aura_attachment_with_predicate(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    aura: vizier_core::ObjectId,
    predicate: &TargetPredicate,
) -> Result<bool, EngineFault> {
    let target = state.relations().iter().find_map(|(_, relation)| {
        (relation.kind == RelationKind::Attachment
            && relation.from == RelationEndpoint::Object(aura))
        .then_some(relation.to)
    });
    let Some(target) = target else {
        return Ok(false);
    };
    valid_aura_target(state, queries, aura, predicate, target)
}

/// Whether the proposed endpoint forms a valid existing Aura relationship.
/// This is setup/SBA legality, not spell targeting or an attach action.
pub(super) fn valid_aura_target(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    aura: vizier_core::ObjectId,
    predicate: &TargetPredicate,
    target: RelationEndpoint,
) -> Result<bool, EngineFault> {
    aura_target_legal(state, queries, aura, predicate, target, true)
}

fn terminal_mutations(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    terminal_mutations_in_window(state, queries, LossWindow::StateBased)
}

pub(super) fn departure_mutations(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    terminal_mutations_in_window(
        state,
        RulesEnvironment::new(pack, rules, None),
        LossWindow::Departure,
    )
}

#[derive(Clone, Copy)]
enum LossWindow {
    StateBased,
    Departure,
}

/// The teams that lose for their shared life total.
fn shared_life_losers(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    check_losses: bool,
) -> Result<BTreeSet<TeamId>, EngineFault> {
    let game = active_game(state);
    let shared_life_losers = game
        .teams
        .iter()
        .filter_map(|(team, state)| {
            (check_losses
                && matches!(state.participation, TeamParticipation::Playing)
                && state
                    .shared_life
                    .is_some_and(|life| life <= CheckedI64::ZERO))
            .then_some(*team)
        })
        .collect::<BTreeSet<_>>();
    // A team with a player who can't lose can't lose (rule 810.8a).
    let mut protected_teams = BTreeSet::new();
    for team in &shared_life_losers {
        for member in game
            .teams
            .get(team)
            .into_iter()
            .flat_map(|team| &team.members)
        {
            if super::prohibition::player_prohibited(
                queries.query(state),
                *member,
                super::prohibition::PlayerAct::LoseGame,
            )? || !loss_rules(queries.query(state), *member)?.is_empty()
            {
                protected_teams.insert(*team);
            }
        }
    }
    Ok(&shared_life_losers - &protected_teams)
}

fn terminal_mutations_in_window(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    window: LossWindow,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if matches!(state.status, MatchStatus::Ended { .. })
        || matches!(
            state.active_instance().status,
            crate::state::GameInstanceStatus::Complete { .. }
        )
    {
        return Ok(Vec::new());
    }
    let game = active_game(state);
    let check_losses =
        matches!(window, LossWindow::StateBased) && !super::turn::in_opening_setup(state);
    let all_playing = game
        .players
        .values()
        .all(|player| matches!(player.participation, PlayerParticipation::Playing))
        && game.teams.values().all(|team| {
            matches!(team.participation, TeamParticipation::Playing) && !team.members.is_empty()
        });
    if all_playing {
        let any_loss_candidate = check_losses
            && (game.players.values().any(|player| {
                player.life <= CheckedI64::ZERO
                    || player.failed_draw_attempts > 0
                    || player
                        .counters
                        .get(&super::POISON_COUNTER)
                        .is_some_and(|count| count.get() >= 10)
            }) || !game.commander_history.combat_damage.is_empty()
                || game.teams.values().any(|team| {
                    team.shared_life
                        .is_some_and(|life| life <= CheckedI64::ZERO)
                }));
        if !any_loss_candidate {
            return Ok(Vec::new());
        }
    }
    let playing = game
        .player_ring
        .iter()
        .copied()
        .filter(|player| {
            matches!(
                game.players.get(player).map(|state| &state.participation),
                Some(PlayerParticipation::Playing)
            )
        })
        .collect::<Vec<_>>();
    let shared_life_losers = shared_life_losers(state, queries, check_losses)?;
    let team_members = game
        .teams
        .values()
        .flat_map(|team| team.members.iter().map(move |player| (*player, team.id)))
        .collect::<BTreeMap<_, _>>();
    let proposed_loss_reasons = playing
        .iter()
        .copied()
        .filter(|_| check_losses)
        .filter_map(|player| {
            let player_state = game.players.get(&player)?;
            if player_state.failed_draw_attempts > 0 {
                return Some((player, EndReason::EmptyLibrary));
            }
            if player_state
                .counters
                .get(&super::POISON_COUNTER)
                .is_some_and(|count| count.get() >= 10)
            {
                return Some((player, EndReason::Rule(STATE_BASED_RULE)));
            }
            if game.commander_history.lethal_to(player) {
                return Some((
                    player,
                    EndReason::Rule(crate::state::commander::COMMANDER_DAMAGE_RULE),
                ));
            }
            let team = team_members.get(&player).copied();
            (team.is_some_and(|team| shared_life_losers.contains(&team))
                || (team.is_none_or(|team| {
                    game.teams
                        .get(&team)
                        .is_none_or(|team| team.shared_life.is_none())
                }) && player_state.life <= CheckedI64::ZERO))
                .then_some((player, EndReason::LifeTotal))
        })
        .collect::<BTreeMap<_, _>>();
    let mut loss_reasons = BTreeMap::new();
    // A player who can't lose still used up the failed draw: rule 704.5b asks
    // only about draws since the last check.
    let mut mutations = Vec::new();
    for (player, reason) in proposed_loss_reasons {
        let allowed = super::loss::allowed(queries.query(state), player, reason)?;
        let replaced_by = if allowed {
            super::loss_replacement::rules(queries.query(state), player)?
        } else {
            Vec::new()
        };
        let replaced = !replaced_by.is_empty();
        super::event_body::record(
            queries.query(state),
            &mut mutations,
            replaced_by,
            &[TypedValue::Player(player)],
        )?;
        if allowed && !replaced {
            loss_reasons.insert(player, reason);
        } else if reason == EndReason::EmptyLibrary
            && let Some(player_state) = game.players.get(&player)
        {
            mutations.push(MagicEventKind::FailedDrawAttemptsChanged {
                game: state.active_game_id(),
                player,
                before: player_state.failed_draw_attempts,
                after: 0,
            });
        }
    }
    let losers = loss_reasons.keys().copied().collect::<Vec<_>>();
    let losing_teams = game
        .team_ring
        .iter()
        .copied()
        .filter(|team| {
            game.teams.get(team).is_some_and(|team_state| {
                matches!(team_state.participation, TeamParticipation::Playing)
                    && (shared_life_losers.contains(team)
                        || team_state.members.iter().all(|member| {
                            losers.contains(member)
                                || !matches!(
                                    game.players.get(member).map(|player| &player.participation),
                                    Some(PlayerParticipation::Playing)
                                )
                        }))
            })
        })
        .collect::<Vec<_>>();
    let previously_eliminated = game
        .players
        .values()
        .any(|player| !matches!(player.participation, PlayerParticipation::Playing));
    if losers.is_empty() && losing_teams.is_empty() && !previously_eliminated {
        return Ok(mutations);
    }

    for player in &losers {
        if let Some(event) =
            super::loss::attempt(queries.query(state), *player, loss_reasons[player])?
        {
            mutations.push(event);
        }
    }
    mutations.extend(losing_teams.iter().copied().map(|team| {
        MagicEventKind::TeamParticipationChanged {
            game: state.active_game_id(),
            team,
            before: TeamParticipation::Playing,
            after: TeamParticipation::Lost {
                event: state.next_event,
                reason: if shared_life_losers.contains(&team) {
                    EndReason::LifeTotal
                } else {
                    game.teams
                        .get(&team)
                        .and_then(|state| {
                            state
                                .members
                                .iter()
                                .find_map(|member| loss_reasons.get(member).copied())
                        })
                        .unwrap_or(EndReason::Rule(STATE_BASED_RULE))
                },
            },
        }
    }));
    mutations.extend(loss_reasons.keys().filter_map(|player| {
        let before = game.players.get(player)?.failed_draw_attempts;
        (before > 0).then_some(MagicEventKind::FailedDrawAttemptsChanged {
            game: state.active_game_id(),
            player: *player,
            before,
            after: 0,
        })
    }));
    let surviving_teams = game
        .team_ring
        .iter()
        .copied()
        .filter(|team| {
            game.teams.get(team).is_some_and(|team_state| {
                matches!(team_state.participation, TeamParticipation::Playing)
                    && !losing_teams.contains(team)
            })
        })
        .collect::<Vec<_>>();
    let unteamed_survivors = playing
        .iter()
        .copied()
        .filter(|player| !losers.contains(player) && !team_members.contains_key(player))
        .collect::<Vec<_>>();
    if surviving_teams.len() + unteamed_survivors.len() > 1 {
        return Ok(mutations);
    }
    let winning_players = winning_players(
        game,
        surviving_teams.first().copied(),
        unteamed_survivors.first().copied(),
    );
    if winning_players.len() == 1 {
        let winner = *winning_players.first().expect("one winning player");
        mutations.extend(ante_ownership_mutations(state, winner));
    }
    mutations.extend(super::knowledge::reveal_face_down(
        queries.query(state),
        |_| true,
    )?);
    mutations.push(completion_mutation(state, &winning_players, &loss_reasons));
    Ok(mutations)
}

/// The rules that replace the loss of `player` with their event body.
fn loss_rules(
    query: super::query::RulesQuery<'_>,
    player: PlayerId,
) -> Result<Vec<super::event_body::BodyRule>, EngineFault> {
    super::event_body::rules(
        query,
        player,
        &vizier_content_magic::StaticRestriction::ReplaceGameLossWithBody,
    )
}

/// A directed win completes the game; it is not an attempt to make opponents lose.
pub(super) fn directed_win(
    engine: &super::MagicEngine,
    winner: PlayerId,
    reason: EndReason,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    // A player who can't win stays in the game (rules 101.2 and 810.8a).
    if super::prohibition::player_prohibited(
        engine.rules_query(),
        winner,
        super::prohibition::PlayerAct::WinGame,
    )? {
        return Ok(Vec::new());
    }
    let state = &engine.state;
    let game = active_game(state);
    let team = game.team_ring.iter().copied().find(|team| {
        game.teams
            .get(team)
            .is_some_and(|team| team.members.contains(&winner))
    });
    let winners = winning_players(game, team, Some(winner));
    let mut mutations = if winners.len() == 1 {
        ante_ownership_mutations(state, winner)
    } else {
        Vec::new()
    };
    mutations.extend(super::knowledge::reveal_face_down(
        engine.rules_query(),
        |_| true,
    )?);
    mutations.push(completion_mutation(
        state,
        &winners,
        &BTreeMap::from([(winner, reason)]),
    ));
    Ok(mutations)
}

fn completion_mutation(
    state: &MagicState,
    winning_players: &BTreeSet<PlayerId>,
    loss_reasons: &BTreeMap<PlayerId, EndReason>,
) -> MagicEventKind {
    let game = active_game(state);
    let outcomes = game
        .player_ring
        .iter()
        .copied()
        .map(|player| PlayerOutcome {
            player,
            result: if winning_players.is_empty() {
                WinLossDraw::Draw
            } else if winning_players.contains(&player) {
                WinLossDraw::Win
            } else {
                WinLossDraw::Loss
            },
        })
        .collect();
    let existing_reasons = game
        .players
        .values()
        .filter_map(|player| match player.participation {
            PlayerParticipation::Lost { reason, .. } => Some(reason),
            PlayerParticipation::Conceded { .. } => Some(EndReason::Concession),
            PlayerParticipation::Playing | PlayerParticipation::Left { .. } => None,
        });
    let all_reasons = loss_reasons
        .values()
        .copied()
        .chain(existing_reasons)
        .collect::<Vec<_>>();
    let first_reason = all_reasons.first().copied();
    let reason = first_reason
        .filter(|first| all_reasons.iter().all(|reason| reason == first))
        .unwrap_or(EndReason::Rule(STATE_BASED_RULE));
    if game.parent.is_some() {
        MagicEventKind::GameInstanceStatusChanged {
            game: game.id,
            before: game.status.clone(),
            after: crate::state::GameInstanceStatus::Complete {
                event: state.next_event,
                outcomes,
                reason,
            },
        }
    } else {
        MagicEventKind::MatchStatusChanged {
            before: state.status.clone(),
            after: MatchStatus::Ended {
                event: state.next_event,
                outcomes,
                reason,
            },
        }
    }
}

fn ante_ownership_mutations(state: &MagicState, winner: PlayerId) -> Vec<MagicEventKind> {
    let game = active_game(state);
    let Some(ante) = game.regions.iter().find_map(|(_, region)| {
        (region.kind == ZoneKind::Ante && region.scope == RegionScope::Shared).then_some(region)
    }) else {
        return Vec::new();
    };
    ante.loose_objects
        .iter()
        .copied()
        .flat_map(|object| {
            super::object_owner::mutations(state, object, winner).unwrap_or_default()
        })
        .collect()
}

fn winning_players(
    game: &crate::state::GameInstanceState,
    team: Option<TeamId>,
    player: Option<PlayerId>,
) -> BTreeSet<PlayerId> {
    if let Some(team) = team {
        return game
            .teams
            .get(&team)
            .map(|team| team.members.iter().copied().collect())
            .unwrap_or_default();
    }
    player.into_iter().collect()
}

#[cfg(test)]
#[path = "state_based_deadline_tests.rs"]
mod event_deadline_tests;

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use vizier_core::{
        ActorId, CheckedI64, ClientCommandId, DeterministicRng, Hash256, MatchId, PlayerId,
        StateRevision,
    };

    use super::terminal_mutations;
    use crate::state::{
        EndReason, MagicEventKind, MagicState, MatchHeader, PlayerParticipation, PlayerTopology,
        SeatId, TeamId, TeamParticipation, TeamTopology, TopologyDescriptor, WinLossDraw, ZoneKind,
    };
    use crate::{CardPack, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};

    fn team_state() -> MagicState {
        let match_id = MatchId(*b"team-terminal-01");
        let rng = DeterministicRng::new(match_id, [9; 32], 0).snapshot();
        let topology = team_topology();
        after_opening(
            MagicState::new_match(
                MatchHeader::standard(
                    match_id,
                    Hash256([1; 32]),
                    Hash256([2; 32]),
                    rng.algorithm(),
                ),
                &topology,
                rng,
            )
            .expect("team state"),
        )
    }

    fn after_opening(mut state: MagicState) -> MagicState {
        let address = state.active_flow_address();
        let game = state.instances.get_mut(address.game).unwrap();
        for player in game.players.values_mut() {
            player.opening_hand.status = crate::state::OpeningHandStatus::Kept;
        }
        game.flows.get_mut(address.flow).unwrap().turn.step = Some(crate::state::StepKind::Upkeep);
        state
    }

    fn terminal(state: &MagicState) -> Vec<MagicEventKind> {
        let pack = CardPack::from_json_lines(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cards/vertical-slice.jsonl"
        )))
        .expect("pack");
        let rules = super::super::command::characteristic_rules(&pack);
        terminal_mutations(state, super::RulesEnvironment::new(&pack, &rules, None))
            .expect("terminal mutations")
    }

    #[test]
    fn a_last_survivor_wins_on_departure_before_state_based_losses() {
        let match_id = MatchId(*b"concede-window01");
        let rng = DeterministicRng::new(match_id, [6; 32], 0).snapshot();
        let mut state = after_opening(
            MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).unwrap(),
        );
        let game = state.instances.get_mut(state.active_game_id()).unwrap();
        game.players.get_mut(&PlayerId(1)).unwrap().life = CheckedI64::ZERO;
        game.players
            .get_mut(&PlayerId(1))
            .unwrap()
            .failed_draw_attempts = 1;
        game.players.get_mut(&PlayerId(2)).unwrap().participation = PlayerParticipation::Conceded {
            event: state.next_event,
        };
        let pack = CardPack::from_artifact(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cardpacks/vertical-slice.vzc"
        )))
        .unwrap();
        let rules = super::super::command::characteristic_rules(&pack);
        let events = super::departure_mutations(&state, &pack, &rules).unwrap();
        let [
            MagicEventKind::MatchStatusChanged {
                after:
                    crate::state::MatchStatus::Ended {
                        outcomes, reason, ..
                    },
                ..
            },
        ] = events.as_slice()
        else {
            panic!("immediate game result without state-based losses")
        };
        assert_eq!(*reason, EndReason::Concession);
        assert!(
            outcomes
                .iter()
                .any(|result| result.player == PlayerId(1) && result.result == WinLossDraw::Win)
        );
    }

    #[test]
    fn a_team_loses_only_after_its_last_playing_member_loses() {
        let mut state = team_state();
        state
            .instances
            .get_mut(state.active_game_id())
            .expect("root")
            .players
            .get_mut(&PlayerId(1))
            .expect("player")
            .life = CheckedI64::ZERO;
        let first = terminal(&state);
        assert_eq!(first.len(), 1);
        assert!(matches!(
            first[0],
            MagicEventKind::ParticipationChanged { .. }
        ));

        let event = state.next_event;
        let game = state
            .instances
            .get_mut(state.active_game_id())
            .expect("root");
        game.players
            .get_mut(&PlayerId(1))
            .expect("player")
            .participation = PlayerParticipation::Lost {
            event,
            reason: crate::state::EndReason::LifeTotal,
        };
        game.players.get_mut(&PlayerId(3)).expect("player").life = CheckedI64::ZERO;
        let final_mutations = terminal(&state);
        assert!(final_mutations.iter().any(|mutation| matches!(
            mutation,
            MagicEventKind::TeamParticipationChanged {
                team: TeamId(1),
                before: TeamParticipation::Playing,
                ..
            }
        )));
        let status = final_mutations
            .iter()
            .find_map(|mutation| match mutation {
                MagicEventKind::MatchStatusChanged { after, .. } => Some(after),
                _ => None,
            })
            .expect("terminal status");
        let crate::state::MatchStatus::Ended { outcomes, .. } = status else {
            panic!("ended match");
        };
        assert!(outcomes.iter().all(|outcome| {
            let expected = if [PlayerId(2), PlayerId(4)].contains(&outcome.player) {
                WinLossDraw::Win
            } else {
                WinLossDraw::Loss
            };
            outcome.result == expected
        }));
    }

    #[test]
    fn a_failed_draw_alone_requires_state_based_actions_and_rolls_back() {
        let match_id = MatchId(*b"failed-draw-sba!");
        let rng = DeterministicRng::new(match_id, [6; 32], 0).snapshot();
        let mut state = after_opening(
            MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).unwrap(),
        );
        let before = state.clone();
        let epoch = state.memo_epoch.derived();
        let pack = CardPack::from_artifact(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cardpacks/vertical-slice.vzc"
        )))
        .unwrap();
        let rules = super::super::command::characteristic_rules(&pack);
        let queries = super::RulesEnvironment::new(&pack, &rules, None);
        let mut transaction = crate::state::EventTransaction::new_production(&mut state, 16);
        let event = super::super::command::boundary_event(
            transaction.state(),
            crate::state::RulesSource::Rule(super::STATE_BASED_RULE),
            crate::state::CauseRef::Rule(super::STATE_BASED_RULE),
            None,
            MagicEventKind::FailedDrawAttemptsChanged {
                game: transaction.state().active_game_id(),
                player: PlayerId(2),
                before: 0,
                after: 1,
            },
        );
        transaction.stage(&event).unwrap();
        assert_eq!(transaction.state().memo_epoch.derived(), epoch);
        let mutations = super::mutations_after(&transaction, queries, false).unwrap();
        assert!(mutations.iter().any(|mutation| matches!(
            mutation,
            MagicEventKind::ParticipationChanged {
                player: PlayerId(2),
                after: PlayerParticipation::Lost {
                    reason: EndReason::EmptyLibrary,
                    ..
                },
                ..
            }
        )));
        drop(transaction);
        assert_eq!(state, before);
        assert_eq!(state.canonical_hash(), before.canonical_hash());
    }

    #[test]
    fn failed_empty_library_draw_is_consumed_by_the_terminal_action() {
        let match_id = MatchId(*b"empty-draw-test!");
        let rng = DeterministicRng::new(match_id, [6; 32], 0).snapshot();
        let mut state = after_opening(
            MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).expect("state"),
        );
        state
            .instances
            .get_mut(state.active_game_id())
            .expect("root")
            .players
            .get_mut(&PlayerId(2))
            .expect("player")
            .failed_draw_attempts = 1;

        let mutations = terminal(&state);
        assert!(mutations.iter().any(|mutation| matches!(
            mutation,
            MagicEventKind::ParticipationChanged {
                player: PlayerId(2),
                after: PlayerParticipation::Lost {
                    reason: EndReason::EmptyLibrary,
                    ..
                },
                ..
            }
        )));
        assert!(mutations.iter().any(|mutation| matches!(
            mutation,
            MagicEventKind::FailedDrawAttemptsChanged {
                player: PlayerId(2),
                before: 1,
                after: 0,
                ..
            }
        )));
        assert!(mutations.iter().any(|mutation| matches!(
            mutation,
            MagicEventKind::MatchStatusChanged {
                after: crate::state::MatchStatus::Ended {
                    reason: EndReason::EmptyLibrary,
                    ..
                },
                ..
            }
        )));
    }

    #[test]
    fn team_terminal_events_replay_through_the_production_reducer() {
        let topology = team_topology();
        let pack = CardPack::from_json_lines(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cards/vertical-slice.jsonl"
        )))
        .expect("pack");
        let mut engine = MagicEngine::new_with_topology(
            MatchId(*b"team-replay-0001"),
            [7; 32],
            pack,
            &topology,
            topology
                .players
                .iter()
                .map(|player| (player.player, Vec::new()))
                .collect(),
            0,
        )
        .expect("engine");
        for state in [
            &mut *engine.initial_state.lock().expect("initial state"),
            &mut engine.state,
        ] {
            let game = state
                .instances
                .get_mut(state.active_game_id())
                .expect("root");
            game.players.get_mut(&PlayerId(1)).expect("player").life = CheckedI64::ZERO;
            game.players.get_mut(&PlayerId(3)).expect("player").life = CheckedI64::ZERO;
        }
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(1),
                actor: ActorId(101),
                player: PlayerId(1),
                base_revision: StateRevision(0),
                origin: crate::CommandOrigin::Player,
            },
            MagicCommand::PassPriority,
        );
        let MagicOutcome::Committed(batch) = outcome else {
            panic!("team terminal command must commit");
        };
        assert!(batch.events.iter().any(|event| matches!(
            event.kind,
            MagicEventKind::TeamParticipationChanged {
                team: TeamId(1),
                ..
            }
        )));
        let replay =
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .expect("team terminal replay");
        assert_eq!(replay, *engine.state());
    }

    #[test]
    fn state_based_work_yield_preserves_the_safe_state() {
        crate::game::prepared::tests::assert_lifecycle();
        let topology = team_topology();
        let pack = CardPack::from_json_lines(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cards/vertical-slice.jsonl"
        )))
        .expect("pack");
        let mut sliced = MagicEngine::new_with_topology(
            MatchId(*b"team-yield-00001"),
            [8; 32],
            pack,
            &topology,
            topology
                .players
                .iter()
                .map(|player| (player.player, Vec::new()))
                .collect(),
            0,
        )
        .expect("engine");
        for state in [
            &mut *sliced.initial_state.lock().expect("initial state"),
            &mut sliced.state,
        ] {
            let game = state
                .instances
                .get_mut(state.active_game_id())
                .expect("root");
            game.players.get_mut(&PlayerId(1)).expect("player").life = CheckedI64::ZERO;
            game.players.get_mut(&PlayerId(3)).expect("player").life = CheckedI64::ZERO;
        }
        let mut uninterrupted = sliced.clone();
        sliced.set_work_budget(1).expect("work budget");
        let meta = MagicCommandMeta {
            match_id: sliced.match_id(),
            command_id: ClientCommandId(1),
            actor: ActorId(101),
            player: PlayerId(1),
            base_revision: StateRevision(0),
            origin: crate::CommandOrigin::Player,
        };
        let safe = sliced.state().clone();
        let first = sliced.submit_tracked(meta, MagicCommand::PassPriority);
        assert!(matches!(first.outcome, MagicOutcome::WorkYield(_)));
        assert_eq!(sliced.state(), &safe);
        let duplicate = sliced.submit_tracked(meta, MagicCommand::PassPriority);
        assert!(duplicate.replayed);
        assert_eq!(duplicate.outcome, first.outcome);
        let resumed = sliced.resume_work_tracked().expect("pending work");
        assert!(matches!(resumed.outcome, MagicOutcome::Committed(_)));
        let expected = uninterrupted.submit(meta, MagicCommand::PassPriority);
        assert_eq!(resumed.outcome, expected);
        assert_eq!(sliced.state(), uninterrupted.state());
        assert_eq!(sliced.batches(), uninterrupted.batches());
    }

    fn team_topology() -> TopologyDescriptor {
        TopologyDescriptor {
            players: (0..4)
                .map(|index| PlayerTopology {
                    seat: SeatId(index),
                    player: PlayerId(index + 1),
                    starting_life: CheckedI64::new(20),
                })
                .collect(),
            teams: vec![
                TeamTopology {
                    team: TeamId(1),
                    members: vec![PlayerId(1), PlayerId(3)],
                    shared_life: None,
                },
                TeamTopology {
                    team: TeamId(2),
                    members: vec![PlayerId(2), PlayerId(4)],
                    shared_life: None,
                },
            ],
            active_player: PlayerId(1),
            enabled_shared_zones: BTreeSet::from([ZoneKind::Battlefield]),
        }
    }
}
