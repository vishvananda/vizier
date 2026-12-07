//! Attachment-dependent instructions followed by independent typed token creation.
use super::fragments::{TokenBuilder, effect_recipient};
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, Operation, ProgramKind, ProposalKind, QueryKind,
    ValueType,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("attached instruction then token creation");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [source, controller, definition] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::TriggerResolution
        || source.value_type != ValueType::Object
        || controller.value_type != ValueType::Player
        || definition.value_type != ValueType::Definition
        || !ability.targets.is_empty()
        || program.captures
            != [CaptureSpec {
                tag: 0,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            }]
    {
        return Err(invalid());
    }
    let [
        Operation::Capture {
            capture_tag: 0,
            value,
        },
        Operation::Query {
            out: attached,
            kind: QueryKind::AttachedObject,
            inputs,
        },
        Operation::AsTarget { out: target, input },
        body @ ..,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if value != source || inputs.as_slice() != [*source] || input != attached {
        return Err(invalid());
    }
    let (sacrifice, tail) = match body {
        [
            Operation::ApplyAction {
                kind: ActionKind::SacrificeObject,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            tail @ ..,
        ] if inputs.as_slice() == [*target] => (true, tail),
        [
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            tail @ ..,
        ] if inputs.as_slice() == [*target, *tapped] => (false, tail),
        _ => return Err(invalid()),
    };
    let [
        Operation::ConstInt {
            out: amount,
            value: count,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs,
        },
        Operation::Return,
    ] = tail
    else {
        return Err(invalid());
    };
    if *count < 0 || inputs.as_slice() != [*definition, *controller, *amount] {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    super::trigger_render::append_simple_trigger_prefix(
        &mut output,
        catalog,
        face,
        ability,
        trigger,
    )?;
    output.text(", ");
    if sacrifice {
        if trigger.event != TriggerEventKind::StepOrPhase
            || trigger.subject != TriggerSubject::AttachedObject
        {
            return Err(invalid());
        }
        output.extend(effect_recipient(catalog, face, ability, false)?);
        output.text("'s controller sacrifices it and you ");
    } else {
        if trigger.event != TriggerEventKind::ZoneChange
            || trigger.subject != TriggerSubject::Source
        {
            return Err(invalid());
        }
        output.text("tap ");
        output.extend(effect_recipient(catalog, face, ability, false)?);
        output.text(" and you ");
    }
    let [token] = ability.token_definitions.as_slice() else {
        return Err(invalid());
    };
    if super::misc_render::append_token_creation(
        &mut output,
        catalog,
        face,
        super::misc_render::TokenQuantity::Fixed(*count),
        catalog.token(*token).ok_or_else(invalid)?,
        true,
        false,
    )? {
        output.text(".");
    }
    Ok(output.finish())
}
