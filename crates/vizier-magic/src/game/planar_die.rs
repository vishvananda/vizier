//! The planar die (rules 901.3a and 901.9) and the planeswalking ability
//! (rule 901.8). The die has a Planeswalker face, a chaos face and four blank
//! faces. The planar die has no number, so no effect reads a result (rule
//! 901.9d). Work is linear in the objects of the shared command region.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::{EventSeq, ObjectId, PlayerId};

use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, query::RulesQuery};
use crate::state::{
    CommittedEvent, InherentAbilityKind, InherentAbilityState, MagicEventKind, MagicState,
    PendingTrigger, PendingTriggerOrigin, PerformedKeywordAction, TriggerId, TriggerPlacement,
};

/// The amount of the record of a roll: the face that shows.
pub(in crate::game) const BLANK: u64 = 0;
const PLANESWALKER: u64 = 1;
const CHAOS: u64 = 2;

const RULE: crate::state::RuleTag = crate::state::RuleTag(901_800);
pub(in crate::game) const RULES_TEXT: &str =
    "Whenever you roll the Planeswalker symbol on the planar die, planeswalk.";

/// The face of a draw from the six faces.
pub(in crate::game) const fn face(index: u64) -> u64 {
    match index {
        0 => PLANESWALKER,
        1 => CHAOS,
        _ => BLANK,
    }
}

/// Whether an effect of the game states this rule of the planar die. Work: one
/// pass over the effects, only as the die is rolled or its planeswalking
/// ability resolves.
fn holds(query: RulesQuery<'_>, rule: crate::state::RuleTag) -> bool {
    query.effects().any(|(_, effect)| {
        matches!(&effect.kind, crate::state::EffectKind::Query(stated) if stated.query == rule)
    })
}

/// The record of a roll of `player`, and of the chaos that ensues (rule
/// 901.9b).
pub(in crate::game) fn roll_events(
    query: RulesQuery<'_>,
    player: PlayerId,
    face: u64,
) -> Vec<MagicEventKind> {
    let performed = |action, amount| MagicEventKind::KeywordActionPerformed {
        game: query.address().game,
        player,
        action,
        amount,
        object: None,
        other: None,
    };
    let face = if face == BLANK && holds(query, crate::state::BLANK_PLANAR_ROLLS_ARE_CHAOS) {
        CHAOS
    } else {
        face
    };
    let mut events = vec![performed(PerformedKeywordAction::RollPlanarDie, face)];
    if face == CHAOS && super::variant_deck::chaos_can_ensue(query, player) {
        events.push(performed(PerformedKeywordAction::ChaosEnsues, 0));
    }
    events
}

/// Rule 901.8: a roll of the Planeswalker symbol in a Planechase game queues
/// the planeswalking ability, which has no source. The player of the roll
/// controls it.
pub(super) fn after_event(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    event: &CommittedEvent,
    prior: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let MagicEventKind::KeywordActionPerformed {
        game,
        player,
        action: PerformedKeywordAction::RollPlanarDie,
        amount: PLANESWALKER,
        ..
    } = event.kind
    else {
        return Ok(Vec::new());
    };
    let address = state.active_flow_address();
    let query = RulesQuery::for_flow(state, address, pack, rules)
        .map_err(|_| EngineFault::InvalidInFlightCursor)?;
    if game != address.game || !super::variant_deck::planechase(query) {
        return Ok(Vec::new());
    }
    Ok(vec![queue(query, player, event.sequence, prior)])
}

fn queue(
    query: RulesQuery<'_>,
    controller: PlayerId,
    caused_by: EventSeq,
    prior: &[MagicEventKind],
) -> MagicEventKind {
    let state = query.magic_state();
    let address = state.active_flow_address();
    let waiting = prior.iter().rev().find_map(|event| {
        if let MagicEventKind::PendingTriggersChanged {
            game, flow, after, ..
        } = event
            && *game == address.game
            && *flow == address.flow
        {
            Some(after)
        } else {
            None
        }
    });
    let before = waiting
        .unwrap_or(&query.active_flow().pending_triggers)
        .clone();
    let next = before
        .iter()
        .map(|trigger| trigger.id.0 + 1)
        .max()
        .unwrap_or(state.next_trigger.0)
        .max(state.next_trigger.0);
    let mut after = before.clone();
    after.push_back(PendingTrigger {
        id: TriggerId(next),
        origin: PendingTriggerOrigin::Inherent(InherentAbilityKind::Planeswalking),
        placement: TriggerPlacement::Waiting,
        controller,
        caused_by,
        captured: Vec::new(),
    });
    MagicEventKind::PendingTriggersChanged {
        game: address.game,
        flow: address.flow,
        before,
        after,
    }
}

/// The planeswalking ability resolves: its controller planeswalks (rule
/// 701.31).
pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &InherentAbilityState,
) -> MagicOutcome {
    match resolution(engine, object, ability.controller) {
        Ok(plan) => engine.commit_with_state_based_plan(
            meta,
            crate::state::RulesSource::Rule(RULE),
            plan,
            engine.priority_starter(),
        ),
        Err(error) => super::command::faulted(error),
    }
}

fn resolution(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Result<super::command::BoundaryPlan, EngineFault> {
    let query = engine.rules_query();
    let mut plan = super::command::BoundaryPlan::default();
    plan.before
        .push(super::resolve::start_resolving(engine, object));
    // "If a player would planeswalk as a result of rolling the planar die,
    // chaos ensues instead" (rule 614.1a).
    let chaos = holds(query, crate::state::PLANESWALK_BY_DIE_IS_CHAOS);
    let mut requests = Vec::new();
    // A die only planeswalks or makes chaos ensue: neither edits a deck.
    let act = if chaos {
        super::variant_deck::PlanarAct::Chaos
    } else {
        super::variant_deck::PlanarAct::Planeswalk
    };
    super::variant_deck::planar_action(
        query,
        player,
        act,
        &crate::state::ObjectReference::Live(object),
        (&mut plan.before, &mut requests),
        &mut Vec::new(),
    )?;
    if !requests.is_empty() {
        plan.zone_change_batches.push(requests);
    }
    plan.after.push(MagicEventKind::InherentAbilityRemoved {
        object: Box::new(
            query
                .object(object)
                .ok_or(EngineFault::StackObject)?
                .clone(),
        ),
    });
    plan.after
        .push(super::resolve::stop_resolving(engine, object));
    Ok(plan)
}
