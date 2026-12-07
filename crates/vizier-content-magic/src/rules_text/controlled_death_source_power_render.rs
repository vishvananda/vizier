//! Render a targeted loss using the source's current or last-known power.
use super::fragments::{TokenBuilder, source_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{
    CaptureKind, CaptureSpec, Operation, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("controlled death source power life loss");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let Some(TargetPredicate::PermanentTypes(types)) = &trigger.object_filter else {
        return Err(invalid());
    };
    let [kind] = types.as_slice() else {
        return Err(invalid());
    };
    let kind = catalog
        .registries
        .card_types
        .get(*kind)
        .ok_or_else(invalid)?
        .external_id
        .to_ascii_lowercase();
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.exclude_source
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || !matches!(ability.targets.as_slice(), [target] if target.minimum == 1 && target.maximum == 1 && target.distinct && target.predicate == TargetPredicate::OpponentPlayer)
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let source = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Player);
    let power = Register::new(2, ValueType::Int);
    let zero = Register::new(3, ValueType::Int);
    let nonnegative = Register::new(4, ValueType::Int);
    let loss = Register::new(5, ValueType::Int);
    let operations = [
        Operation::Capture {
            capture_tag: 0,
            value: source,
        },
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::Query {
            out: power,
            kind: QueryKind::ObjectPower,
            inputs: vec![source],
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CheckedSubtractFloorZero {
            out: nonnegative,
            left: power,
            right: zero,
        },
        Operation::CheckedNegate {
            out: loss,
            input: nonnegative,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![target, loss],
        },
        Operation::Return,
    ];
    if program.kind != ProgramKind::TriggerResolution
        || program.parameters != [source, target]
        || program.captures
            != [CaptureSpec {
                tag: 0,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            }]
        || program.operations != operations
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.text(
        if kind
            .chars()
            .next()
            .is_some_and(|c| matches!(c, 'a' | 'e' | 'i' | 'o' | 'u'))
        {
            "an "
        } else {
            "a "
        },
    );
    output.text(kind);
    output.text(" you control is put into a graveyard from the battlefield, target opponent loses life equal to ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text("'s power.");
    Ok(output.finish())
}
