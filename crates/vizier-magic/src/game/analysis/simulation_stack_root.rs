//! Reconstruct simple public spells by casting and paying through production.
//! No spell program, locked cost, payment record or cast event is fabricated.

use std::collections::{BTreeMap, BTreeSet};

use vizier_core::{ActorId, ClientCommandId, ObjectId, PlayerId};

use crate::game::in_flight::InFlightSubject;
use crate::state::{MagicEventKind, ObjectRole, StackChoices, ZoneKind};
use crate::{
    AnalysisHandle, AnalysisIdentity, CardPack, CommandOrigin, MagicCommand, MagicCommandMeta,
    MagicEngine, MagicOutcome, ManaAbilityActivation, ManaPaymentChoice,
};

use super::{ObservedSimulationPosition, SimulationError, SimulationObservation};

pub(super) fn validate(
    pack: &CardPack,
    observation: &SimulationObservation,
) -> Result<(), SimulationError> {
    super::simulation_ability_stack_root::validate(pack, observation)?;
    if observation.profile == super::SimulationProfileId::DeclaredTargetedSpellsV1 {
        return super::simulation_spell_stack_root::validate(pack, observation);
    }
    let spells = observation
        .stack
        .iter()
        .filter(|entry| matches!(entry.kind, super::SimulationStackKind::Spell { .. }))
        .collect::<Vec<_>>();
    if spells.iter().any(|entry| !matches!(entry.kind, super::SimulationStackKind::Spell { card, .. } if card == entry.handle)) {
        return Err(SimulationError::InvalidObservation);
    }
    let zone = observation
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Stack && zone.owner.is_none())
        .ok_or(SimulationError::InvalidObservation)?;
    if spells.iter().any(|entry| !entry.kind.targets().is_empty())
        || spells.len() > 1
        || observation.stack.len() != observation.timing.stack_count as usize
    {
        return Err(SimulationError::UnsupportedTiming);
    }
    if zone.count as usize != spells.len()
        || zone.known.len() != spells.len()
        || zone.positions.len() != spells.len()
    {
        return Err(SimulationError::InvalidObservation);
    }
    let Some(spell) = spells.first() else {
        return Ok(());
    };
    let card = zone
        .known
        .iter()
        .find(|card| card.handle == spell.handle)
        .ok_or(SimulationError::InvalidObservation)?;
    if observation.stack.first() != Some(*spell)
        || zone.positions[0].index != 0
        || zone.positions[0].card != spell.handle
        || spell.controller != card.owner
        || spell.controller != observation.timing.active_player
        || observation.combat.is_some()
        || !observation
            .players
            .iter()
            .any(|p| p.id == spell.controller && p.spells_cast > 0)
        || !pack.is_creature(card.definition)
        || pack.has_variable_mana_cost(card.definition)
    {
        return Err(SimulationError::UnsupportedTiming);
    }
    Ok(())
}

pub(super) fn prepare(position: &mut ObservedSimulationPosition) -> Result<(), SimulationError> {
    if position.observation.profile == super::SimulationProfileId::DeclaredTargetedSpellsV1 {
        return super::simulation_spell_stack_root::prepare(position);
    }
    let Some(spell) = position
        .observation
        .stack
        .iter()
        .find(|entry| matches!(entry.kind, super::SimulationStackKind::Spell { .. }))
    else {
        return Ok(());
    };
    let player = position
        .observation
        .players
        .iter_mut()
        .find(|p| p.id == spell.controller)
        .ok_or(SimulationError::InvalidObservation)?;
    player.spells_cast = player
        .spells_cast
        .checked_sub(1)
        .ok_or(SimulationError::InvalidObservation)?;
    for card in &mut position.observation.battlefield {
        if card.facts.controller == player.id
            && matches!(card.facts.identity, AnalysisIdentity::Card(id) if position.pack.is_land(id))
        {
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
    reserved: &BTreeSet<ObjectId>,
) -> Result<(), SimulationError> {
    let Some(spell) = target
        .stack
        .iter()
        .find(|entry| matches!(entry.kind, super::SimulationStackKind::Spell { .. }))
    else {
        return Ok(());
    };
    let object = *bindings
        .get(&spell.handle)
        .ok_or(SimulationError::InvalidObservation)?;
    let candidates = target.battlefield.iter().filter(|card| {
        card.facts.tapped && card.facts.controller == spell.controller
            && matches!(card.facts.identity, AnalysisIdentity::Card(id) if engine.pack.is_land(id))
    }).map(|card| bindings[&card.handle]).collect::<Vec<_>>();
    let usable = candidates
        .iter()
        .copied()
        .filter(|source| !reserved.contains(source))
        .collect::<Vec<_>>();
    let plan = payment_plan(engine, spell.controller, object, &usable)?;
    let selected = plan
        .iter()
        .map(|activation| activation.source)
        .collect::<BTreeSet<_>>();
    restore_taps(
        engine,
        candidates
            .iter()
            .filter(|object| !selected.contains(object))
            .copied(),
    )?;
    let outcome = submit(engine, spell.controller, MagicCommand::CastSpell { object })?;
    if matches!(outcome, MagicOutcome::SuspendedPayment(_)) {
        let outcome = choose_payment(
            engine,
            spell.controller,
            ManaPaymentChoice::Pay(crate::PaymentSelection {
                sources: plan,
                ..crate::PaymentSelection::default()
            }),
        )?;
        if !matches!(outcome, MagicOutcome::Committed(_)) {
            return Err(SimulationError::Construction);
        }
    } else if !matches!(outcome, MagicOutcome::Committed(_)) || !plan.is_empty() {
        return Err(SimulationError::Construction);
    }
    let [successor] = engine.stack_objects() else {
        return Err(SimulationError::Construction);
    };
    bindings.insert(spell.handle, *successor);
    Ok(())
}

fn payment_plan(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    candidates: &[ObjectId],
) -> Result<Vec<ManaAbilityActivation>, SimulationError> {
    let subject = InFlightSubject::Cast(object);
    let requirements = engine
        .requirements_for_subject(subject, &StackChoices::default())
        .ok_or(SimulationError::Construction)?;
    let available = engine
        .available_mana_abilities_for_subject(player, subject)
        .into_iter()
        .filter(|activation| candidates.contains(&activation.source))
        .collect::<Vec<_>>();
    let permissions = engine.mana_spend_permissions_for_subject(player, subject);
    let activation_permissions = engine.mana_spend_permissions(player);
    let static_cost_sources = engine.static_cost_source_candidates();
    crate::game::payment_search::find_plan(&crate::game::payment_search::PlanRequest {
        ranks: &crate::game::payment_rank::SourceRanks::new(player, &[]),
        engine,
        player,
        subject,
        available: &available,
        requirements: &requirements,
        spend_kind: engine.mana_spend_kind_for_subject(subject),
        unlimited_mana: crate::game::mana::UnlimitedMana::default(),
        permissions: &permissions,
        activation_permissions: &activation_permissions,
        selected: &[],
        base_pool: &[],
        static_cost_sources: &static_cost_sources,
        required_taps: &[],
    })
    .ok_or(SimulationError::Construction)
}

pub(super) fn restore_taps(
    engine: &mut MagicEngine,
    objects: impl Iterator<Item = ObjectId>,
) -> Result<(), SimulationError> {
    let events = objects
        .map(|object| {
            let ObjectRole::Permanent(before) = &engine
                .rules_query()
                .object(object)
                .ok_or(SimulationError::Construction)?
                .role
            else {
                return Err(SimulationError::Construction);
            };
            let mut after = before.clone();
            after.tapped = true;
            after.tap_state_epoch = engine.state.next_timestamp;
            Ok(MagicEventKind::PermanentChanged {
                object,
                before: before.clone(),
                after,
                tapped_by: None,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    if events.is_empty() {
        return Ok(());
    }
    super::materialize::setup_commit(engine, events)
}

pub(super) fn submit(
    engine: &mut MagicEngine,
    player: PlayerId,
    command: MagicCommand,
) -> Result<MagicOutcome, SimulationError> {
    let meta = engine.in_flight.as_ref().map_or(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(20_000 + engine.state.revision.0),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        |action| action.meta,
    );
    let mut outcome = engine.submit_tracked(meta, command).outcome;
    for _ in 0..32 {
        if !matches!(outcome, MagicOutcome::WorkYield(_)) {
            break;
        }
        outcome = engine
            .resume_work_tracked()
            .ok_or(SimulationError::Construction)?
            .outcome;
    }
    Ok(outcome)
}

pub(super) fn choose_payment(
    engine: &mut MagicEngine,
    player: PlayerId,
    choice: ManaPaymentChoice,
) -> Result<MagicOutcome, SimulationError> {
    let pending = engine
        .pending_payment()
        .ok_or(SimulationError::Construction)?;
    submit(
        engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice,
        },
    )
}
