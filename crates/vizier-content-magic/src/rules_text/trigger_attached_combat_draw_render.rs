use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, DefinitionCatalog, TargetPredicate, TriggerControllerScope,
    TriggerEventKind, TriggerSubject,
};
use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, Operation, ProgramKind, Register, ValueType,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("attached combat damage optional draw");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let controller = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    if trigger.event != TriggerEventKind::Damage
        || trigger.subject != TriggerSubject::AttachedCreatureCombatDamage
        || trigger.object_filter != Some(TargetPredicate::OpponentPlayer)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.exclude_source
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.captures.is_empty()
        || !ability.targets.is_empty()
        || program.kind != ProgramKind::TriggerResolution
        || program.parameters != [controller]
        || program.captures
            != [CaptureSpec {
                tag: 0,
                kind: CaptureKind::ControllerAtCreation,
                value_type: ValueType::Player,
            }]
        || program.operations
            != [
                Operation::Capture {
                    capture_tag: 0,
                    value: controller,
                },
                Operation::ConstInt {
                    out: count,
                    value: 1,
                },
                Operation::ApplyAction {
                    kind: ActionKind::MayDrawCards,
                    inputs: vec![controller, count],
                    continuation_slot: Some(0),
                    item_bound: 1,
                },
                Operation::Return,
            ]
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(
        "Whenever enchanted creature deals combat damage to an opponent, you may draw a card."
            .to_owned(),
    )])
}
