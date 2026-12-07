use crate::{
    AbilitySource, DefinitionCatalog, StaticObjectRelation, StaticOperation,
    StaticSelectorDefinition,
};

use super::super::fragments::{TokenBuilder, object_subject};
use super::super::static_render::static_subject;
use super::super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if operations == [StaticOperation::CanBlockAnyNumber] {
        let mut output = TokenBuilder::default();
        output.extend(static_subject(catalog, Some(selector), true)?.0);
        output.text(" can block any number of creatures.");
        return Ok(Some(output.finish()));
    }
    if selector.object_relation == StaticObjectRelation::AttachedToSource
        && let [StaticOperation::CantBeBlockedByBlockerPowerAtLeast { minimum_power }] = operations
    {
        let (subject, _) = static_subject(catalog, Some(selector), true)?;
        let mut output = TokenBuilder::default();
        output.extend(subject);
        output.text(" can't be blocked by creatures with power ");
        output.token(RulesTextToken::Number(NumberToken {
            expression: crate::NumberExpr::Constant(*minimum_power),
            style: NumberStyle::Digits,
        }));
        output.text(" or greater.");
        return Ok(Some(output.finish()));
    }
    if selector.object_relation == StaticObjectRelation::Source
        && operations.len() == 1
        && operations.contains(&StaticOperation::CantBeTargetedBySpellsUnlessAttackedOrBlocked)
    {
        let mut output = TokenBuilder::default();
        output.extend(object_subject(catalog, face, true));
        output.text(" can't be the target of spells unless it attacked or blocked this turn.");
        return Ok(Some(output.finish()));
    }
    if selector.object_relation == StaticObjectRelation::AttachedToSource {
        let (role, cost) = match operations {
            [StaticOperation::CantAttackUnlessControllerPays { generic_cost }] => {
                ("attack", generic_cost)
            }
            [StaticOperation::CantBlockUnlessControllerPays { generic_cost }] => {
                ("block", generic_cost)
            }
            [
                StaticOperation::CantAttackUnlessControllerPays { generic_cost },
                StaticOperation::CantBlockUnlessControllerPays {
                    generic_cost: block_cost,
                },
            ] if generic_cost == block_cost => ("attack or block", generic_cost),
            _ => return Ok(None),
        };
        let (subject, _) = static_subject(catalog, Some(selector), true)?;
        let mut output = TokenBuilder::default();
        output.extend(subject);
        output.text(format!(" can't {role} unless its controller pays {{"));
        output.token(RulesTextToken::Number(NumberToken {
            expression: crate::NumberExpr::Constant(i64::from(*cost)),
            style: NumberStyle::Digits,
        }));
        output.text("}.");
        return Ok(Some(output.finish()));
    }
    Ok(None)
}
