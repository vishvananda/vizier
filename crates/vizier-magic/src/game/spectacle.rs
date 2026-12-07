//! CR 702.137: actual life loss unlocks an optional alternative cost this turn.
use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightSubject};
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    DesignationKindId, DesignationOccurrenceId, DesignationState, Duration, MagicEventKind,
    MagicState, ModeId, RuleTag, RulesSource, StackChoices, TurnIdRef, TypedValue, ZoneKind,
};
use vizier_content_magic::CostExprId;
use vizier_core::{ObjectId, PlayerId};

pub(super) const RULE: RuleTag = RuleTag(702_137);
pub(super) const ENTITLEMENT: DesignationKindId = DesignationKindId(28);
pub(super) const CAST_OPTIONS: [ModeId; 2] = [ModeId(1), ModeId(2)];

pub(super) fn cost(engine: &MagicEngine, object: ObjectId) -> Option<CostExprId> {
    engine
        .pack
        .default_face(engine.card_definition(object)?)?
        .spectacle_cost
}

pub(super) fn can_elect(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    cost(engine, object).is_some()
        && (engine.object_in_player_region(object, ZoneKind::Hand, player)
            || (super::exile_play_permission::allows(engine, player, object)
                && !super::foretell::can_cast(engine, object, player)
                && !super::plot::can_cast(engine, player, object)))
        && super::delayed_free_cast::cast_context(engine, object, player).is_none()
        && super::cascade::cast_context(engine, object, player).is_none()
        && engine
            .state
            .active_instance()
            .players
            .iter()
            .any(|(opponent, state)| {
                engine
                    .rules_query()
                    .players_are_opponents(player, *opponent)
                    && state.designations.iter().any(|d| {
                        d.kind == ENTITLEMENT
                            && d.value == TypedValue::Bool(true)
                            && d.duration
                                == Duration::UntilEndOfTurn(TurnIdRef {
                                    game: engine.state.active_game_id(),
                                    flow: engine.active_flow_id(),
                                    turn: engine.active_flow().turn.turn,
                                })
                    })
            })
}

pub(super) fn mode_contract(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<(u32, u32, Vec<ModeId>)> {
    let InFlightSubject::Cast(object) = cursor.subject else {
        return None;
    };
    can_elect(engine, object, cursor.decision_player).then(|| (1, 1, CAST_OPTIONS.to_vec()))
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    if engine.priority_holder() != Some(meta.player) {
        return rejected(CommandRejection::NoPriority);
    }
    let cursor = match InFlightAction::for_subject_modes(
        &engine.state,
        meta,
        InFlightSubject::Cast(object),
        1,
        1,
        CAST_OPTIONS.to_vec(),
    ) {
        Ok(cursor) => cursor,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(cursor);
    engine.pending_mode_decision().map_or_else(
        || faulted(EngineFault::DecisionRouting),
        MagicOutcome::SuspendedModes,
    )
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    modes: &[ModeId],
) -> MagicOutcome {
    engine.resume_cast_choices(
        meta,
        object,
        StackChoices {
            spectacle: if modes == [ModeId(2)] {
                crate::state::SpectacleCost::Paid
            } else {
                crate::state::SpectacleCost::Unpaid
            },
            ..Default::default()
        },
    )
}

/// Snapshot life only at event kinds that can change it. Damage may cause
/// counters instead of life loss; eligibility follows the committed delta.
pub(super) fn life_totals(
    state: &MagicState,
    event: &MagicEventKind,
) -> Vec<(PlayerId, crate::state::GameInt)> {
    if !matches!(
        event,
        MagicEventKind::LifeChanged { .. } | MagicEventKind::DamageDealt(_)
    ) {
        return Vec::new();
    }
    state
        .active_instance()
        .players
        .iter()
        .map(|(player, state)| (*player, state.life))
        .collect()
}

/// A committed loss keeps its turn even if a later event restores the life.
#[derive(Clone, Copy)]
pub(in crate::game) struct LifeLoss {
    player: PlayerId,
    turn: TurnIdRef,
}

pub(super) fn record_losses(
    state: &MagicState,
    before: &[(PlayerId, crate::state::GameInt)],
    deferred: &mut Option<Vec<LifeLoss>>,
) -> Vec<MagicEventKind> {
    let Some(turn) = current_turn(state) else {
        return Vec::new();
    };
    let losses = before.iter().filter_map(|(player, life)| {
        state
            .active_instance()
            .players
            .get(player)
            .is_some_and(|state| state.life < *life)
            .then_some(LifeLoss {
                player: *player,
                turn,
            })
    });
    if let Some(pending) = deferred {
        pending.extend(losses);
        Vec::new()
    } else {
        losses.filter_map(|loss| grant(state, loss)).collect()
    }
}

fn current_turn(state: &MagicState) -> Option<TurnIdRef> {
    Some(TurnIdRef {
        game: state.active_game_id(),
        flow: state.active_flow_address().flow,
        turn: state.active_flow_context().ok()?.flow().turn.turn,
    })
}

pub(super) fn grant(state: &MagicState, loss: LifeLoss) -> Option<MagicEventKind> {
    // Turn cleanup may already have consumed a loss in a completed scope.
    if current_turn(state)? != loss.turn {
        return None;
    }
    let player = loss.player;
    let before = state
        .active_instance()
        .players
        .get(&player)?
        .designations
        .clone();
    let duration = Duration::UntilEndOfTurn(loss.turn);
    if before
        .iter()
        .any(|d| d.kind == ENTITLEMENT && d.duration == duration)
    {
        return None;
    }
    let mut id = DesignationOccurrenceId(state.next_transaction.0);
    while before.iter().any(|designation| designation.id == id) {
        id.0 = id.0.wrapping_add(1);
    }
    let mut after = before.clone();
    after.push(DesignationState {
        id,
        kind: ENTITLEMENT,
        slot: 0,
        value: TypedValue::Bool(true),
        source: RulesSource::Rule(RULE),
        created_at: state.next_timestamp,
        duration,
    });
    Some(MagicEventKind::PlayerDesignationsChanged {
        game: state.active_game_id(),
        player,
        before,
        after,
    })
}

/// Read only the typed election retained by the current casting continuation.
pub(super) fn selected(engine: &MagicEngine, object: ObjectId) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        cursor.subject == InFlightSubject::Cast(object)
            && match &cursor.stage {
                super::in_flight::InFlightStage::Payment(choices)
                | super::in_flight::InFlightStage::Variables { choices, .. }
                | super::in_flight::InFlightStage::Targets { choices, .. } => {
                    choices.spectacle == crate::state::SpectacleCost::Paid
                }
                _ => cursor.cast_choices.spectacle == crate::state::SpectacleCost::Paid,
            }
    })
}

pub(super) fn variable_cost(engine: &MagicEngine, object: ObjectId) -> bool {
    cost(engine, object)
        .and_then(|cost| engine.pack.catalog().cost(cost))
        .is_some_and(|cost| {
            cost.symbols
                .contains(&vizier_content_magic::ManaSymbol::Variable)
        })
}

pub(super) fn minimum_choices(engine: &MagicEngine, object: ObjectId) -> StackChoices {
    let mut choices = StackChoices {
        spectacle: crate::state::SpectacleCost::Paid,
        ..Default::default()
    };
    if variable_cost(engine, object) {
        choices
            .variables
            .insert(crate::state::VariableId(0), crate::state::GameInt::ZERO);
    }
    choices
}

pub(super) fn payment_options(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> Option<Vec<crate::cardpack::CostPaymentOption>> {
    can_elect(engine, object, engine.owner(object)?).then_some(())?;
    engine
        .pack
        .locked_cost_payment_options(cost(engine, object)?, &choices.variables)
}

pub(super) fn offer_options(
    engine: &MagicEngine,
    subject: InFlightSubject,
    object: ObjectId,
    player: PlayerId,
) -> Vec<(
    Vec<crate::state::ManaRequirement>,
    super::cost_increase::AppliedStaticCostModifiers,
    u32,
)> {
    if !matches!(subject, InFlightSubject::Cast(_)) || !can_elect(engine, object, player) {
        return Vec::new();
    }
    engine
        .spell_payment_options_with_static_modifiers(subject, &minimum_choices(engine, object))
        .unwrap_or_default()
}

pub(super) fn elected(engine: &MagicEngine, object: ObjectId, choices: &StackChoices) -> bool {
    choices.spectacle == crate::state::SpectacleCost::Paid || selected(engine, object)
}

#[cfg(test)]
#[path = "spectacle_tests.rs"]
pub(crate) mod tests;
