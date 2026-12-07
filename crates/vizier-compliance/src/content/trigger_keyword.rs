use vizier_content_magic::{
    AbilityAst, AbilityZone, EffectDuration, EffectRecipient, EffectSpec, SourceTapCondition,
    StructuredAbility, TargetChooser, TargetSpec, TargetSpecControllerRelation,
    TargetSpecPredicate, TriggerControllerScope, TriggerStep,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{
    ComplianceError, ability_ordinal, granted_keyword_operand, permanent_type_operand,
    rule_key_operand, step_trigger_spec, target_subtype_operand,
};

pub(super) fn structured(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "step_grant_keyword" {
        return Ok(None);
    }
    let mut operands = operation.operands.iter();
    let step = match operands.next().and_then(rule_key_operand) {
        Some("upkeep") => TriggerStep::Upkeep,
        Some("draw_step") => TriggerStep::Draw,
        Some("beginning_of_combat") => TriggerStep::BeginningOfCombat,
        _ => {
            return Err(ComplianceError::invalid(
                "local keyword trigger has an invalid step",
            ));
        }
    };
    let trigger_controller = match operands.next().and_then(rule_key_operand) {
        Some("source_controller") => TriggerControllerScope::SourceController,
        _ => {
            return Err(ComplianceError::invalid(
                "local keyword trigger has an invalid controller scope",
            ));
        }
    };
    let keyword =
        granted_keyword_operand(operands.next().ok_or_else(|| {
            ComplianceError::invalid("local keyword trigger requires a keyword")
        })?)?;
    let (targets, recipient) = match operands.next().and_then(rule_key_operand) {
        Some("source") => (Vec::new(), EffectRecipient::Source),
        Some("target") => {
            let permanent_type = operands.next().ok_or_else(|| {
                ComplianceError::invalid("local target keyword grant requires a permanent type")
            })?;
            if operands.next().and_then(rule_key_operand) != Some("excluding_subtype") {
                return Err(ComplianceError::invalid(
                    "local target keyword grant requires an excluded subtype",
                ));
            }
            let excluded_subtype = operands.next().ok_or_else(|| {
                ComplianceError::invalid("local target keyword grant requires an excluded subtype")
            })?;
            let target_controller = match operands.next().and_then(rule_key_operand) {
                Some("any") => TargetSpecControllerRelation::Any,
                Some("source_controller") => TargetSpecControllerRelation::SourceController,
                Some("opponent") => TargetSpecControllerRelation::OpponentOfSourceController,
                _ => {
                    return Err(ComplianceError::invalid(
                        "local keyword grant has an invalid target controller relation",
                    ));
                }
            };
            (
                vec![TargetSpec {
                    count_binding: vizier_content_magic::TargetCountBinding::Fixed,
                    minimum: 1,
                    maximum: 1,
                    predicate: TargetSpecPredicate::PermanentCharacteristics {
                        required_types: vec![permanent_type_operand(permanent_type)?],
                        required_supertypes: Vec::new(),
                        required_subtypes: Vec::new(),
                        required_keywords: Vec::new(),
                        required_colors: Vec::new(),
                        excluded_types: Vec::new(),
                        excluded_colors: Vec::new(),
                        excluded_supertypes: Vec::new(),
                        excluded_subtypes: vec![target_subtype_operand(excluded_subtype)?],
                        excluded_keywords: Vec::new(),
                        controller: target_controller,
                        owner: vizier_content_magic::TargetSpecOwnerRelation::Any,
                        nontoken: false,
                        attacking: None,
                        exclude_source: false,
                        comparisons: Vec::new(),
                    },
                    distinct: true,
                    chooser: TargetChooser::AbilityController,
                }],
                EffectRecipient::Target,
            )
        }
        _ => {
            return Err(ComplianceError::invalid(
                "local keyword grant requires a source or target recipient",
            ));
        }
    };
    let duration = match operands.next().and_then(rule_key_operand) {
        Some("end_of_turn") => EffectDuration::UntilEndOfTurn,
        Some("end_of_combat") => EffectDuration::UntilEndOfCombat,
        Some("next_upkeep") => EffectDuration::UntilNextStep {
            player: vizier_content_magic::DurationPlayer::EffectController,
            step: vizier_content_magic::DurationStep::Upkeep,
        },
        _ => {
            return Err(ComplianceError::invalid(
                "local keyword grant has an invalid duration",
            ));
        }
    };
    if operands.next().is_some() {
        return Err(ComplianceError::invalid(
            "local keyword grant has unexpected typed operands",
        ));
    }
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: AbilityAst::TriggeredEffects {
            trigger: Box::new(step_trigger_spec(
                step,
                trigger_controller,
                SourceTapCondition::Any,
            )),
            active_zones: vec![AbilityZone::Battlefield],
            targets,
            mode_choice: None,
            effects: vec![EffectSpec::GrantKeyword { keyword, recipient }],
            duration: Some(duration),
        },
    }))
}
