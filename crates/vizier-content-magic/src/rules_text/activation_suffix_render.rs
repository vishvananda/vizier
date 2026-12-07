use super::{
    ability_source::AbilitySource,
    fragments::{TokenBuilder, number, object_subject},
    token::{NumberStyle, RulesTextToken},
};
use crate::{ActivationAuthority, ActivationTiming, ActivationTracking, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    activation: &crate::ActivationDefinition,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    if activation.authority == ActivationAuthority::OpponentsOfSourceController
        && activation.timing == ActivationTiming::Sorcery
        && activation.tracking == ActivationTracking::None
        && activation.conditions.is_empty()
        && activation.mana_spend_restrictions.is_empty()
    {
        output.text(" Only your opponents may activate this ability and only as a sorcery.");
        return output.finish();
    }
    if activation.timing == ActivationTiming::during_step(crate::TriggerStep::Upkeep, false)
        && activation.tracking == ActivationTracking::None
        && activation.authority == ActivationAuthority::AnyPlayer
        && activation.conditions.is_empty()
        && activation.mana_spend_restrictions.is_empty()
    {
        output.text(" Any player may activate this ability but only during any upkeep step.");
        return output.finish();
    }
    if activation.conditions.as_slice()
        == [crate::ActivationCondition {
            value: crate::ActivationConditionValue::AttachedObjectIsWhite,
            comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
            operand: 1,
        }]
        && activation.tracking == ActivationTracking::OnceEachTurn
        && activation.timing == ActivationTiming::Any
    {
        output.text(
            " Activate only if enchanted creature is white and untapped and only once each turn.",
        );
        return output.finish();
    }
    let boast = super::boast_render::is_boast(activation);
    let ordered_graveyard_condition = activation.conditions.as_slice()
        == [crate::ActivationCondition {
            value: crate::ActivationConditionValue::CreatureCardsAboveSource,
            comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
            operand: 3,
        }]
        && activation.timing == ActivationTiming::during_step(crate::TriggerStep::Upkeep, true)
        && activation.tracking == ActivationTracking::None;
    let blocked_source_limit = activation.conditions.as_slice()
        == [crate::ActivationCondition {
            value: crate::ActivationConditionValue::SourceIsBlocked,
            comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
            operand: 1,
        }]
        && activation.timing
            == ActivationTiming::during_step(crate::TriggerStep::DeclareBlockers, false)
        && activation.tracking == ActivationTracking::OnceEachTurn;
    let snow_condition = (activation.conditions.len() == 1)
        .then(|| activation.conditions[0])
        .filter(|condition| {
            matches!(
                condition.value,
                crate::ActivationConditionValue::ActivatorControlsSnowLand
                    | crate::ActivationConditionValue::ActivatorControlsSnowMountain
                    | crate::ActivationConditionValue::DefendingPlayerControlsSnowLand
            )
        });
    let rendered_snow_condition = snow_condition.is_some_and(|condition| {
        super::activation_snow::append_activation_suffix(&mut output, activation, condition)
    });
    let counted_once = activation.tracking == ActivationTracking::OnceEachTurn
        && activation.timing == ActivationTiming::Any
        && matches!(
            activation.conditions.as_slice(),
            [crate::ActivationCondition {
                value: crate::ActivationConditionValue::ActivatorObjectCount(_),
                ..
            }]
        );
    if blocked_source_limit {
        output.text(" Activate only during the declare blockers step, only if at least one creature is blocking ");
        output.extend(object_subject(catalog, face, false));
        output.text(", and only once each turn.");
    } else if !ordered_graveyard_condition && !rendered_snow_condition && !counted_once {
        super::boast_render::append_timing(&mut output, catalog, face, activation);
    }
    for condition in &activation.conditions {
        if super::activation_count_render::append(&mut output, *condition, counted_once) {
            continue;
        }
        if condition.value == crate::ActivationConditionValue::SourceAttackedThisTurn {
            if !boast {
                output.text(" Activate only if this creature attacked this turn.");
            }
            continue;
        }
        if condition.value == crate::ActivationConditionValue::ActivatorHasCitysBlessing {
            output.text(" Activate only if you have the city's blessing.");
            continue;
        }
        if condition.value == crate::ActivationConditionValue::AttachedObjectIsWhite {
            output.text(" Activate only if enchanted creature is white.");
            continue;
        }
        if let crate::ActivationConditionValue::ActivatorGraveyardSubtype(subtype) = condition.value
        {
            output.text(" Activate only if there is ");
            output.text(
                catalog
                    .registries
                    .subtypes
                    .get(subtype)
                    .map_or("a ", |name| {
                        super::fragments::indefinite_article_for_text(&name.external_id)
                    }),
            );
            output.token(super::token::RulesTextToken::Subtype(
                subtype,
                super::token::TermCase::Canonical,
            ));
            output.text(" card in your graveyard.");
            continue;
        }
        if blocked_source_limit || rendered_snow_condition {
            continue;
        }
        if super::activation_total_power::append_suffix(&mut output, *condition)
            || super::activation_distinct_power::append_suffix(&mut output, *condition)
        {
            continue;
        }
        if condition.value == crate::ActivationConditionValue::ActivatorControlsCreatureWithFlying {
            output.text(" Activate only if you control a creature with flying.");
            continue;
        }
        if let crate::ActivationConditionValue::ActivatorControlsCreaturePowerAtLeast(threshold) =
            condition.value
        {
            output.text(format!(
                " Activate only if you control a creature with power {threshold} or greater."
            ));
            continue;
        }
        if ordered_graveyard_condition {
            output.text(
                " Activate only during your upkeep and only if three or more creature cards are above this card.",
            );
            continue;
        }
        if let crate::ActivationConditionValue::SourceCounterCount(counter) = condition.value {
            output.text(" Activate only if there are no ");
            output.text(crate::rules_text::token::counter_text(counter));
            output.text("s on this artifact.");
            continue;
        }
        if matches!(
            condition.value,
            crate::ActivationConditionValue::ActivatorControlsSnowLand
                | crate::ActivationConditionValue::ActivatorControlsSnowMountain
                | crate::ActivationConditionValue::DefendingPlayerControlsSnowLand
        ) {
            output.text(" Activate only if ");
            super::activation_snow::append_condition_body(&mut output, *condition);
            output.text(".");
            continue;
        }
        if condition.value == crate::ActivationConditionValue::ActivatorHandSize
            && condition.comparison == vizier_rules::IntegerComparison::Equal
            && condition.operand == 0
        {
            output.text(" Activate only if you have no cards in hand.");
            continue;
        }
        output.text(" Activate only if you have ");
        output.text(match condition.comparison {
            vizier_rules::IntegerComparison::Equal => "exactly ",
            vizier_rules::IntegerComparison::NotEqual => "not exactly ",
            vizier_rules::IntegerComparison::LessThan => "fewer than ",
            vizier_rules::IntegerComparison::LessThanOrEqual => "no more than ",
            vizier_rules::IntegerComparison::GreaterThan => "more than ",
            vizier_rules::IntegerComparison::GreaterThanOrEqual => "at least ",
        });
        output.token(number(condition.operand, NumberStyle::Word));
        match condition.value {
            crate::ActivationConditionValue::ActivatorHandSize => {
                output.text(if condition.operand == 1 {
                    " card in hand."
                } else {
                    " cards in hand."
                });
            }
            crate::ActivationConditionValue::CreatureCardsAboveSource => {
                output.text(" creature cards above this card.");
            }
            crate::ActivationConditionValue::ActivatorGraveyardSubtype(_)
            | crate::ActivationConditionValue::SourceClassLevel
            | crate::ActivationConditionValue::SourceIsBlocked
            | crate::ActivationConditionValue::SourceAttackedThisTurn
            | crate::ActivationConditionValue::SourceCounterCount(_)
            | crate::ActivationConditionValue::ActivatorControlsCreaturePowerAtLeast(_)
            | crate::ActivationConditionValue::ActivatorControlsCreatureWithFlying
            | crate::ActivationConditionValue::ActivatorCreatureTotalPower
            | crate::ActivationConditionValue::ActivatorDistinctCreaturePowerCount
            | crate::ActivationConditionValue::ActivatorControlsSnowLand
            | crate::ActivationConditionValue::ActivatorControlsSnowMountain
            | crate::ActivationConditionValue::DefendingPlayerControlsSnowLand
            | crate::ActivationConditionValue::AttachedObjectIsWhite
            | crate::ActivationConditionValue::ActivatorHasCitysBlessing
            | crate::ActivationConditionValue::ActivatorObjectCount(_) => unreachable!(),
        }
    }
    append_mana_spend_restrictions(&mut output, catalog, &activation.mana_spend_restrictions);
    if activation.authority == ActivationAuthority::SourceOwner {
        output.text(" Only ");
        output.extend(object_subject(catalog, face, false));
        output.text("'s owner may activate this ability.");
    } else if activation.authority == ActivationAuthority::AttachedController {
        output.text(" Only the controller of the enchanted creature may activate this ability.");
    } else if activation.authority == ActivationAuthority::AnyPlayer {
        output.text(" Any player may activate this ability.");
    } else if activation.authority == ActivationAuthority::OpponentsOfSourceController {
        output.text(" Only your opponents may activate this ability.");
    }
    output.finish()
}

fn append_mana_spend_restrictions(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    restrictions: &[crate::ManaSpendRestrictionDefinition],
) {
    for restriction in restrictions {
        match restriction {
            crate::ManaSpendRestrictionDefinition::CastSpellWithCardType(card_type) => {
                let card_type = catalog
                    .registries
                    .card_types
                    .get(*card_type)
                    .map_or("unsupported", |entry| entry.external_id.as_str());
                output.text(" Spend this mana only to cast ");
                output.text(card_type.to_ascii_lowercase());
                output.text(" spells.");
            }
            crate::ManaSpendRestrictionDefinition::ActivateAbilityOfCardType(card_type) => {
                let card_type = catalog
                    .registries
                    .card_types
                    .get(*card_type)
                    .map_or("unsupported", |entry| entry.external_id.as_str());
                output.text(" Spend this mana only to activate abilities of ");
                output.text(card_type.to_ascii_lowercase());
                output.text("s.");
            }
            crate::ManaSpendRestrictionDefinition::CastSpellWithCardTypeOrNonSpellCosts(
                card_type,
            ) => {
                let kind = catalog
                    .registries
                    .card_types
                    .get(*card_type)
                    .map_or("unsupported", |entry| entry.external_id.as_str());
                output.text(" This mana can't be spent to cast non");
                output.text(kind.to_ascii_lowercase());
                output.text(" spells.");
            }
            crate::ManaSpendRestrictionDefinition::PayCumulativeUpkeep => {
                output.text(" Spend this mana only to pay cumulative upkeep costs.");
            }
            crate::ManaSpendRestrictionDefinition::ActivateAbility => {
                output.text(" Spend this mana only to activate abilities.");
            }
            crate::ManaSpendRestrictionDefinition::NotForGenericCosts => {
                output.text(" This mana can't be spent to pay generic mana costs.");
            }
            crate::ManaSpendRestrictionDefinition::CastEquipmentOrActivateEquip => {
                output.text(" Spend this mana only to cast an Equipment spell or activate an equip ability.");
            }
            crate::ManaSpendRestrictionDefinition::CastAnySpell => {
                output.text(" Spend this mana only to cast spells.");
            }
        }
    }
}
