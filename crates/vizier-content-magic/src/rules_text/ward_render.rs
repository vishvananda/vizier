//! Ward is rendered from its trigger and typed payment, not imported text.

use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, ResolutionPaymentCost,
    ResolutionPaymentOutcome, TriggerControllerScope, TriggerEventKind, TriggerPlayer,
    TriggerSubject,
};

use super::fragments::{TokenBuilder, mana_cost_tokens};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("ward trigger and payment");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let payment = ability.resolution_payment.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::BecomesTarget
        || trigger.controller_scope != TriggerControllerScope::OpponentOfSourceController
        || trigger.subject != TriggerSubject::Source
        || trigger.object_filter.is_some()
        || !ability.targets.is_empty()
        || payment.payer != TriggerPlayer::SubjectController
        || payment.effect_on != ResolutionPaymentOutcome::Declined
        || payment.preparation_program.is_some()
        || payment.alternate_program.is_some()
    {
        return Err(invalid());
    }
    let program = catalog
        .program(ability.programs.resolution.ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    let [subject] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::AsTarget { out: target, input },
        Operation::ApplyAction {
            kind: ActionKind::CounterStackObject,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::TriggerResolution
        || subject.value_type != ValueType::Object
        || input != subject
        || inputs.as_slice() != [*target]
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    match payment.cost {
        ResolutionPaymentCost::Fixed(cost) => {
            output.text("Ward ");
            output.extend(mana_cost_tokens(catalog, cost)?);
        }
        ResolutionPaymentCost::CollectEvidence {
            exile_event_card: false,
            minimum_mana_value,
            ..
        } if minimum_mana_value > 0 => {
            output.text(format!("Ward—Collect evidence {minimum_mana_value}."));
        }
        ResolutionPaymentCost::Life { amount } if amount > 0 => {
            output.text(format!("Ward—Pay {amount} life."));
        }
        _ => return Err(invalid()),
    }
    Ok(output.finish())
}
