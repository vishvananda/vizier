//! Source entry counters and source-counter-scaled draws after an attachment dies.
use super::{
    fragments::{TokenBuilder, object_subject},
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{Operation, ProposalKind, QueryKind};

pub(super) fn entry(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("entry attached counter");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.event != crate::TriggerEventKind::ZoneChange
        || trigger.subject != crate::TriggerSubject::Source
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [target] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ConstInt {
            out: counter,
            value: kind,
        },
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if !ability
        .traits
        .contains(&crate::AbilityTrait::UsesAttachedObject)
        || inputs.as_slice() != [*target, *counter, *amount]
    {
        return Err(invalid());
    }
    let kind = crate::CounterKind::from_runtime_tag(*kind).ok_or_else(invalid)?;
    let mut out = TokenBuilder::default();
    out.text("When ");
    out.extend(object_subject(catalog, face, false));
    out.text(" enters, put ");
    out.text(kind.source_article());
    out.token(RulesTextToken::Counter(kind));
    out.text(" on enchanted creature.");
    Ok(out.finish())
}

pub(super) fn death_draw(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached death source-counter draw");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.event != crate::TriggerEventKind::ZoneChange
        || trigger.subject != crate::TriggerSubject::AttachedObject
        || trigger.from_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.to_zone != Some(crate::AbilityZone::Graveyard)
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [player, source] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::Capture {
            capture_tag: 0,
            value: captured,
        },
        Operation::ConstInt {
            out: counter,
            value: kind,
        },
        Operation::Query {
            out: count,
            kind: QueryKind::ObjectReferenceCounterCount,
            inputs: query,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: draw,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if captured != source
        || query.as_slice() != [*source, *counter]
        || draw.as_slice() != [*player, *count]
    {
        return Err(invalid());
    }
    let kind = crate::CounterKind::from_runtime_tag(*kind).ok_or_else(invalid)?;
    let mut out = TokenBuilder::default();
    out.text("When enchanted creature dies, draw a card for each ");
    out.token(RulesTextToken::Counter(kind));
    out.text(" on ");
    out.extend(object_subject(catalog, face, false));
    out.text(".");
    Ok(out.finish())
}
