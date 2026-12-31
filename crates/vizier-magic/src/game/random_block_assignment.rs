use std::collections::{BTreeMap, BTreeSet};

use vizier_core::{DeterministicRng, ObjectId, PlayerId};

use super::command::{faulted, rejected};
use super::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingObjectChoiceDecision,
};
use crate::state::{
    BlockOrigin, BlockerAssignment, CombatStage, Duration, EffectId, EffectKind, EffectState,
    MagicEventKind, ObjectReference, RegionRandomSelectionEvent, RuleQueryEffect, RuleQueryKind,
    RuleTag, RulesSource, TurnIdRef, ZoneKind, duration_active,
};

pub(super) const RANDOM_BLOCK_ASSIGNMENT: RuleTag = RuleTag(50);

pub(super) fn effect_event(
    engine: &MagicEngine,
    id: EffectId,
    spell_object: ObjectId,
    spell: &crate::state::SpellState,
    controller: PlayerId,
) -> MagicEventKind {
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.state.active_game_id(),
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(ObjectReference::Live(spell_object)),
        controller: Some(controller),
        created_at: engine.state.next_timestamp,
        duration: Duration::UntilEndOfCombat(TurnIdRef {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program: spell.program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: RANDOM_BLOCK_ASSIGNMENT,
            predicate: None,
            priority: 0,
        }),
        captured: Vec::new(),
    }))
}

pub(super) fn plan_effect(
    engine: &MagicEngine,
    spell_object: ObjectId,
    spell: &crate::state::SpellState,
    controller: PlayerId,
    plan: &mut super::resolve::SpellResolutionPlan,
) -> Result<(), EngineFault> {
    let effect = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    plan.mutations.push(effect_event(
        engine,
        effect,
        spell_object,
        spell,
        controller,
    ));
    Ok(())
}

pub(super) fn active(engine: &MagicEngine) -> Option<EffectId> {
    engine.state.active_effects().find_map(|(id, effect)| {
        (matches!(
            effect.kind,
            EffectKind::Query(RuleQueryEffect {
                kind: RuleQueryKind::Permission,
                query: RANDOM_BLOCK_ASSIGNMENT,
                ..
            })
        ) && duration_active(&engine.state, &effect.duration))
        .then_some(id)
    })
}

pub(super) fn is_choice(engine: &MagicEngine, effect: EffectId) -> bool {
    active(engine) == Some(effect)
        && engine.active_flow().combat.as_ref().is_some_and(|combat| {
            combat.stage == CombatStage::AttackersDeclared && !combat.attackers.is_empty()
        })
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    effect: EffectId,
) -> MagicOutcome {
    let Some(combat) = engine.active_flow().combat.as_ref() else {
        return faulted(EngineFault::CombatMissing);
    };
    let Some(player) = combat.defending_players.first().copied() else {
        return faulted(EngineFault::CombatHasNoDefender);
    };
    if combat.attackers.is_empty() {
        return finish(engine, meta, effect, &[]);
    }
    let candidates = candidates(engine, player, &[]);
    let in_flight = match super::in_flight::InFlightAction::for_special_object_choice(
        &engine.state,
        meta,
        effect,
        player,
        candidates.clone(),
    ) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let outcome = pending(engine, &in_flight, effect, player, candidates);
    engine.in_flight = Some(in_flight);
    outcome
}

pub(super) fn current_candidates(
    engine: &MagicEngine,
    effect: EffectId,
    chosen: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    if !is_choice(engine, effect) {
        return None;
    }
    let combat = engine.active_flow().combat.as_ref()?;
    let player = combat.defending_players.first().copied()?;
    if !valid_prefix(engine, player, combat, chosen) {
        return None;
    }
    let pile = pile_index(combat, chosen);
    (pile < combat.attackers.len()).then(|| candidates(engine, player, chosen))
}

// A separator is the next attacker in declaration order. Each other item
// must have been an offered blocker at that exact point in the same prefix.
// The native cursor and recipient reconstruction share this history owner.
fn valid_prefix(
    engine: &MagicEngine,
    player: PlayerId,
    combat: &crate::state::CombatState,
    chosen: &[ObjectId],
) -> bool {
    let mut pile = 0;
    for (index, object) in chosen.iter().enumerate() {
        let Some(attacker) = combat.attackers.get(pile) else {
            return false;
        };
        if *object == attacker.attacker {
            pile += 1;
        } else if !candidates(engine, player, &chosen[..index]).contains(object) {
            return false;
        }
    }
    true
}

pub(super) fn decision_player(engine: &MagicEngine, effect: EffectId) -> Option<PlayerId> {
    is_choice(engine, effect).then(|| {
        engine
            .active_flow()
            .combat
            .as_ref()?
            .defending_players
            .first()
            .copied()
    })?
}

fn pile_index(combat: &crate::state::CombatState, chosen: &[ObjectId]) -> usize {
    let attackers = combat
        .attackers
        .iter()
        .map(|attacker| attacker.attacker)
        .collect::<BTreeSet<_>>();
    chosen
        .iter()
        .filter(|object| attackers.contains(object))
        .count()
}

fn candidates(engine: &MagicEngine, player: PlayerId, chosen: &[ObjectId]) -> Vec<ObjectId> {
    let combat = engine.active_flow().combat.as_ref().expect("combat choice");
    let attackers = combat
        .attackers
        .iter()
        .map(|attacker| attacker.attacker)
        .collect::<BTreeSet<_>>();
    let start = chosen
        .iter()
        .rposition(|object| attackers.contains(object))
        .map_or(0, |index| index + 1);
    let current = chosen[start..].iter().copied().collect::<BTreeSet<_>>();
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| engine.controller(*object) == Some(player))
        .filter(|object| {
            matches!(
                engine.state.objects().get(*object).map(|object| &object.role),
                Some(crate::state::ObjectRole::Permanent(permanent)) if !permanent.phased_out
            ) && engine.is_current_creature(*object)
        })
        .filter(|object| !current.contains(object))
        .filter(|object| {
            let prior = chosen[..start]
                .iter()
                .filter(|candidate| **candidate == *object)
                .count();
            prior < engine.block_capacity(*object)
        })
        .collect()
}

pub(super) fn finish_choice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    effect: EffectId,
    selected: Option<ObjectId>,
    chosen: &[ObjectId],
    in_flight: &mut super::in_flight::InFlightAction,
) -> MagicOutcome {
    let Some(combat) = engine.active_flow().combat.as_ref() else {
        return faulted(EngineFault::CombatMissing);
    };
    let Some(player) = combat.defending_players.first().copied() else {
        return faulted(EngineFault::CombatHasNoDefender);
    };
    let pile = pile_index(combat, chosen);
    let mut next = chosen.to_vec();
    if let Some(selected) = selected {
        next.push(selected);
    } else {
        let Some(attacker) = combat.attackers.get(pile).map(|attacker| attacker.attacker) else {
            return rejected(CommandRejection::IllegalObjectDecision);
        };
        next.push(attacker);
    }
    let next_pile = pile_index(combat, &next);
    if next_pile >= combat.attackers.len() {
        return finish(engine, meta, effect, &next);
    }
    let candidates = candidates(engine, player, &next);
    if let Err(error) =
        in_flight.continue_special_object_choice(effect, player, candidates.clone(), next)
    {
        return faulted(error);
    }
    pending(engine, in_flight, effect, player, candidates)
}

fn pending(
    engine: &MagicEngine,
    in_flight: &super::in_flight::InFlightAction,
    effect: EffectId,
    player: PlayerId,
    candidates: Vec<ObjectId>,
) -> MagicOutcome {
    MagicOutcome::SuspendedObjectChoice(PendingObjectChoiceDecision {
        id: in_flight.decision,
        player,
        authority: engine
            .decision_authority(player)
            .expect("validated random-block-assignment decision player"),
        source: pending_source(engine, effect)
            .expect("random block assignment combat has an attacker"),
        expected_revision: in_flight.decision_revision,
        candidates,
    })
}

pub(super) fn pending_source(engine: &MagicEngine, effect: EffectId) -> Option<ObjectId> {
    if !is_choice(engine, effect) {
        return None;
    }
    effect_source(engine, effect).or_else(|| {
        engine
            .active_flow()
            .combat
            .as_ref()?
            .attackers
            .first()
            .map(|attacker| attacker.attacker)
    })
}

fn effect_source(engine: &MagicEngine, effect: EffectId) -> Option<ObjectId> {
    let RulesSource::Object(reference) = &engine.state.effects().get(effect)?.source else {
        return None;
    };
    engine
        .state
        .active_objects()
        .find_map(|(object, _)| {
            engine
                .object_reference_matches(reference, object)
                .then_some(object)
        })
        .or_else(|| match reference {
            ObjectReference::Live(object) => Some(*object),
            ObjectReference::LastKnown(last_known) => {
                Some(engine.state.last_known.get(*last_known)?.object.id)
            }
        })
}

// The only random choices are among attackers eligible for the next pile.
fn choose_attackers(
    engine: &MagicEngine,
    combat: &crate::state::CombatState,
) -> Result<(Vec<ObjectId>, Vec<MagicEventKind>), EngineFault> {
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let mut remaining = combat
        .attackers
        .iter()
        .map(|attack| attack.attacker)
        .collect::<Vec<_>>();
    let mut selected = Vec::with_capacity(remaining.len());
    let mut events = Vec::with_capacity(remaining.len().saturating_sub(1));
    let mut rng = DeterministicRng::from_snapshot(engine.state.rng);
    while remaining.len() > 1 {
        let rng_before = rng.snapshot();
        let domain = u64::try_from(remaining.len()).map_err(|_| EngineFault::ProgramEvaluation)?;
        let draw = rng
            .uniform_index(domain)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        let index = usize::try_from(draw.result).map_err(|_| EngineFault::ProgramEvaluation)?;
        let attacker = remaining[index];
        events.push(MagicEventKind::RegionRandomSelection(Box::new(
            RegionRandomSelectionEvent {
                game: engine.state.active_game_id(),
                region: battlefield.region,
                candidates: remaining.clone(),
                selected: vec![attacker],
                rng_before,
                rng_after: rng.snapshot(),
                draws: vec![draw],
            },
        )));
        selected.push(remaining.remove(index));
    }
    selected.extend(remaining);
    Ok((selected, events))
}

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    effect: EffectId,
    chosen: &[ObjectId],
) -> MagicOutcome {
    let Some(before) = engine.active_flow().combat.clone() else {
        return faulted(EngineFault::CombatMissing);
    };
    let Some(rules_source) = engine
        .state
        .effects()
        .get(effect)
        .map(|effect| effect.source.clone())
    else {
        return faulted(EngineFault::EffectIdentity);
    };
    let Some(player) = before.defending_players.first().copied() else {
        return faulted(EngineFault::CombatHasNoDefender);
    };
    let attacker_ids = before
        .attackers
        .iter()
        .map(|attacker| attacker.attacker)
        .collect::<BTreeSet<_>>();
    let mut piles = Vec::<Vec<ObjectId>>::new();
    let mut current = Vec::new();
    for object in chosen {
        if attacker_ids.contains(object) {
            piles.push(std::mem::take(&mut current));
        } else {
            current.push(*object);
        }
    }
    if piles.len() != before.attackers.len() {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let (randomized_attackers, draws) = match choose_attackers(engine, &before) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let mut groups = BTreeMap::<ObjectId, Vec<ObjectId>>::new();
    let attacks = super::combat_blocker_count::AttackIndex::new(&before);
    for (mut pile, attacker) in piles.into_iter().zip(randomized_attackers) {
        let Some((defender, band)) = attacks.get(attacker) else {
            return faulted(EngineFault::InvalidInFlightCursor);
        };
        pile.retain(|&blocker| {
            engine.can_block(blocker, player)
                && engine.can_block_attacker(blocker, attacker)
                // This replacement provides no window to pay a cost to block.
                && engine.block_is_free(blocker, band)
        });
        if band.iter().any(|member| {
            pile.len() < super::combat_blocker_count::minimum(engine, *member, defender)
        }) {
            continue;
        }
        for blocker in pile {
            let entry = groups.entry(blocker).or_default();
            if entry.iter().any(|candidate| band.contains(candidate)) {
                continue;
            }
            entry.extend(band.iter().copied());
        }
    }
    let mut after = before.clone();
    after.stage = CombatStage::BlockersDeclared;
    after.blockers = groups
        .into_iter()
        .map(|(blocker, attackers)| BlockerAssignment {
            blocker,
            controller: player,
            attackers,
            origin: BlockOrigin::EffectMadeBlocking,
            declared_at: engine.state.next_event,
        })
        .collect();
    let before_turn = engine.active_flow().turn.clone();
    let after_turn = match super::turn::with_part(
        &before_turn,
        crate::state::PhaseKind::Combat,
        Some(crate::state::StepKind::DeclareBlockers),
    ) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let active = engine.priority_starter();
    let mut mutations = Vec::new();
    let transition = engine.push_turn_transition(&mut mutations, before_turn, after_turn);
    mutations.extend(draws);
    let Some(caused_by) = u64::try_from(mutations.len())
        .ok()
        .and_then(|offset| engine.state.next_event.0.checked_add(offset))
        .map(vizier_core::EventSeq)
    else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    super::combat_blocker_count::mark_blocked(&mut after, caused_by);
    after.record_blockers();
    mutations.push(MagicEventKind::CombatChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before: Some(Box::new(before)),
        after: Some(Box::new(after.clone())),
    });
    match super::combat_opponents::record(engine, &after) {
        Ok(events) => mutations.extend(events),
        Err(error) => return faulted(error),
    }
    if let Err(error) = engine.append_scheduled_boundary(&transition, &mut mutations) {
        return faulted(error);
    }
    let mut observed =
        match super::delayed_destruction::combat_block_triggers(engine, &after, caused_by) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
    if let Err(error) = super::trigger_rule::apply_uncaused(engine.rules_query(), &mut observed, 0)
    {
        return faulted(error);
    }
    if let Err(error) = engine.retain_declaration_triggers(&mut observed) {
        return faulted(error);
    }
    match super::triggers::enqueue_triggers(&engine.state, observed) {
        Ok(events) => mutations.extend(events),
        Err(error) => return faulted(error),
    }
    mutations.push(engine.combat_priority(active));
    engine.commit(meta, rules_source, mutations)
}
