use vizier_content_magic::{
    EffectSpec, ObjectSetExtremum, ObjectSetSelector, RegionKind, SourceTapCondition,
    StructuredAbility, TriggerControllerScope, TriggerStep,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{
    ability_ordinal, boolean_operand, permanent_type_operand, rule_key_operand, step_trigger_ast,
};
use crate::ComplianceError;

pub(super) fn upkeep(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("upkeep_choose_destroy_extremal", [permanent_type, extremum, regeneration, optional]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    let extremum = match rule_key_operand(extremum) {
        Some("least_power") => ObjectSetExtremum::LeastPower,
        _ => {
            return Err(ComplianceError::invalid(
                "local upkeep destruction extremum is unsupported",
            ));
        }
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: step_trigger_ast(
            TriggerStep::Upkeep,
            TriggerControllerScope::SourceController,
            SourceTapCondition::Any,
            EffectSpec::ChooseAndDestroyOneObject {
                selector: ObjectSetSelector {
                    region: RegionKind::Battlefield,
                    region_owner: None,
                    permanent_types: vec![permanent_type_operand(permanent_type)?],
                    controller: None,
                    color: None,
                    color_negated: false,
                    owner: None,
                    required_subtypes: Vec::new(),
                    excluded_subtypes: Vec::new(),
                    excluded_keywords: Vec::new(),
                    nontoken: false,
                    tapped: None,
                    tap_history: vizier_content_magic::ObjectSetTapHistory::Any,
                    original_expansion: None,
                    exclude_source: false,
                },
                extremum: Some(extremum),
                regeneration_allowed: boolean_operand(regeneration)?,
                optional: boolean_operand(optional)?,
            },
        ),
    }))
}
