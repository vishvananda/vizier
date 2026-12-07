use vizier_content_magic::{
    AbilityAst, EffectSpec, FightParticipant, PermanentType, SpellEffectSpec, TargetSpec,
    TargetSpecPredicate,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;

pub(super) fn structured(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    if operation.operation_key != "fight_disjoint_target_creatures" {
        return Ok(None);
    }
    if !operation.operands.is_empty() {
        return Err(ComplianceError::invalid("fight spell needs no operands"));
    }
    let first = TargetSpec {
        count_binding: vizier_content_magic::TargetCountBinding::Fixed,
        minimum: 1,
        maximum: 1,
        predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
        distinct: true,
        chooser: vizier_content_magic::TargetChooser::AbilityController,
    };
    let second = TargetSpec {
        predicate: TargetSpecPredicate::CreatureWithoutSharedTypesWithTarget { target_group: 1 },
        ..first.clone()
    };
    Ok(Some(AbilityAst::SpellEffects(SpellEffectSpec {
        additional_costs: Vec::new(),
        targets: vec![first, second],
        target_count_cost_increase: None,
        mode_choice: None,
        effects: vec![EffectSpec::Fight {
            first: FightParticipant::TargetGroup(0),
            second: FightParticipant::TargetGroup(1),
            optional: false,
        }],
        duration: None,
        casting_restriction: None,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
        resolution_payment: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
    })))
}
