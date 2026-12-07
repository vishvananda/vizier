use super::{RulesTextErrorKind, RulesTextRenderer, RulesTextToken};
use crate::{
    AbilityDefinition, PermanentSetCondition, PermanentSetPredicate, PermanentSetQuantifier,
    StaticContribution, StaticObjectRelation,
};

pub(super) fn is_max_speed(condition: &PermanentSetCondition) -> bool {
    condition.quantifier == PermanentSetQuantifier::SourceControllerMaxSpeed
        && !condition.negated
        && condition.predicate == PermanentSetPredicate::default()
}

pub(super) fn render_grant(
    renderer: &RulesTextRenderer<'_>,
    contribution: &StaticContribution,
    granted: &AbilityDefinition,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if !contribution.condition.as_ref().is_some_and(is_max_speed) {
        return Ok(None);
    }
    if contribution.selector.object_relation != StaticObjectRelation::Source {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "max speed self grant",
        ));
    }
    let mut tokens = vec![RulesTextToken::Text("Max speed — ".to_owned())];
    tokens.extend(renderer.render_ability(granted)?.tokens);
    Ok(Some(tokens))
}
