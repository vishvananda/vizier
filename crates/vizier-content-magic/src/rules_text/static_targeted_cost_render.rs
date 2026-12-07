use super::{
    DefinitionCatalog, NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken,
    StaticObjectRelation, TermCase, TokenBuilder, permanent_card_type,
};

pub(super) fn activated_cost_modifier(
    output: &mut TokenBuilder,
    selector: crate::StaticActivatedAbilitySelector,
    modification: crate::StaticGenericCostModification,
) -> bool {
    let (
        crate::StaticObjectRelation::Any,
        None,
        crate::StaticActivatedAbilityTargetRelation::TargetsSource,
        crate::StaticActivatedAbilityFilter::Equip,
        crate::StaticGenericCostModification::Reduce {
            amount,
            minimum_total_mana: 0,
        },
    ) = (
        selector.object_relation,
        selector.color,
        selector.target_relation,
        selector.ability_filter,
        modification,
    )
    else {
        return false;
    };

    output.text("Equip abilities you activate that target this creature cost ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
        amount,
    )));
    output.text(" less to activate.");
    true
}

pub(super) fn render_activated_cost_modifier(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    selector: crate::StaticActivatedAbilitySelector,
    modification: crate::StaticGenericCostModification,
) -> Result<(), RulesTextErrorKind> {
    if activated_cost_modifier(output, selector, modification) {
        return Ok(());
    }
    let card_type = permanent_card_type(catalog, selector.permanent_type)?;
    match (
        selector.object_relation,
        selector.color,
        selector.target_relation,
        selector.ability_filter,
        modification,
    ) {
        (
            StaticObjectRelation::AttachedToSource,
            None,
            crate::StaticActivatedAbilityTargetRelation::Any,
            crate::StaticActivatedAbilityFilter::Any,
            crate::StaticGenericCostModification::Increase(generic),
        ) => {
            output.text("Activated abilities of enchanted ");
            output.token(RulesTextToken::CardType(card_type, TermCase::Lowercase));
            output.text(" cost ");
            output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
                generic,
            )));
            output.text(" more to activate.");
        }
        (
            StaticObjectRelation::Any,
            Some(color),
            crate::StaticActivatedAbilityTargetRelation::Any,
            crate::StaticActivatedAbilityFilter::Any,
            crate::StaticGenericCostModification::Increase(generic),
        ) => {
            output.text("Activated abilities of ");
            output.token(RulesTextToken::Color(color, TermCase::Lowercase));
            output.text(" ");
            output.token(RulesTextToken::CardType(card_type, TermCase::Lowercase));
            output.text("s cost ");
            output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
                generic,
            )));
            output.text(" more to activate.");
        }
        (
            StaticObjectRelation::AttachedToSource,
            None,
            crate::StaticActivatedAbilityTargetRelation::Any,
            crate::StaticActivatedAbilityFilter::Any,
            crate::StaticGenericCostModification::Reduce {
                amount,
                minimum_total_mana,
            },
        ) => {
            output.text("Enchanted ");
            output.token(RulesTextToken::CardType(card_type, TermCase::Lowercase));
            output.text("'s activated abilities cost ");
            output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
                amount,
            )));
            output.text(
                " less to activate. This effect can't reduce the mana in that cost to less than ",
            );
            output.token(RulesTextToken::Number(NumberToken {
                expression: crate::NumberExpr::Constant(i64::from(minimum_total_mana)),
                style: NumberStyle::Word,
            }));
            output.text(" mana.");
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "supported activated-ability cost modifier wording",
            ));
        }
    }
    Ok(())
}
