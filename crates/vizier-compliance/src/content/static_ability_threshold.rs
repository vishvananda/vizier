use super::{
    AbilityAst, ComplianceError, EffectSpec, StaticObjectRelation, StructuredAbility,
    attached_creature_selector, composed_static, granted_keyword_operand, integer_operand,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

pub(super) fn structured(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    let [count, power, toughness, rest @ ..] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "graveyard modifier needs count, power and toughness",
        ));
    };
    let keyword = match rest {
        [] => None,
        [keyword] => Some(granted_keyword_operand(keyword)?),
        _ => {
            return Err(ComplianceError::invalid(
                "graveyard modifier takes one optional keyword",
            ));
        }
    };
    let count = u32::try_from(integer_operand(count)?)
        .map_err(|_| ComplianceError::invalid("graveyard card count must be nonnegative"))?;
    let mut selector = attached_creature_selector(Vec::new());
    selector.object_relation = StaticObjectRelation::Source;
    let ast: AbilityAst = composed_static(EffectSpec::Conditional {
        condition: vizier_content_magic::EffectCondition::SourceControllerGraveyardCardCountAtLeast(
            count,
        ),
        effect: Box::new(EffectSpec::StaticPowerToughness {
            power: integer_operand(power)?,
            toughness: integer_operand(toughness)?,
            selector,
            keyword,
        }),
        otherwise: None,
    });
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: super::ability_ordinal(index)?,
        ast,
    })
}
