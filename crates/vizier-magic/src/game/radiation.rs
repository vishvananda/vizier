//! Rad counters (CR 122.1i and 728). A rad counter gives its player no
//! ability. The game has one inherent triggered ability with no source, which
//! the active player controls (CR 728.1). The trigger reads one player's
//! counter, and the resolution reads that many cards of one library.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::boundary::{BoundaryEdge, BoundaryTransition};
use super::query::RulesQuery;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, source_counter::kind_id};
use crate::CardPack;
use crate::state::{
    CharacteristicRules, CommittedEvent, FlowAddress, GameInstanceStatus, GameInt,
    InherentAbilityKind, InherentAbilityState, MagicEventKind, MagicState, PendingTrigger,
    PendingTriggerOrigin, PhaseKind, RuleTag, RulesSource, ScheduledPart, TriggerPlacement,
    ZoneKind,
};
use vizier_content_magic::CounterKind;
use vizier_content_magic::StaticRestriction;
use vizier_core::{ObjectId, PlayerId};

pub(super) const RULE: RuleTag = RuleTag(728_001);

pub(super) const RULES_TEXT: &str = "At the beginning of each player's precombat main phase, if that player has one or more rad counters, that player mills a number of cards equal to the number of rad counters they have. For each nonland card milled this way, that player loses 1 life and removes one rad counter from themselves.";

fn count(query: RulesQuery<'_>, player: PlayerId) -> GameInt {
    query
        .player(player)
        .and_then(|player| player.counters.get(&kind_id(CounterKind::Rad)))
        .copied()
        .unwrap_or(GameInt::ZERO)
}

/// Queue the inherent ability when a precombat main phase begins and the
/// active player has a rad counter.
pub(super) fn after_event(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    event: &CommittedEvent,
    prior: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let MagicEventKind::TurnChanged {
        game,
        flow,
        before,
        after,
    } = &event.kind
    else {
        return Ok(Vec::new());
    };
    let rad = kind_id(CounterKind::Rad);
    let Some(instance) = state.instances.get(*game) else {
        return Ok(Vec::new());
    };
    if !matches!(instance.status, GameInstanceStatus::Running)
        || !instance.players.values().any(|player| {
            player
                .counters
                .get(&rad)
                .is_some_and(|count| *count > GameInt::ZERO)
        })
    {
        return Ok(Vec::new());
    }
    let Some(player) = BoundaryTransition::between(before, after)
        .occurrences
        .iter()
        .find(|boundary| {
            boundary.edge == BoundaryEdge::Start
                && boundary.part == ScheduledPart::Phase(PhaseKind::PrecombatMain)
        })
        .and_then(|boundary| boundary.active_player)
    else {
        return Ok(Vec::new());
    };
    let address = FlowAddress {
        game: *game,
        flow: *flow,
    };
    let query = RulesQuery::for_flow(state, address, pack, rules)
        .map_err(|_| EngineFault::InvalidInFlightCursor)?;
    if !matches!(query.active_game().status, GameInstanceStatus::Running)
        || !crate::state::player_is_playing(state, address.game, player)
        || count(query, player) <= GameInt::ZERO
    {
        return Ok(Vec::new());
    }
    let next = prior
        .iter()
        .filter_map(|event| {
            let MagicEventKind::PendingTriggersChanged { after, .. } = event else {
                return None;
            };
            after.back().map(|trigger| trigger.id.0 + 1)
        })
        .max()
        .unwrap_or(state.next_trigger.0)
        .max(state.next_trigger.0);
    let before = prior
        .iter()
        .rev()
        .find_map(|event| {
            let MagicEventKind::PendingTriggersChanged {
                game, flow, after, ..
            } = event
            else {
                return None;
            };
            (*game == address.game && *flow == address.flow).then(|| after.clone())
        })
        .unwrap_or_else(|| query.active_flow().pending_triggers.clone());
    let mut after = before.clone();
    after.push_back(PendingTrigger {
        id: crate::state::TriggerId(next),
        origin: PendingTriggerOrigin::Inherent(InherentAbilityKind::Radiation),
        placement: TriggerPlacement::Waiting,
        controller: player,
        caused_by: event.sequence,
        captured: Vec::new(),
    });
    Ok(vec![MagicEventKind::PendingTriggersChanged {
        game: address.game,
        flow: address.flow,
        before,
        after,
    }])
}

/// Mill, then lose 1 life and remove one rad counter for each nonland card
/// milled. A rule of the player can turn the loss into a gain. The player is
/// the controller, who was the active player when the ability triggered.
pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &InherentAbilityState,
) -> MagicOutcome {
    match resolution(engine, object, ability.controller) {
        Ok(plan) => engine.commit_with_state_based_plan(
            meta,
            RulesSource::Rule(RULE),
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
    let counters = count(query, player);
    let library = query.objects_in(query.location(ZoneKind::Library, Some(player)));
    let amount = usize::try_from(counters.get()).unwrap_or(0);
    let amount = crate::game::counted_replacement::milled_cards(query, player, amount)?;
    let land = query.pack.catalog().registries.card_types.id_for("Land");
    let mut nonland = 0_i64;
    let mut mill = Vec::new();
    for &card in library.iter().rev().take(amount) {
        let characteristics = query
            .current_characteristics_shared(card)
            .map_err(|_| EngineFault::Characteristics)?;
        if land.is_none_or(|land| !characteristics.type_line.card_types.contains(&land)) {
            nonland += 1;
        }
        mill.push(super::zone_move::mill_request(
            card,
            query.active_game().id,
            query.location(ZoneKind::Graveyard, Some(player)),
        ));
    }
    if !mill.is_empty() {
        plan.zone_change_batches.push(mill);
    }
    if nonland > 0 {
        let gains = super::loss::has_restriction(
            query,
            player,
            &StaticRestriction::ControllerGainsLifeFromRadiation,
        )?;
        let change = if gains { nonland } else { -nonland };
        plan.after
            .extend(super::effect_creation::life_change_mutation(
                query, player, change,
            )?);
        // A replaced mill can mill more nonland cards than the player has
        // counters to remove.
        let after = counters
            .checked_sub(GameInt::new(nonland).min(counters))
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        plan.after.push(MagicEventKind::PlayerCounterChanged {
            game: query.address().game,
            player,
            kind: kind_id(CounterKind::Rad),
            before: counters,
            after,
        });
    }
    let stacked = query.object(object).ok_or(EngineFault::StackObject)?;
    plan.after.push(MagicEventKind::InherentAbilityRemoved {
        object: Box::new(stacked.clone()),
    });
    plan.after
        .push(super::resolve::stop_resolving(engine, object));
    Ok(plan)
}
