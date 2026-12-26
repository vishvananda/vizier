//! CR 725: a unique player designation and its source-less triggered abilities.
use super::query::RulesQuery;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CommittedEvent, DesignationState, Duration, InherentAbilityKind, InherentAbilityState,
    MONARCH_DESIGNATION, MagicEventKind, MagicState, PendingTrigger, PendingTriggerOrigin, RuleTag,
    RulesSource, TriggerPlacement, TypedValue,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_engine::exclusive_designation::ExclusiveDesignation;

pub(super) const RULE: RuleTag = RuleTag(725);

pub(super) fn holder(query: RulesQuery<'_>) -> Option<PlayerId> {
    query.active_game().players.iter().find_map(|(id, player)| {
        player
            .designations
            .iter()
            .any(|record| {
                record.kind == MONARCH_DESIGNATION && record.value == TypedValue::Bool(true)
            })
            .then_some(*id)
    })
}

struct Grant<'a>(RulesQuery<'a>);
impl ExclusiveDesignation for Grant<'_> {
    type Recipient = PlayerId;
    type Record = DesignationState;
    type Error = EngineFault;
    fn recipients(&self) -> Vec<PlayerId> {
        self.0.active_game().players.keys().copied().collect()
    }
    fn eligible(&self, player: PlayerId) -> bool {
        self.0.player_is_playing(player)
    }
    fn records(&self, player: PlayerId) -> Vec<DesignationState> {
        self.0
            .player(player)
            .map_or_else(Vec::new, |player| player.designations.clone())
    }
    fn is_designation(&self, record: &DesignationState) -> bool {
        record.kind == MONARCH_DESIGNATION
    }
    fn new_record(&self, player: PlayerId) -> Result<DesignationState, EngineFault> {
        Ok(DesignationState {
            id: self.0.free_designation(&self.records(player)),
            kind: MONARCH_DESIGNATION,
            slot: 0,
            value: TypedValue::Bool(true),
            source: RulesSource::Rule(RULE),
            created_at: self.0.next_timestamp(),
            duration: Duration::Permanent,
        })
    }
}

pub(super) fn acquire(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    Ok(
        vizier_engine::exclusive_designation::transfer(&Grant(query), player)?
            .into_iter()
            .map(|change| MagicEventKind::PlayerDesignationsChanged {
                game: query.address().game,
                player: change.recipient,
                before: change.before,
                after: change.after,
            })
            .collect(),
    )
}

/// Observe committed positive combat damage and actual end-step starts. Card
/// departure and later title transfers do not erase a trigger already raised.
pub(super) fn after_event(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    event: &CommittedEvent,
    prior: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if !matches!(
        event.kind,
        MagicEventKind::TurnChanged { .. }
            | MagicEventKind::DamageDealt(_)
            | MagicEventKind::ParticipationChanged { .. }
    ) {
        return Ok(Vec::new());
    }
    if state.instances.len() == 1
        && state
            .active_instance()
            .players
            .values()
            .all(|player| player.designations.is_empty())
    {
        return Ok(Vec::new());
    }
    let mut address = state.active_flow_address();
    let mut changes = Vec::new();
    let mut next = prior
        .iter()
        .filter_map(|event| match event {
            MagicEventKind::PendingTriggersChanged { after, .. } => {
                after.back().map(|trigger| trigger.id.0 + 1)
            }
            _ => None,
        })
        .max()
        .unwrap_or(state.next_trigger.0)
        .max(state.next_trigger.0);
    loop {
        let query = RulesQuery::for_flow(state, address, pack, rules)
            .map_err(|_| EngineFault::InvalidInFlightCursor)?;
        if let Some(monarch) = holder(query) {
            let mut kinds = Vec::new();
            match &event.kind {
                MagicEventKind::TurnChanged {
                    game,
                    flow,
                    before,
                    after,
                } if *game == address.game && *flow == address.flow => {
                    let transition = super::boundary::BoundaryTransition::between(before, after);
                    if transition.started_step().is_some_and(|boundary| {
                        boundary.part
                            == crate::state::ScheduledPart::Step(crate::state::StepKind::End)
                            && boundary.active_player == Some(monarch)
                    }) {
                        kinds.push((InherentAbilityKind::MonarchDraw, Vec::new()));
                    }
                }
                MagicEventKind::DamageDealt(damage) => {
                    for assignment in damage
                        .assignments
                        .iter()
                        .filter(|assignment| assignment.combat)
                    {
                        if !assignment.recipients.iter().any(|recipient| matches!(recipient, crate::state::DamageRecipient::Player { game, player, amount } if *game == address.game && *player == monarch && *amount > crate::state::GameInt::ZERO)) { continue; }
                        let current = match &assignment.source {
                            crate::state::ObjectReference::Live(id) => query
                                .current_characteristics(*id)
                                .map_err(|_| EngineFault::Characteristics)?,
                            crate::state::ObjectReference::LastKnown(id) => query
                                .last_known(*id)
                                .ok_or(EngineFault::Characteristics)?
                                .characteristics
                                .clone(),
                        };
                        let creature =
                            pack.permanent_type_id(vizier_content_magic::PermanentType::Creature);
                        if creature.is_some_and(|creature| {
                            current.type_line.card_types.contains(&creature)
                        }) && current.controller.is_some()
                        {
                            kinds.push((
                                InherentAbilityKind::MonarchTransfer,
                                vec![TypedValue::Object(assignment.source.clone())],
                            ));
                        }
                    }
                }
                MagicEventKind::ParticipationChanged { game, player, .. }
                    if *game == address.game
                        && *player == monarch
                        && !query.player_is_playing(monarch)
                        && matches!(
                            query.active_game().status,
                            crate::state::GameInstanceStatus::Running
                        ) =>
                {
                    let active = query.active_flow().turn.player.id();
                    let ring = &query.active_game().player_ring;
                    let position = ring
                        .iter()
                        .position(|id| *id == monarch)
                        .ok_or(EngineFault::TriggerPlayer)?;
                    let successor =
                        query
                            .player_is_playing(active)
                            .then_some(active)
                            .or_else(|| {
                                (1..=ring.len())
                                    .map(|offset| ring[(position + offset) % ring.len()])
                                    .find(|id| query.player_is_playing(*id))
                            });
                    if let Some(player) = successor {
                        changes.extend(acquire(query, player)?);
                    }
                }
                _ => {}
            }
            if !kinds.is_empty() && crate::state::player_is_playing(state, address.game, monarch) {
                let before = prior
                    .iter()
                    .rev()
                    .find_map(|event| match event {
                        MagicEventKind::PendingTriggersChanged {
                            game, flow, after, ..
                        } if *game == address.game && *flow == address.flow => Some(after.clone()),
                        _ => None,
                    })
                    .unwrap_or_else(|| query.active_flow().pending_triggers.clone());
                let mut after = before.clone();
                for (kind, captured) in kinds {
                    after.push_back(PendingTrigger {
                        id: crate::state::TriggerId(next),
                        origin: PendingTriggerOrigin::Inherent(kind),
                        placement: TriggerPlacement::Waiting,
                        controller: monarch,
                        caused_by: event.sequence,
                        captured,
                    });
                    next = next.checked_add(1).ok_or(EngineFault::Arena)?;
                }
                changes.push(MagicEventKind::PendingTriggersChanged {
                    game: address.game,
                    flow: address.flow,
                    before,
                    after,
                });
            }
        }
        let Some(parent) = &query.active_game().parent else {
            break;
        };
        address = crate::state::FlowAddress {
            game: parent.game,
            flow: parent.flow,
        };
    }
    Ok(changes)
}

pub(super) fn evaluate_action(
    inputs: &[vizier_rules::Register],
    registers: &crate::state::EvaluationRegisterFile,
    effects: &mut Vec<super::evaluator::ProgramEffect>,
) -> Result<(), super::evaluator::EvaluationError> {
    let [player] = inputs else {
        return Err(super::evaluator::EvaluationError::UnsupportedAction(
            vizier_rules::ActionKind::BecomeMonarch,
        ));
    };
    effects.push(super::evaluator::ProgramEffect::CoreAction(
        super::evaluator::CoreActionEffect::BecomeMonarch {
            player: super::evaluator::player_value(registers, player.index)?,
        },
    ));
    Ok(())
}

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &InherentAbilityState,
) -> MagicOutcome {
    let mut plan = super::command::BoundaryPlan::default();
    plan.before
        .push(super::resolve::start_resolving(engine, object));
    match ability.kind {
        InherentAbilityKind::MonarchDraw => match draw_instruction(engine, ability.controller) {
            Ok(draw) => plan.draws.push(draw),
            Err(error) => return super::command::faulted(error),
        },
        InherentAbilityKind::MonarchTransfer => {
            let Some(subject) = &ability.subject else {
                return super::command::faulted(EngineFault::TriggerPlayer);
            };
            if let Some(player) =
                super::trigger_reference::reference_controller(engine.rules_query(), subject)
            {
                match acquire(engine.rules_query(), player) {
                    Ok(events) => plan.before.extend(events),
                    Err(error) => return super::command::faulted(error),
                }
            }
        }
        InherentAbilityKind::IncreaseSpeed
        | InherentAbilityKind::TakeInitiative(_)
        | InherentAbilityKind::VentureIntoUndercity
        | InherentAbilityKind::Radiation
        | InherentAbilityKind::Planeswalking => {
            return super::command::faulted(EngineFault::ProgramEvaluation);
        }
    }
    let Some(stacked) = engine.rules_query().object(object) else {
        return super::command::faulted(EngineFault::StackObject);
    };
    plan.after.push(MagicEventKind::InherentAbilityRemoved {
        object: Box::new(stacked.clone()),
    });
    plan.after
        .push(super::resolve::stop_resolving(engine, object));
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Rule(RULE),
        plan,
        engine.priority_starter(),
    )
}

fn draw_instruction(
    engine: &MagicEngine,
    player: PlayerId,
) -> Result<crate::state::DrawInstruction, EngineFault> {
    let program = vizier_content_magic::monarch_program::draw();
    let report = engine
        .pack
        .ruleset()
        .verify(&program)
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    let effects = super::evaluator::evaluate_verified(
        &engine.rules_query(),
        engine.pack.ruleset(),
        &program,
        report,
        vec![super::evaluator::RuntimeValue::Player(player)],
    )
    .map_err(|_| EngineFault::ProgramEvaluation)?;
    let [
        super::evaluator::ProgramEffect::Proposal(crate::state::EvaluatedProposal::Draw {
            player,
            count,
        }),
    ] = effects.as_slice()
    else {
        return Err(EngineFault::ProgramEvaluation);
    };
    Ok(crate::state::DrawInstruction {
        player: *player,
        count: *count,
        observation: None,
    })
}
