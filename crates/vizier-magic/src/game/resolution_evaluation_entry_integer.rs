//! Resume the existing typed as-enters integer rule for effect-driven entries.
use super::Step;
use crate::game::command::InitialPlan;
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{EngineFault, MagicEngine, MagicOutcome, PendingVariable};
use crate::state::{
    CauseRef, ConditionalZoneMoveFollowup, ConditionalZoneMovePlan, EntryIntegerInstruction,
    EvaluationRequest, GameInt, ProgramEvaluation, ResolutionMutation, StackChoices, VariableId,
};
use vizier_core::{ObjectId, PlayerId};

#[path = "resolution_evaluation_entry_operand.rs"]
pub(in crate::game) mod operand;
use operand::{EntryOperand, EntryOperandRef};
#[path = "resolution_evaluation_entry_defender.rs"]
mod defender;
#[path = "resolution_evaluation_entry_values.rs"]
mod values;
pub(in crate::game) use values::{
    declarations as value_declarations, finish as finish_values,
    prepared_stage as prepared_value_stage,
};
#[path = "resolution_evaluation_entry_meld.rs"]
mod meld_operand;
pub(in crate::game) use defender::{
    domain as attack_domain, resume_selection as resume_defender_selection,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) struct Choice {
    object: ObjectId,
    pub(in crate::game) player: PlayerId,
    declaration: vizier_content_magic::StoredIntegerChoice,
    pays_life: bool,
    riot_instances: u32,
    abilities: Vec<vizier_content_magic::AbilityDefId>,
}

impl Choice {
    fn riot_instances(&self) -> Option<u32> {
        (self.riot_instances > 0).then_some(self.riot_instances)
    }
}

// Detection and answer application visit the same battlefield-entry proposals.
macro_rules! visit_entries {
    ($mutations:expr, $visitor:expr, $operand:ident) => {{
        for mutation in $mutations {
            match mutation {
                ResolutionMutation::ConditionalZoneMove(
                    plan @ ConditionalZoneMovePlan::Meld { .. },
                ) => ($visitor)($operand::Meld(plan))?,
                ResolutionMutation::ZoneChanges(requests) => {
                    for request in requests {
                        ($visitor)($operand::Move(request))?;
                    }
                }
                ResolutionMutation::ConditionalZoneMove(
                    ConditionalZoneMovePlan::AuraReanimation { request, .. },
                ) => {
                    if let Some(request) = request {
                        ($visitor)($operand::Move(request))?;
                    }
                }
                ResolutionMutation::ConditionalZoneMove(
                    ConditionalZoneMovePlan::AttachOnEntry { request, .. },
                ) => ($visitor)($operand::Move(request))?,
                ResolutionMutation::ConditionalZoneMove(
                    ConditionalZoneMovePlan::BatchWithControlLoss { requests, .. },
                ) => {
                    for request in requests {
                        ($visitor)($operand::Move(request))?;
                    }
                }
                ResolutionMutation::ConditionalZoneMove(ConditionalZoneMovePlan::Single {
                    request,
                    then,
                }) => {
                    ($visitor)($operand::Move(request))?;
                    for followup in then {
                        if let ConditionalZoneMoveFollowup::ZoneChanges(requests) = followup {
                            for request in requests {
                                ($visitor)($operand::Move(request))?;
                            }
                        }
                    }
                }
                ResolutionMutation::ConditionalZoneMove(
                    ConditionalZoneMovePlan::BatchWithDraws { requests },
                ) => {
                    for (request, _) in requests {
                        ($visitor)($operand::Move(request))?;
                    }
                }
                ResolutionMutation::ConditionalZoneMove(
                    ConditionalZoneMovePlan::NoteLinkedExilePayment { exile, .. },
                ) => {
                    if let Some((request, _)) = exile {
                        ($visitor)($operand::Move(request))?;
                    }
                }
                ResolutionMutation::Events(events) => {
                    for event in events {
                        if let crate::state::MagicEventKind::ObjectCreated { object, .. } = event {
                            ($visitor)($operand::Created(object))?;
                        }
                    }
                }
                ResolutionMutation::EnterAttacking { .. }
                | ResolutionMutation::ConditionalZoneMove(
                    ConditionalZoneMovePlan::ConsultLibrary { .. },
                )
                | ResolutionMutation::Library(_)
                | ResolutionMutation::Reveal(_)
                | ResolutionMutation::MiracleReveal(_)
                | ResolutionMutation::Draw(_)
                | ResolutionMutation::RandomDiscard(_)
                | ResolutionMutation::ReleaseLinkedExiles { .. }
                | ResolutionMutation::ApplyMovedObjectEffects { .. }
                | ResolutionMutation::CaptureTurnStart(_)
                | ResolutionMutation::ReturnTransformed { .. }
                | ResolutionMutation::CompleteOpeningRound => {}
            }
        }
        Ok(())
    }};
}

pub(super) fn visit(
    mutations: &mut [ResolutionMutation],
    visitor: &mut impl FnMut(EntryOperand<'_>) -> Result<(), EngineFault>,
) -> Result<(), EngineFault> {
    visit_entries!(mutations, visitor, EntryOperand)
}

pub(super) fn inspect(
    mutations: &[ResolutionMutation],
    visitor: &mut impl FnMut(EntryOperandRef<'_>) -> Result<(), EngineFault>,
) -> Result<(), EngineFault> {
    visit_entries!(mutations, visitor, EntryOperandRef)
}

pub(in crate::game) fn next(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
) -> Result<Option<Choice>, EngineFault> {
    if values::choice(view, request).is_some() {
        return Ok(None);
    }
    let mut result = None;
    inspect(&request.mutations, &mut |operand| {
        if result.is_none() && !request.answered.contains(&operand.object()) {
            let Some(mut choice) = operand.choice(view)? else {
                return Ok(());
            };
            if choice.pays_life {
                let reserved = paid_life(view, request)?
                    .remove(&choice.player)
                    .unwrap_or(GameInt::ZERO);
                let remaining = view
                    .player(choice.player)
                    .ok_or(EngineFault::TriggerPlayer)?
                    .life
                    .get()
                    .saturating_sub(reserved.get())
                    .max(0);
                choice.declaration.maximum = choice.declaration.maximum.min(remaining);
            }
            result = Some(choice);
        }
        Ok(())
    })?;
    Ok(result)
}

pub(super) fn freeze_initial(
    view: &MagicEngine,
    initial: InitialPlan,
    complete: bool,
) -> Result<Result<InitialPlan, EntryIntegerInstruction>, EngineFault> {
    let InitialPlan {
        mutations,
        mana_activations,
    } = initial;
    let request = EntryIntegerInstruction {
        match_id: view.state.header.match_id,
        complete,
        mutations,
        answered: Vec::new(),
        defenders: Vec::new(),
        values: Vec::new(),
    };
    if next(view, &request)?.is_none()
        && defender::next(view, &request, None).is_none()
        && values::choice(view, &request).is_none()
    {
        return Ok(Ok(InitialPlan {
            mutations: request.mutations,
            mana_activations,
        }));
    }
    Ok(Err(without_prefix(request, &mana_activations)?))
}

pub(in crate::game) fn staged_request(
    view: &MagicEngine,
    initial: InitialPlan,
    complete: bool,
) -> Result<EntryIntegerInstruction, EngineFault> {
    without_prefix(
        EntryIntegerInstruction {
            match_id: view.state.header.match_id,
            complete,
            mutations: initial.mutations,
            answered: Vec::new(),
            defenders: Vec::new(),
            values: Vec::new(),
        },
        &initial.mana_activations,
    )
}

fn without_prefix(
    mut request: EntryIntegerInstruction,
    mana_activations: &[crate::game::command::ManaActivationObservation],
) -> Result<EntryIntegerInstruction, EngineFault> {
    // The pause commits the resolving marker before asking for the entry value.
    // Keep the evaluated effect mutations, without committing that marker twice.
    for mutation in &mut request.mutations {
        if let ResolutionMutation::Events(events) = mutation {
            events.retain(|event| {
                !matches!(
                    event,
                    crate::state::MagicEventKind::StackResolvingChanged {
                        before: None,
                        after: Some(_),
                        ..
                    }
                )
            });
        }
    }
    request.mutations.retain(
        |mutation| !matches!(mutation, ResolutionMutation::Events(events) if events.is_empty()),
    );
    if !mana_activations.is_empty() {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    Ok(request)
}

pub(in crate::game) fn pending(view: &MagicEngine) -> bool {
    view.in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .is_some_and(|evaluation| {
            matches!(
                evaluation.requests.front(),
                Some(EvaluationRequest::EntryInteger(_))
            )
        })
}

pub(in crate::game) fn variable(
    view: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<PendingVariable, EngineFault> {
    let Some(EvaluationRequest::EntryInteger(request)) = cursor
        .evaluation
        .as_ref()
        .and_then(|evaluation| evaluation.requests.front())
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let choice = next(view, request)?.ok_or(EngineFault::InvalidInFlightCursor)?;
    if choice.player != cursor.decision_player {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(bounds(&choice))
}

fn paid_life(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
) -> Result<std::collections::BTreeMap<PlayerId, GameInt>, EngineFault> {
    let mut payments = std::collections::BTreeMap::<PlayerId, GameInt>::new();
    inspect(&request.mutations, &mut |operand| {
        if request.answered.contains(&operand.object())
            && let Some((player, _)) = operand.entry(view)
        {
            for amount in operand
                .read_designations()
                .iter()
                .filter_map(crate::game::entry_life_payment::paid)
            {
                let total = payments.entry(player).or_insert(GameInt::ZERO);
                *total = total
                    .checked_add(amount)
                    .map_err(|_| EngineFault::ProgramEvaluation)?;
            }
        }
        Ok(())
    })?;
    Ok(payments)
}

fn bounds(choice: &Choice) -> PendingVariable {
    PendingVariable {
        allowed_values: Vec::new(),
        id: VariableId(0),
        minimum: GameInt::new(choice.declaration.minimum),
        maximum: GameInt::new(choice.declaration.maximum),
    }
}

pub(super) fn validate_instruction(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
) -> Result<(), EngineFault> {
    if request.match_id != view.state.header.match_id
        || request.mutations.is_empty()
        || request.mutations.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || request.values.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || request.values.iter().any(|(_, values)| values.len() > 16)
        || request.defenders.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || request
            .defenders
            .iter()
            .map(|(object, _)| object)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != request.defenders.len()
        || request.answered.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || request
            .answered
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != request.answered.len()
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    next(view, request)?;
    Ok(())
}

pub(super) fn validate(
    view: &MagicEngine,
    cursor: &InFlightAction,
    request: &EntryIntegerInstruction,
) -> Result<(), EngineFault> {
    validate_instruction(view, request)?;
    if matches!(cursor.stage, InFlightStage::ObjectChoice { .. }) {
        return super::entry_copy::validate(view, cursor);
    }
    public::history(view, cursor)?;
    if next(view, request)?.is_none() && values::choice(view, request).is_some() {
        return values::validate(view, cursor, request);
    }
    if next(view, request)?.is_none()
        && defender::next(view, request, Some(cursor.subject.object())).is_some()
    {
        return defender::validate(view, cursor, request);
    }
    let InFlightStage::Variables { variables, choices } = &cursor.stage else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if variables.as_slice() != [variable(view, cursor)?] || *choices != StackChoices::default() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: &EntryIntegerInstruction,
) -> Result<Step, EngineFault> {
    validate_instruction(view, request)?;
    let decision = next(view, request)?
        .map(|choice| {
            (
                choice.player,
                InFlightStage::Variables {
                    variables: vec![bounds(&choice)],
                    choices: StackChoices::default(),
                },
            )
        })
        .or_else(|| values::stage(view, request))
        .or_else(|| defender::stage(view, request, object));
    if let Some(decision) = decision {
        let prefix = super::resolution_prefix(view, object);
        let (state, initial, events) = if prefix.before.is_empty() {
            (view.state.clone(), InitialPlan::default(), Vec::new())
        } else {
            super::stage_prepared(view, object, cause, prefix)?
        };
        return Ok(Step {
            state,
            initial,
            events,
            decision: Some(decision),
            pending: None,
            complete: false,
            work_required: None,
        });
    }
    let mut life = Vec::new();
    for (player, amount) in paid_life(view, request)? {
        if amount.get() > 0 {
            if !crate::game::life_paid_mana::can_pay_life(
                view,
                player,
                u64::try_from(amount.get()).map_err(|_| EngineFault::InvalidInFlightChoices)?,
            ) {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            crate::game::trigger_effect::push_life_change(view, &mut life, player, -amount.get())?;
        }
    }
    let mutations = if life.is_empty() {
        request.mutations.clone()
    } else {
        std::iter::once(ResolutionMutation::Events(life))
            .chain(request.mutations.iter().cloned())
            .collect()
    };
    let initial = InitialPlan {
        mutations,
        mana_activations: Vec::new(),
    };
    let initial = match super::devour::freeze_initial(view, initial, request.complete)? {
        Ok(initial) => initial,
        Err(devour) => {
            evaluation.requests.pop_front();
            evaluation
                .requests
                .push_front(EvaluationRequest::EntryDevour(devour.clone()));
            return super::devour::step(view, object, evaluation, cause, &devour);
        }
    };
    let (state, events) = view.preview_initial_mutations(
        &view.state,
        crate::state::RulesSource::Object(crate::state::ObjectReference::Live(object)),
        cause,
        initial.mutations.clone(),
    )?;
    evaluation.requests.pop_front();
    evaluation.entry_copy_answers.clear();
    Ok(Step {
        state,
        initial,
        events,
        decision: None,
        pending: None,
        complete: request.complete,
        work_required: None,
    })
}

fn answer(
    view: &MagicEngine,
    request: &mut EntryIntegerInstruction,
    value: GameInt,
) -> Result<(), EngineFault> {
    let choice = next(view, request)?.ok_or(EngineFault::InvalidInFlightCursor)?;
    if value.get() < choice.declaration.minimum || value.get() > choice.declaration.maximum {
        return Err(EngineFault::InvalidInFlightVariables);
    }
    let designation = if choice.pays_life {
        crate::game::entry_life_payment::designation(view, choice.declaration.slot, value)
    } else {
        crate::game::entry_stored_integer::designation(view, choice.declaration.slot, value)
    };
    visit(&mut request.mutations, &mut |operand| {
        if operand.object() == choice.object {
            operand.answer(view, &choice, designation.clone())?;
        }
        Ok(())
    })?;
    request.answered.push(choice.object);
    Ok(())
}

#[path = "resolution_evaluation_entry_public.rs"]
mod public;
pub(in crate::game) use public::{
    EntryHistory, history as public_history, rebuild_values_from as rebuild_public_values_from,
};

pub(in crate::game) fn resume(
    view: &mut MagicEngine,
    cursor: &InFlightAction,
    value: GameInt,
) -> MagicOutcome {
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front_mut() else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    let result = answer(view, request, value);
    if let Err(error) = result {
        return crate::game::command::faulted(error);
    }
    if crate::game::tribute::is_spell_request(view, cursor.subject.object(), request) {
        return crate::game::tribute::advance_spell(view, cursor, evaluation);
    }
    view.in_flight = Some(cursor.clone());
    let object = cursor.subject.object();
    super::run(view, cursor.meta, object, evaluation, None)
}

#[cfg(test)]
#[path = "resolution_evaluation_entry_integer_tests.rs"]
pub(in crate::game) mod tests;

/// Battlefield relocations and token copies can acquire an as-enters choice.
pub(super) fn handles(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{Capability, ProposalKind, RegionKind};
    let movement = program
        .required_capabilities
        .contains(&Capability::ZoneMoveProposal)
        && program.parameters.iter().any(|register| {
            matches!(
                register.value_type,
                vizier_rules::ValueType::Target | vizier_rules::ValueType::Object
            )
        });
    let meld = crate::game::program_action::contains(
        &program.operations,
        vizier_rules::ActionKind::MeldObjects,
    );
    if meld
        || crate::game::program_action::contains(
            &program.operations,
            vizier_rules::ActionKind::BindReanimatedAura,
        )
    {
        return true;
    }
    let copy = program
        .required_capabilities
        .contains(&Capability::CreateTokenProposal);
    walk_operations(&program.operations, &|operation| {
        (movement
            && matches!(
                operation,
                vizier_rules::Operation::ResolveRegion {
                    kind: RegionKind::Battlefield,
                    ..
                }
            ))
            || matches!(operation, vizier_rules::Operation::ProposeEvent {
                kind: ProposalKind::CreateToken, inputs,
            } if inputs.len() == 5)
            || (copy
                && matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent {
                        kind: ProposalKind::CreateTokenCopy,
                        ..
                    }
                ))
    })
}

fn walk_operations(
    operations: &[vizier_rules::Operation],
    predicate: &impl Fn(&vizier_rules::Operation) -> bool,
) -> bool {
    operations.iter().any(|operation| {
        if predicate(operation) {
            return true;
        }
        match operation {
            vizier_rules::Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                walk_operations(then_operations, predicate)
                    || walk_operations(else_operations, predicate)
            }
            vizier_rules::Operation::ForEach { operations, .. }
            | vizier_rules::Operation::Simultaneous { operations, .. } => {
                walk_operations(operations, predicate)
            }
            _ => false,
        }
    })
}
