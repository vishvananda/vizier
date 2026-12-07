use super::{
    AbilitySource, DefinitionCatalog, NumberStyle, NumberToken, RulesTextToken,
    StaticObjectRelation, StaticOperation, StaticSelectorDefinition, TokenBuilder, object_subject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Option<Vec<RulesTextToken>> {
    use StaticOperation::{
        CantAttackUnlessOtherCreaturesAttack, CantBlockUnlessOtherCreaturesBlock,
    };

    if selector.object_relation != StaticObjectRelation::Source {
        return None;
    }
    let (action, minimum) = match operations {
        [CantAttackUnlessOtherCreaturesAttack { minimum }] => ("attack", *minimum),
        [CantBlockUnlessOtherCreaturesBlock { minimum }] => ("block", *minimum),
        [
            CantAttackUnlessOtherCreaturesAttack { minimum: 1 },
            CantBlockUnlessOtherCreaturesBlock { minimum: 1 },
        ] => ("attack or block", 1),
        _ => return None,
    };
    let mut output = TokenBuilder::default();
    output.extend(object_subject(catalog, face, true));
    output.text(" can't ");
    output.text(action);
    if minimum == 1 {
        output.text(" alone.");
    } else {
        output.text(" unless at least ");
        output.token(RulesTextToken::Number(NumberToken {
            expression: crate::NumberExpr::Constant(i64::from(minimum)),
            style: NumberStyle::Word,
        }));
        output.text(" other creatures ");
        output.text(action);
        output.text(".");
    }
    Some(output.finish())
}
