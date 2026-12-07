//! CR 702.188: alternative mana cost plus a tapped-creature return payment.
use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightSubject};
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{ModeId, ObjectReference, ObjectRole, RulesSource, StackChoices};
use vizier_content_magic::CostExprId;
use vizier_core::{ObjectId, PlayerId};

pub(super) use crate::state::WEB_SLINGING_CAST as RULE;
pub(super) const CAST_OPTIONS: [ModeId; 2] = [ModeId(7_021_881), ModeId(7_021_882)];

pub(super) fn ability(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<&vizier_content_magic::AbilityDefinition> {
    let mechanic = engine
        .pack
        .catalog()
        .registries
        .mechanics
        .id_for("web-slinging")?;
    engine
        .pack
        .abilities(engine.card_definition(object)?)
        .into_iter()
        .find(|ability| ability.mechanic == mechanic && ability.activation.is_some())
}

pub(super) fn cost(engine: &MagicEngine, object: ObjectId) -> Option<CostExprId> {
    ability(engine, object)?.activation.as_ref()?.mana_cost
}

pub(super) fn can_elect(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    cost(engine, object).is_some()
        && super::casting_form::available(engine, InFlightSubject::Cast(object))
        && !super::escape::can_cast(engine, object, player)
}

pub(super) fn mode_contract(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<(u32, u32, Vec<ModeId>)> {
    let InFlightSubject::Cast(object) = cursor.subject else {
        return None;
    };
    let super::in_flight::InFlightStage::Modes { modes, .. } = &cursor.stage else {
        return None;
    };
    (modes.as_slice() == CAST_OPTIONS && can_elect(engine, object, cursor.decision_player))
        .then(|| (1, 1, CAST_OPTIONS.to_vec()))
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
            web_slinging: (modes == [CAST_OPTIONS[1]]),
            ..Default::default()
        },
    )
}

/// Read only the typed election retained by the current casting continuation.
pub(super) fn selected(engine: &MagicEngine, object: ObjectId) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        cursor.subject == InFlightSubject::Cast(object)
            && match &cursor.stage {
                super::in_flight::InFlightStage::Payment(choices)
                | super::in_flight::InFlightStage::Variables { choices, .. }
                | super::in_flight::InFlightStage::Targets { choices, .. } => choices.web_slinging,
                _ => cursor.cast_choices.web_slinging,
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
        web_slinging: true,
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
    choices.web_slinging || selected(engine, object)
}

pub(super) fn can_tap_for_return(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
    object: ObjectId,
) -> bool {
    // The object pick reserves the return. Its mana ability may tap it before
    // the cast pays the return cost.
    choices.web_slinging
        && engine.controller(object) == Some(player)
        && super::query::object_has_type(engine, object, engine.pack.creature_type())
        && engine
            .requirements_for_subject(subject, choices)
            .is_some_and(|cost| {
                cost.into_iter().any(|requirement| {
                    super::payment_requirement::requirement_amount(requirement).get() > 0
                })
            })
        && engine
            .available_mana_abilities_for_subject(player, subject)
            .into_iter()
            .any(|activation| activation.source == object && taps_for_return(engine, activation))
}

pub(super) fn taps_for_return(
    engine: &MagicEngine,
    activation: super::ManaAbilityActivation,
) -> bool {
    engine
        .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
        .and_then(|definition| definition.activation.as_ref())
        .is_some_and(|cost| cost.taps_source && !cost.source_disposition.leaves_battlefield())
}

pub(super) fn needs_tap(engine: &MagicEngine, choices: &StackChoices) -> Option<ObjectId> {
    let [ObjectReference::Live(object), ..] = choices.ordered_objects.as_slice() else {
        return None;
    };
    (choices.web_slinging && !is_tapped(engine.rules_query(), *object)).then_some(*object)
}

pub(super) fn waiting_for_tap(engine: &MagicEngine, choices: &StackChoices) -> bool {
    needs_tap(engine, choices).is_some_and(|object| {
        !engine.in_flight.as_ref().is_some_and(|cursor| {
            cursor.activated_mana_abilities.iter().any(|activation| {
                activation.source == object && taps_for_return(engine, *activation)
            })
        })
    })
}

pub(super) fn pending_return_waits_for_tap(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        matches!(&cursor.stage, super::in_flight::InFlightStage::Payment(choices)
            if waiting_for_tap(engine, choices))
    })
}

pub(super) fn validate_return(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
    mana: &super::payment::ManaSourcePaymentPlan,
) -> Result<bool, EngineFault> {
    if !choices.web_slinging {
        return Ok(true);
    }
    let [ObjectReference::Live(object), ..] = choices.ordered_objects.as_slice() else {
        return Ok(false);
    };
    // Check the tapped creature after executing the payment's mana prefix
    // through the same event and characteristic rules as the cast.
    let state = engine.preview_boundary_prefix(
        meta,
        RulesSource::Object(ObjectReference::Live(subject.object())),
        super::command::BoundaryPlan {
            before: mana.mutations.clone(),
            before_zone_change_batches: mana.zone_change_batches.clone(),
            ..Default::default()
        },
    )?;
    let query = engine.query_environment().query(&state);
    Ok(is_tapped(query, *object)
        && query.controller(*object) == Some(player)
        && super::query::object_has_type(query, *object, engine.pack.creature_type()))
}

fn is_tapped(query: super::query::RulesQuery<'_>, object: ObjectId) -> bool {
    query.object(object).is_some_and(|state| {
        matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.tapped && !permanent.phased_out)
    })
}

#[cfg(test)]
#[path = "web_slinging_tests.rs"]
pub(crate) mod tests;
