//! CR 702.173: damage establishes a player entitlement, not a live-source query.
use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightSubject};
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CharacteristicQuery, CharacteristicRules, DamageRecipient, DesignationKindId, DesignationState,
    Duration, MagicEventKind, MagicState, ModeId, ObjectReference, RuleTag, RulesSource,
    StackChoices, TurnIdRef, TypedValue,
};
use vizier_content_magic::CostExprId;
use vizier_core::{ObjectId, PlayerId};

pub(super) const RULE: RuleTag = RuleTag(702_173);
pub(super) const ENTITLEMENT: DesignationKindId = DesignationKindId(27);
pub(super) const CAST_OPTIONS: [ModeId; 2] = [ModeId(1), ModeId(2)];

pub(super) fn cost(engine: &MagicEngine, object: ObjectId) -> Option<CostExprId> {
    engine
        .pack
        .default_face(engine.card_definition(object)?)?
        .freerunning_cost
}

fn has_parts(engine: &MagicEngine, object: ObjectId) -> bool {
    engine
        .card_definition(object)
        .and_then(|card| engine.pack.default_face(card))
        .is_some_and(|face| !face.freerunning_additional_costs.is_empty())
}

pub(super) fn can_elect(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    cost(engine, object).is_some()
        && engine.may_cast_at_an_alternative_cost(player, object)
        && super::delayed_free_cast::cast_context(engine, object, player).is_none()
        && super::cascade::cast_context(engine, object, player).is_none()
        && entitled(engine, player)
}

pub(super) fn entitled(engine: &MagicEngine, player: PlayerId) -> bool {
    engine
            .state
            .active_instance()
            .players
            .get(&player)
            .is_some_and(|state| {
                state.designations.iter().any(|d| {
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
        && (!has_parts(engine, object)
            || engine.additional_costs_have_completion(
                player,
                InFlightSubject::Cast(object),
                &minimum_choices(engine, object),
            ))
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
            freerunning: if modes == [ModeId(2)] {
                crate::state::FreerunningCost::Paid
            } else {
                crate::state::FreerunningCost::Unpaid
            },
            ..Default::default()
        },
    )
}

/// Capture the damage-time controller and type before any damage-trigger resolution.
/// The entitlement survives source departure, type changes and changes of control.
pub(super) fn after_damage(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
    damage: &crate::state::DamageEvent,
    checked: bool,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let assassin = pack.catalog().registries.subtypes.id_for("Assassin");
    let mut query = CharacteristicQuery::cached(state, pack.catalog(), rules, checked);
    let mut players = std::collections::BTreeSet::new();
    for assignment in &damage.assignments {
        if !assignment.combat || !assignment.recipients.iter().any(|recipient| matches!(recipient, DamageRecipient::Player { game, amount, .. } if *game == state.active_game_id() && *amount > crate::state::GameInt::ZERO)) { continue; }
        let ObjectReference::Live(source) = assignment.source else {
            continue;
        };
        let commander = state
            .active_object(source)
            .is_some_and(|object| crate::state::commander::is_commander(state, object));
        let source = query
            .derive(source)
            .map_err(|_| EngineFault::Characteristics)?;
        if (commander || assassin.is_some_and(|id| source.type_line.subtypes.contains(&id)))
            && let Some(controller) = source.controller
        {
            players.insert(controller);
        }
    }
    Ok(players
        .into_iter()
        .filter_map(|player| grant(state, player))
        .collect())
}

fn grant(state: &MagicState, player: PlayerId) -> Option<MagicEventKind> {
    let before = state
        .active_instance()
        .players
        .get(&player)?
        .designations
        .clone();
    let duration = Duration::UntilEndOfTurn(TurnIdRef {
        game: state.active_game_id(),
        flow: state.active_flow_address().flow,
        turn: state.active_flow_context().ok()?.flow().turn.turn,
    });
    if before
        .iter()
        .any(|d| d.kind == ENTITLEMENT && d.duration == duration)
    {
        return None;
    }
    let mut after = before.clone();
    after.push(DesignationState {
        id: state.free_designation(&before),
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
                    choices.freerunning == crate::state::FreerunningCost::Paid
                }
                _ => cursor.cast_choices.freerunning == crate::state::FreerunningCost::Paid,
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
        freerunning: crate::state::FreerunningCost::Paid,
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
    choices.freerunning == crate::state::FreerunningCost::Paid || selected(engine, object)
}
