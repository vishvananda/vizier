//! A typed player-counter payment commits before its separately queued reflexive trigger.
use super::query::RulesQuery;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingVariable};
use crate::state::{GameInt, StackChoices, TargetRef, TypedValue, VariableId};
use vizier_content_magic::{CounterKind, ResolutionPaymentCost, ResolutionPaymentOutcome};
use vizier_core::{ObjectId, PlayerId};

fn cost(query: RulesQuery<'_>, object: ObjectId) -> Option<(CounterKind, u16, u32, PlayerId)> {
    let ability = query.resolution_ability(object)?;
    let payment = query
        .pack
        .catalog()
        .ability(ability.definition)?
        .resolution_payment
        .as_ref()?;
    let ResolutionPaymentCost::PlayerCounters {
        counter,
        minimum,
        reflexive_ordinal,
    } = payment.cost
    else {
        return None;
    };
    let payer = super::triggers::resolution_trigger_player(query, &ability, payment.payer)?;
    Some((counter, minimum, reflexive_ordinal, payer))
}

pub(super) fn is_payment(query: RulesQuery<'_>, object: ObjectId) -> bool {
    cost(query, object).is_some()
}

pub(super) fn choice(query: RulesQuery<'_>, object: ObjectId) -> Option<PendingVariable> {
    let (counter, minimum, _, payer) = cost(query, object)?;
    let maximum = super::source_counter::target_count(
        query,
        &TargetRef::Player(payer),
        counter.runtime_tag(),
    )?;
    (query.player_is_playing(payer) && maximum >= i64::from(minimum)).then_some(PendingVariable {
        allowed_values: Vec::new(),
        id: VariableId(0),
        minimum: GameInt::new(i64::from(minimum)),
        maximum: GameInt::new(maximum),
    })
}

pub(super) fn selected(
    query: RulesQuery<'_>,
    object: ObjectId,
    choices: &StackChoices,
) -> Option<i64> {
    let range = choice(query, object)?;
    let value = *choices.variables.get(&range.id)?;
    (choices.variables.len() == 1 && range.contains(value)).then_some(value.get())
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    payer: PlayerId,
) -> MagicOutcome {
    match choice(engine.rules_query(), object) {
        Some(range) => engine.suspend_resolution_for_effect_variable(meta, object, payer, range),
        None => finish(engine, meta, object, false, StackChoices::default()),
    }
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    paid: bool,
    choices: StackChoices,
) -> MagicOutcome {
    let plan = if paid {
        payment_plan(engine, object, &choices)
    } else {
        Ok(super::payment::ManaSourcePaymentPlan::default())
    };
    let plan = match plan {
        Ok(plan) => plan,
        Err(error) => return super::command::faulted(error),
    };
    engine.resolve_stack_ability_payment_outcome(
        meta,
        object,
        if paid {
            ResolutionPaymentOutcome::Paid
        } else {
            ResolutionPaymentOutcome::Declined
        },
        choices,
        plan,
        None,
    )
}

fn payment_plan(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> Result<super::payment::ManaSourcePaymentPlan, EngineFault> {
    let query = engine.rules_query();
    let (counter, _, ordinal, payer) = cost(query, object).ok_or(EngineFault::AbilityDefinition)?;
    let amount = selected(query, object, choices).ok_or(EngineFault::InvalidInFlightVariables)?;
    let parent = query
        .resolution_ability(object)
        .ok_or(EngineFault::StackObject)?;
    let owner = query
        .pack
        .catalog()
        .ability(parent.definition)
        .ok_or(EngineFault::AbilityDefinition)?
        .owner;
    let child = query
        .pack
        .catalog()
        .ability_on_owner(owner, ordinal)
        .and_then(|id| query.pack.catalog().ability(id))
        .ok_or(EngineFault::AbilityDefinition)?;
    if !vizier_content_magic::player_counter_payment::valid_child(child, query.pack.catalog()) {
        return Err(EngineFault::AbilityDefinition);
    }
    let mut mutations = super::player_counter_cost::plan(
        engine,
        payer,
        counter,
        &[u64::try_from(amount).map_err(|_| EngineFault::InvalidInFlightVariables)?],
        &[],
    )
    .ok_or(EngineFault::InvalidInFlightVariables)?;
    mutations.extend(super::triggers::enqueue_triggers(
        &engine.state,
        vec![super::triggers::ObservedTrigger {
            address: query.address(),
            ability: child.clone(),
            source: parent.source.clone(),
            controller: payer,
            caused_by: engine.state.next_event,
            captured: vec![TypedValue::Integer(GameInt::new(amount))],
        }],
    )?);
    Ok(super::payment::ManaSourcePaymentPlan {
        mutations,
        ..Default::default()
    })
}
