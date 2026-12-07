use super::{ability_ordinal, rule_key_operand};
use crate::ComplianceError;
use vizier_content_magic::{
    AbilityAst, EffectSpec, FightParticipant, PermanentType, StructuredAbility, TargetChooser,
    TargetSpec, TargetSpecControllerRelation, TargetSpecOwnerRelation, TargetSpecPredicate,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

pub(super) fn structured(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "source_entry_fight" {
        return Ok(None);
    }
    let [target, choice] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid("fight needs target and choice"));
    };
    let controller = match rule_key_operand(target) {
        Some("another_target_creature") => TargetSpecControllerRelation::Any,
        Some("opponent_target_creature") => {
            TargetSpecControllerRelation::OpponentOfSourceController
        }
        _ => return Err(ComplianceError::invalid("unsupported fight target")),
    };
    let optional = match rule_key_operand(choice) {
        Some("optional") => true,
        Some("mandatory") => false,
        _ => return Err(ComplianceError::invalid("unsupported fight choice")),
    };
    let mut ast = super::builders::source_entry_trigger_ast(
        None,
        vec![EffectSpec::Fight {
            first: FightParticipant::Source,
            second: FightParticipant::TargetGroup(0),
            optional,
        }],
    );
    if let AbilityAst::TriggeredEffects {
        trigger, targets, ..
    } = &mut ast
    {
        trigger.object_filter = Some(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Creature,
        ]));
        targets.push(TargetSpec {
            count_binding: vizier_content_magic::TargetCountBinding::Fixed,
            minimum: 1,
            maximum: 1,
            predicate: TargetSpecPredicate::PermanentCharacteristics {
                required_types: vec![PermanentType::Creature],
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
                required_keywords: Vec::new(),
                required_colors: Vec::new(),
                excluded_types: Vec::new(),
                excluded_colors: Vec::new(),
                excluded_supertypes: Vec::new(),
                excluded_subtypes: Vec::new(),
                excluded_keywords: Vec::new(),
                controller,
                owner: TargetSpecOwnerRelation::Any,
                nontoken: false,
                attacking: None,
                exclude_source: true,
                comparisons: Vec::new(),
            },
            distinct: true,
            chooser: TargetChooser::AbilityController,
        });
    }
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast,
    }))
}
