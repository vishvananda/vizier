//! CR 702.76: damage establishes a player entitlement, not a live-source query.
use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightSubject};
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{ModeId, RuleTag, StackChoices};
use vizier_content_magic::CostExprId;
use vizier_core::{ObjectId, PlayerId};

pub(super) const RULE: RuleTag = RuleTag(702_076);
pub(super) const CAST_OPTIONS: [ModeId; 2] = [ModeId(1), ModeId(2)];

pub(super) fn cost(engine: &MagicEngine, object: ObjectId) -> Option<CostExprId> {
    engine
        .pack
        .default_face(engine.card_definition(object)?)?
        .prowl_cost
}

pub(super) fn can_elect(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    cost(engine, object).is_some()
        && (engine.can_play_card_from_hand_or_exile(object, player)
            || super::library_top_permission::can_cast(engine, player, object, false))
        && !super::foretell::can_cast(engine, object, player)
        && !super::plot::can_cast(engine, player, object)
        && !super::airbend::can_cast(engine, object, player)
        && super::delayed_free_cast::cast_context(engine, object, player).is_none()
        && super::cascade::cast_context(engine, object, player).is_none()
        && super::madness::cast_source(engine, object, player).is_none()
        && super::miracle::cast_source(engine, object, player).is_none()
        && super::prowl_history::eligible(engine, object, player)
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
            prowl: if modes == [ModeId(2)] {
                crate::state::ProwlCost::Paid
            } else {
                crate::state::ProwlCost::Unpaid
            },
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
                | super::in_flight::InFlightStage::Targets { choices, .. } => {
                    choices.prowl == crate::state::ProwlCost::Paid
                }
                _ => cursor.cast_choices.prowl == crate::state::ProwlCost::Paid,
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
        prowl: crate::state::ProwlCost::Paid,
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
    choices.prowl == crate::state::ProwlCost::Paid || selected(engine, object)
}
