use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, ManaColor, PermanentSetColor,
    PermanentSetCondition, PermanentSetController, PermanentSetPredicate, PermanentSetQuantifier,
    StaticOperation,
};

use super::super::token::{RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render(
    renderer: &super::super::render::RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Static {
        return Ok(None);
    }
    let Some(mechanic) = catalog.registries.mechanics.get(ability.mechanic) else {
        return Ok(None);
    };
    if mechanic.external_id != "continuous.conditional_static_modifier" {
        return Ok(None);
    }
    let [first, second] = ability.static_contributions.as_slice() else {
        return Ok(None);
    };
    if first.selector != second.selector {
        return Ok(None);
    }
    let Some(first_condition) = first.condition.as_ref() else {
        return Ok(None);
    };
    let Some(second_condition) = second.condition.as_ref() else {
        return Ok(None);
    };
    let Some([first_color, second_color]) = color_pair(first_condition, second_condition) else {
        return Ok(None);
    };
    let Some(first_program) = catalog.program(first.program) else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "registered conditional static modifier program",
        ));
    };
    let Some(second_program) = catalog.program(second.program) else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "registered conditional static modifier program",
        ));
    };
    let Ok(StaticOperation::ModifyPowerToughness {
        power: 0,
        toughness: 0,
        keyword: Some(keyword),
    }) = crate::decode_static_operation(first_program)
    else {
        return Ok(None);
    };
    if crate::decode_static_operation(second_program).ok()
        != Some(StaticOperation::ModifyPowerToughness {
            power: 0,
            toughness: 0,
            keyword: Some(keyword),
        })
    {
        return Ok(None);
    }

    let mut output = super::render_modifier(
        renderer,
        catalog,
        (face, ability),
        Some(&first.selector),
        (0, 0, Some(keyword)),
        None,
        super::ModifierWording::from_mechanic(Some(mechanic.external_id.as_str())),
    )?;
    let Some(RulesTextToken::Text(punctuation)) = output.last() else {
        return Ok(None);
    };
    if punctuation != "." {
        return Ok(None);
    }
    output.pop();
    output.extend([
        RulesTextToken::Text(" as long as you control a ".to_owned()),
        RulesTextToken::Color(first_color, TermCase::Lowercase),
        RulesTextToken::Text(" or ".to_owned()),
        RulesTextToken::Color(second_color, TermCase::Lowercase),
        RulesTextToken::Text(" permanent.".to_owned()),
    ]);
    Ok(Some(output))
}

fn color_pair(
    first: &PermanentSetCondition,
    second: &PermanentSetCondition,
) -> Option<[ManaColor; 2]> {
    let first_color = controlled_permanent_color(first)?;
    let second_color = controlled_permanent_color(second)?;
    (first_color != second_color).then_some([first_color, second_color])
}

fn controlled_permanent_color(condition: &PermanentSetCondition) -> Option<ManaColor> {
    if condition.negated || condition.quantifier != PermanentSetQuantifier::AnyPermanent {
        return None;
    }
    let Some(PermanentSetColor::Constant(color)) = condition.predicate.color else {
        return None;
    };
    let expected = PermanentSetPredicate {
        controller: Some(PermanentSetController::SourceController),
        color: Some(PermanentSetColor::Constant(color)),
        ..PermanentSetPredicate::default()
    };
    (condition.predicate == expected).then_some(color)
}

#[cfg(test)]
pub(in crate::rules_text) mod tests {
    use super::{color_pair, controlled_permanent_color};
    use crate::{
        ManaColor, PermanentSetColor, PermanentSetCondition, PermanentSetController,
        PermanentSetPredicate, PermanentSetQuantifier,
    };

    fn controlled_color(color: ManaColor) -> PermanentSetCondition {
        let predicate = PermanentSetPredicate {
            controller: Some(PermanentSetController::SourceController),
            color: Some(PermanentSetColor::Constant(color)),
            ..PermanentSetPredicate::default()
        };
        PermanentSetCondition {
            predicate,
            quantifier: PermanentSetQuantifier::AnyPermanent,
            negated: false,
        }
    }

    pub(crate) fn recognizes_distinct_controlled_color_conditions() {
        assert_eq!(
            color_pair(
                &controlled_color(ManaColor::Green),
                &controlled_color(ManaColor::Blue)
            ),
            Some([ManaColor::Green, ManaColor::Blue])
        );
    }

    pub(crate) fn rejects_conditions_that_need_more_than_the_or_color_wording() {
        let mut green = controlled_color(ManaColor::Green);
        green.predicate.nontoken = true;
        assert_eq!(controlled_permanent_color(&green), None);
    }
}
