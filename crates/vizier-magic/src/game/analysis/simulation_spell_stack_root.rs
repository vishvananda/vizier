//! Ordered spell/ability announcements for the declared targeted-spell closure.
//! Every stack object comes from an ordinary production cast or activation.
use super::{
    ObservedSimulationPosition, SimulationError, SimulationObservation, SimulationPastHandle,
    SimulationStackKind, SimulationStackTarget,
};
use crate::state::{ObjectRole, PhaseKind, ZoneKind};
use crate::{
    AnalysisHandle, AnalysisIdentity, CardPack, MagicCommand, MagicEngine, MagicOutcome,
    ManaPaymentChoice, Target,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::{CardDefId, TargetPredicate};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn validate(
    pack: &CardPack,
    observation: &SimulationObservation,
) -> Result<(), SimulationError> {
    let zone = observation
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Stack && zone.owner.is_none())
        .ok_or(SimulationError::InvalidObservation)?;
    let spells = observation
        .stack
        .iter()
        .filter(|entry| matches!(entry.kind, SimulationStackKind::Spell { .. }))
        .collect::<Vec<_>>();
    if observation.stack.len() != observation.timing.stack_count as usize
        || zone.count as usize != spells.len()
        || zone.known.len() != spells.len()
        || zone.positions.len() != spells.len()
    {
        return Err(SimulationError::InvalidObservation);
    }
    let mut counts = BTreeMap::<PlayerId, i64>::new();
    for (index, entry) in observation.stack.iter().enumerate() {
        let SimulationStackKind::Spell { card, targets } = &entry.kind else {
            continue;
        };
        let known = zone
            .known
            .iter()
            .find(|known| known.handle == *card)
            .ok_or(SimulationError::InvalidObservation)?;
        let spell_index = spells
            .iter()
            .position(|spell| spell.handle == entry.handle)
            .ok_or(SimulationError::InvalidObservation)?;
        if *card != entry.handle
            || known.owner != entry.controller
            || !zone
                .positions
                .iter()
                .any(|position| position.card == *card && position.index as usize == spell_index)
            || (!pack.is_instant(known.definition)
                && (index != 0
                    || entry.controller != observation.timing.active_player
                    || observation.combat.is_some()
                    || !matches!(
                        observation.timing.phase,
                        PhaseKind::PrecombatMain | PhaseKind::PostcombatMain
                    )))
        {
            return Err(SimulationError::InvalidObservation);
        }
        validate_targets(pack, observation, known.definition, targets)?;
        if targets.iter().any(|target|matches!(target,SimulationStackTarget::PresentCard(handle) if observation.stack.iter().position(|candidate|candidate.handle==*handle).is_some_and(|target_index|target_index>=index))) {return Err(SimulationError::InvalidObservation);}
        *counts.entry(entry.controller).or_default() += 1;
    }
    for past in &observation.past_spells {
        *counts.entry(past.controller).or_default() += 1;
    }
    if counts.iter().any(|(player, count)| {
        observation
            .players
            .iter()
            .find(|p| p.id == *player)
            .is_none_or(|p| p.spells_cast < *count)
    }) {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(())
}

pub(super) fn validate_targets(
    pack: &CardPack,
    observation: &SimulationObservation,
    definition: CardDefId,
    targets: &[SimulationStackTarget],
) -> Result<(), SimulationError> {
    if pack.is_creature(definition) {
        return if targets.is_empty() {
            Ok(())
        } else {
            Err(SimulationError::InvalidObservation)
        };
    }
    if !super::targeted_spell_profile::admitted(pack, definition) {
        return Err(SimulationError::UnsupportedProfile);
    }
    let [selected] = targets else {
        return Err(SimulationError::InvalidObservation);
    };
    let abilities = pack.abilities(definition);
    let predicate = &abilities[0].targets[0].predicate;
    let valid = match (predicate, selected) {
        (TargetPredicate::Any, SimulationStackTarget::Player(player)) => {
            observation.players.iter().any(|p| p.id == *player)
        }
        (TargetPredicate::Any, SimulationStackTarget::PresentCard(handle)) => {
            observation.battlefield.iter().any(|p| {
                p.handle == *handle
                    && matches!(p.facts.identity,AnalysisIdentity::Card(id) if pack.is_creature(id))
            })
        }
        (TargetPredicate::Any, SimulationStackTarget::DepartedCard(handle)) => observation
            .past_permanents
            .iter()
            .any(|p| p.handle == *handle),
        (TargetPredicate::Spell, SimulationStackTarget::PresentCard(handle)) => {
            observation.stack.iter().any(|entry| {
                entry.handle == *handle && matches!(entry.kind, SimulationStackKind::Spell { .. })
            })
        }
        (TargetPredicate::Spell, SimulationStackTarget::DepartedCard(handle)) => {
            observation.past_spells.iter().any(|p| p.handle == *handle)
        }
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err(SimulationError::InvalidObservation)
    }
}

pub(super) fn prepare(position: &mut ObservedSimulationPosition) -> Result<(), SimulationError> {
    for entry in &position.observation.stack {
        if !matches!(entry.kind, SimulationStackKind::Spell { .. }) {
            continue;
        }
        let player = position
            .observation
            .players
            .iter_mut()
            .find(|p| p.id == entry.controller)
            .ok_or(SimulationError::InvalidObservation)?;
        player.spells_cast = player
            .spells_cast
            .checked_sub(1)
            .ok_or(SimulationError::InvalidObservation)?;
    }
    for row in &position.observation.past_spells {
        let player = position
            .observation
            .players
            .iter_mut()
            .find(|p| p.id == row.controller)
            .ok_or(SimulationError::InvalidObservation)?;
        player.spells_cast = player
            .spells_cast
            .checked_sub(1)
            .ok_or(SimulationError::InvalidObservation)?;
    }
    for card in &mut position.observation.battlefield {
        if matches!(card.facts.identity,AnalysisIdentity::Card(id) if position.pack.is_land(id)) {
            card.facts.tapped = false;
        }
    }
    position.observation.stack.clear();
    position.observation.timing.stack_count = 0;
    Ok(())
}

pub(super) fn replay(
    engine: &mut MagicEngine,
    target: &SimulationObservation,
    bindings: &mut BTreeMap<AnalysisHandle, ObjectId>,
    past: &mut BTreeMap<SimulationPastHandle, ObjectId>,
    reserved: &BTreeSet<ObjectId>,
    hypothesis: &super::SimulationHypothesis,
) -> Result<(), SimulationError> {
    let sequence = super::simulation_past_spells_root::sequence(&engine.pack, target, hypothesis)?;
    let spells = sequence
        .iter()
        .map(|(entry, _)| entry)
        .filter_map(|entry| match entry.kind {
            SimulationStackKind::Spell { card, .. } => {
                Some((card, entry.controller, bindings.get(&card).copied()))
            }
            SimulationStackKind::ActivatedAbility { .. } => None,
        })
        .map(|(card, player, object)| {
            Ok((
                card,
                player,
                object.ok_or(SimulationError::InvalidObservation)?,
            ))
        })
        .collect::<Result<Vec<_>, SimulationError>>()?;
    let plans = super::simulation_spell_mana::plans(engine, target, &spells, bindings, reserved)?;
    for (entry, past_handle) in &sequence {
        match &entry.kind {
            SimulationStackKind::Spell { card, targets } => {
                super::simulation_activation_root::set_priority(engine, entry.controller, &[])?;
                let object = *bindings
                    .get(card)
                    .ok_or(SimulationError::InvalidObservation)?;
                let mut outcome =
                    announce(engine, entry.controller, object, targets, bindings, past)?;
                let plan = plans.get(card).ok_or(SimulationError::Construction)?;
                if matches!(outcome, MagicOutcome::SuspendedPayment(_)) {
                    outcome = super::simulation_stack_root::choose_payment(
                        engine,
                        entry.controller,
                        ManaPaymentChoice::Pay(crate::PaymentSelection {
                            sources: plan.clone(),
                            ..crate::PaymentSelection::default()
                        }),
                    )?;
                } else if !plan.is_empty() {
                    return Err(SimulationError::Construction);
                }
                if !matches!(outcome, MagicOutcome::Committed(_)) {
                    return Err(SimulationError::Construction);
                }
                let successor = *engine
                    .stack_objects()
                    .last()
                    .ok_or(SimulationError::Construction)?;
                bindings.insert(*card, successor);
                if let Some(handle) = past_handle {
                    past.insert(*handle, successor);
                }
            }
            SimulationStackKind::ActivatedAbility { .. } => {
                super::simulation_ability_stack_root::replay_entry(engine, entry, bindings, past)?;
            }
        }
    }
    restore_taps(engine, target, bindings)?;
    if let Some(holder) = target.timing.priority_holder {
        super::simulation_activation_root::set_priority(engine, holder, &target.timing.passed)?;
    }
    Ok(())
}

pub(super) fn announce(
    engine: &mut MagicEngine,
    player: PlayerId,
    object: ObjectId,
    targets: &[SimulationStackTarget],
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    past: &BTreeMap<SimulationPastHandle, ObjectId>,
) -> Result<MagicOutcome, SimulationError> {
    let outcome =
        super::simulation_stack_root::submit(engine, player, MagicCommand::CastSpell { object })?;
    if targets.is_empty() {
        return Ok(outcome);
    }
    let [selected] = targets else {
        return Err(SimulationError::InvalidObservation);
    };
    let MagicOutcome::Suspended(decision) = outcome else {
        return Err(SimulationError::Construction);
    };
    let selected = match selected {
        SimulationStackTarget::Player(player) => Target::Player(*player),
        SimulationStackTarget::PresentCard(handle) => Target::Object(
            *bindings
                .get(handle)
                .ok_or(SimulationError::InvalidObservation)?,
        ),
        SimulationStackTarget::DepartedCard(handle) => {
            Target::Object(*past.get(handle).ok_or(SimulationError::InvalidHypothesis)?)
        }
    };
    let command = decision
        .choose_single(selected)
        .ok_or(SimulationError::Construction)?;
    super::simulation_stack_root::submit(engine, player, command)
}

fn restore_taps(
    engine: &mut MagicEngine,
    target: &SimulationObservation,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    let objects=target.battlefield.iter().filter(|card|card.facts.tapped&&matches!(card.facts.identity,AnalysisIdentity::Card(id) if engine.pack.is_land(id))&&!target.payment.as_ref().is_some_and(|payment|payment.selected.iter().any(|activation|activation.source==card.handle)))
        .map(|card|bindings.get(&card.handle).copied().ok_or(SimulationError::InvalidObservation)).collect::<Result<Vec<_>,_>>()?;
    let untapped = objects
        .into_iter()
        .filter(|object| {
            engine.rules_query().object(*object).is_some_and(
                |state| matches!(&state.role,ObjectRole::Permanent(permanent) if !permanent.tapped),
            )
        })
        .collect::<Vec<_>>();
    super::simulation_stack_root::restore_taps(engine, untapped.into_iter())
}
