use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, PermanentSetCondition,
    PermanentSetPredicate, PermanentSetQuantifier, StaticDamageCondition, StaticDamageOutcome,
    StaticDamageRecipient, StaticDamageSource, StaticObjectRelation, StaticOperation,
    StaticRestriction,
};

use super::super::fragments::{TokenBuilder, attached_target_card_type};
use super::super::token::{RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    let mechanic = catalog.registries.mechanics.get(ability.mechanic)?;
    Some(match mechanic.external_id.as_str() {
        "continuous.attached_enchantment_keyword" => render_keyword(catalog, face, ability),
        "continuous.attached_enchantment_damage_prevention" => {
            render_damage_prevention(catalog, face, ability)
        }
        _ => return None,
    })
}

pub(super) fn render_keyword(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    require_attached_object(ability)?;
    let creature = attached_creature(catalog, face)?;
    let enchantment = catalog.registries.card_types.id_for("Enchantment").ok_or(
        RulesTextErrorKind::MissingSemanticToken(crate::SemanticTokenKind::CardType),
    )?;
    let [contribution] = ability.static_contributions.as_slice() else {
        return Err(invalid("one attached keyword contribution"));
    };
    let program = catalog
        .program(contribution.program)
        .ok_or(invalid("registered attached keyword contribution"))?;
    let StaticOperation::GrantSelectedKeyword(keyword) = crate::decode_static_operation(program)
        .map_err(|_| invalid("attached keyword contribution"))?
    else {
        return Err(invalid("attached keyword contribution"));
    };
    if !is_attached_enchantment_condition(contribution.condition.as_ref(), enchantment, false)
        || !is_attached_creature_selector(&contribution.selector, creature)
    {
        return Err(invalid("attached keyword enchantment branch"));
    }

    let mut output = TokenBuilder::default();
    output.text("Enchanted ");
    output.token(RulesTextToken::CardType(creature, TermCase::Lowercase));
    output.text(" has ");
    super::super::static_selected_render::append_keywords(&mut output, catalog, &[keyword])?;
    output.text(" as long as it's an enchantment.");
    Ok(output.finish())
}

pub(super) fn render_damage_prevention(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    require_attached_object(ability)?;
    let creature = attached_creature(catalog, face)?;
    if !ability.static_contributions.is_empty() {
        return Err(invalid("unselected attached damage restriction"));
    }
    let [program_id] = ability.programs.continuous.as_slice() else {
        return Err(invalid("one attached damage prevention program"));
    };
    let program = catalog
        .program(*program_id)
        .ok_or(invalid("registered attached damage prevention program"))?;
    if crate::decode_static_restriction(program)
        != Ok(StaticRestriction::DamageInterception {
            source: StaticDamageSource::AttachedObject,
            recipient: StaticDamageRecipient::All,
            condition: StaticDamageCondition::AttachedObjectNotEnchantment,
            outcome: StaticDamageOutcome::Prevent,
        })
    {
        return Err(invalid("attached damage prevention restriction"));
    }

    let mut output = TokenBuilder::default();
    output.text("Otherwise, prevent all damage that would be dealt by enchanted ");
    output.token(RulesTextToken::CardType(creature, TermCase::Lowercase));
    output.text(".");
    Ok(output.finish())
}

fn require_attached_object(ability: &AbilityDefinition) -> Result<(), RulesTextErrorKind> {
    if ability
        .traits
        .contains(&crate::AbilityTrait::UsesAttachedObject)
    {
        Ok(())
    } else {
        Err(invalid("attached damage ability trait"))
    }
}

fn attached_creature(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
) -> Result<crate::CardTypeId, RulesTextErrorKind> {
    let creature = attached_target_card_type(catalog, face)?;
    if Some(creature) == catalog.registries.card_types.id_for("Creature") {
        Ok(creature)
    } else {
        Err(invalid("attached damage Aura target type"))
    }
}

fn is_attached_enchantment_condition(
    condition: Option<&PermanentSetCondition>,
    enchantment: crate::CardTypeId,
    negated: bool,
) -> bool {
    condition.is_some_and(|condition| {
        condition.negated == negated
            && condition.predicate == PermanentSetPredicate::default()
            && condition.quantifier
                == PermanentSetQuantifier::AttachedObjectHasCardType(enchantment)
    })
}

fn is_attached_creature_selector(
    selector: &crate::StaticSelectorDefinition,
    creature: crate::CardTypeId,
) -> bool {
    selector.permanent_types == [creature]
        && selector.excluded_permanent_types.is_empty()
        && selector.subtypes.is_empty()
        && selector.supertype.is_none()
        && selector.color.is_none()
        && !selector.color_negated
        && selector.controller == crate::StaticControllerScope::Any
        && selector.tapped.is_none()
        && selector.source_tapped.is_none()
        && selector.object_filter.is_none()
        && selector.predicate.is_none()
        && !selector.attacking
        && !selector.blocking
        && selector.object_relation == StaticObjectRelation::AttachedToSource
}

fn invalid(shape: &'static str) -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(shape)
}
