use crate::{
    AbilityDefId, AbilityKind, DefinitionCatalog, ManaColor, PermanentSetColor,
    PermanentSetController, PermanentSetQuantifier, StaticContribution, StaticObjectRelation,
    StaticOperation, decode_static_operation,
};

use super::token::TermCase;
use super::{RulesTextBlock, RulesTextBlockSource, RulesTextToken};

fn granted_keyword(
    catalog: &DefinitionCatalog,
    id: AbilityDefId,
) -> Option<(&StaticContribution, ManaColor, crate::GrantedKeyword)> {
    let ability = catalog.ability(id)?;
    if ability.kind != AbilityKind::Static {
        return None;
    }
    let [contribution] = ability.static_contributions.as_slice() else {
        return None;
    };
    let condition = contribution.condition.as_ref()?;
    if contribution.selector.object_relation != StaticObjectRelation::AttachedToSource
        || condition.negated
        || condition.quantifier != PermanentSetQuantifier::AnyPermanent
        || condition.predicate.controller != Some(PermanentSetController::SourceController)
        || !condition.predicate.card_types.is_empty()
        || !condition.predicate.required_supertypes.is_empty()
        || !condition.predicate.required_subtypes.is_empty()
        || !condition.predicate.excluded_subtypes.is_empty()
        || condition.predicate.nontoken
        || condition.predicate.original_expansion.is_some()
        || condition.predicate.exclude_source
        || condition.predicate.attached_basic_land_type.is_some()
        || condition.predicate.source_controller_turn.is_some()
    {
        return None;
    }
    let color = match condition.predicate.color? {
        PermanentSetColor::Constant(color) => color,
        PermanentSetColor::SourceChosenColor { .. } | PermanentSetColor::AnyOfTwo(_, _) => {
            return None;
        }
    };
    if !matches!(
        color,
        ManaColor::White | ManaColor::Blue | ManaColor::Black | ManaColor::Red | ManaColor::Green
    ) {
        return None;
    }
    let program = catalog.program(contribution.program)?;
    let StaticOperation::GrantSelectedKeyword(keyword) = decode_static_operation(program).ok()?
    else {
        return None;
    };
    Some((contribution, color, keyword))
}

pub(super) fn render_group(
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
) -> Option<RulesTextBlock> {
    let [first, second] = ids else {
        return None;
    };
    let (first_contribution, first_color, first_keyword) = granted_keyword(catalog, *first)?;
    let (second_contribution, second_color, second_keyword) = granted_keyword(catalog, *second)?;
    let first_ability = catalog.ability(*first)?;
    let second_ability = catalog.ability(*second)?;
    if first_ability.owner != second_ability.owner
        || first_contribution.selector != second_contribution.selector
        || first_keyword != second_keyword
        || first_color == second_color
    {
        return None;
    }
    let creature = catalog.registries.card_types.id_for("Creature")?;
    if first_contribution.selector.permanent_types != [creature] {
        return None;
    }
    let keyword = catalog
        .registries
        .keywords
        .id_for(first_keyword.oracle_name())?;
    let (mut tokens, _) =
        super::static_render::static_subject(catalog, Some(&first_contribution.selector), true)
            .ok()?;
    tokens.extend([
        RulesTextToken::Text(" has ".to_owned()),
        RulesTextToken::Keyword(keyword, TermCase::Lowercase),
        RulesTextToken::Text(format!(
            " as long as you control a {} or {} permanent.",
            crate::color_name(first_color),
            crate::color_name(second_color),
        )),
    ]);
    Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens,
    })
}
