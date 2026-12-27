use super::{
    ability_source::AbilitySource,
    fragments::{TokenBuilder, number, object_subject},
    token::{NumberStyle, RulesTextToken},
};
use crate::{ActivationAuthority, ActivationTiming, ActivationTracking, DefinitionCatalog};

#[path = "activation_suffix_mana_spend.rs"]
mod mana_spend;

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
        if super::activation_count_render::append(&mut output, catalog, *condition, counted_once) {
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
            output.text(" Activate only if ");
            if condition.comparison == vizier_rules::IntegerComparison::Equal
                && condition.operand == 0
            {
                output.text("there are no ");
                output.text(crate::rules_text::token::counter_text(counter));
                output.text("s on ");
                output.extend(object_subject(catalog, face, false));
            } else {
                output.extend(object_subject(catalog, face, false));
                output.text(" has ");
                append_bound(&mut output, *condition);
                output.text(" ");
                output.text(crate::rules_text::token::counter_text(counter));
                if condition.operand != 1 {
                    output.text("s");
                }
            }
            output.text(".");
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
        match condition.value {
            crate::ActivationConditionValue::AbilityConditionProgram => {
                output.text(" Activate only if its condition is met.");
            }
            crate::ActivationConditionValue::SourcePower => {
                output.text(" Activate only if this creature has power ");
                output.token(number(condition.operand, NumberStyle::Digits));
                output.text(" or greater.");
            }
            crate::ActivationConditionValue::SourceIsAttacking => {
                output.text(" Activate only if this creature is attacking.");
            }
            crate::ActivationConditionValue::CreaturesDiedThisTurn => {
                output.text(" Activate only if a creature died this turn.");
            }
            crate::ActivationConditionValue::ActivatorAttackedThisTurn => {
                output.text(" Activate only if you attacked this turn.");
            }
            crate::ActivationConditionValue::ActivatorGraveyardCardTypes => {
                output.text(" Activate only if there are ");
                append_bound(&mut output, *condition);
                output.text(" card types among cards in your graveyard.");
            }
            crate::ActivationConditionValue::MaximumOpponentPoison => {
                output.text(" Activate only if an opponent has ");
                append_bound(&mut output, *condition);
                output.text(" poison counters.");
            }
            crate::ActivationConditionValue::ActivatorSpellsCastThisTurn(qualifier) => {
                use crate::SpellCastQualifier as Q;
                output.text(" Activate only if you've cast ");
                append_bound(&mut output, *condition);
                let singular = condition.operand == 1;
                output.text(match qualifier {
                    None | Some(Q::ManaCostContainsX) => "",
                    Some(Q::Noncreature) => " noncreature",
                    Some(Q::Instant) => " instant",
                    Some(Q::InstantOrSorcery) => " instant or sorcery",
                    Some(Q::Enchantment) => " enchantment",
                    Some(Q::Multicolored) => " multicolored",
                });
                output.text(if singular { " spell" } else { " spells" });
                if qualifier == Some(Q::ManaCostContainsX) {
                    output.text(if singular {
                        " with X in its mana cost"
                    } else {
                        " with X in their mana costs"
                    });
                }
                output.text(" this turn.");
            }
            crate::ActivationConditionValue::ActivatorHandSize => {
                output.text(" Activate only if you have ");
                append_bound(&mut output, *condition);
                output.text(if condition.operand == 1 {
                    " card in hand."
                } else {
                    " cards in hand."
                });
            }
            crate::ActivationConditionValue::CreatureCardsAboveSource => {
                output.text(" Activate only if you have ");
                append_bound(&mut output, *condition);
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
    if let Some(adjustment) = activation.cost_adjustment {
        append_cost_adjustment(&mut output, adjustment);
    }
    output.finish()
}

fn append_cost_adjustment(output: &mut TokenBuilder, adjustment: crate::ActivationCostAdjustment) {
    output.text(" This ability costs ");
    if adjustment.per > 0 {
        output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
            adjustment.per,
        )));
    }
    if let Some(colored) = adjustment.colored {
        let kinds = [
            crate::ManaKind::White,
            crate::ManaKind::Blue,
            crate::ManaKind::Black,
            crate::ManaKind::Red,
            crate::ManaKind::Green,
        ];
        for (kind, units) in kinds.into_iter().zip(colored.units) {
            for _ in 0..units {
                output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(kind)));
            }
        }
    }
    output.text(match adjustment.direction {
        crate::ActivationCostDirection::Increase => " more to activate",
        crate::ActivationCostDirection::Reduction => " less to activate",
    });
    output.text(match adjustment.count {
        crate::ActivationCostCount::Condition => " if its condition is met.",
        crate::ActivationCostCount::Register(_) => " for each one it counts.",
        crate::ActivationCostCount::OfTarget(crate::ActivationTargetNumber::Power) => {
            " for each point of the target's power."
        }
        crate::ActivationCostCount::OfTarget(crate::ActivationTargetNumber::ColorCount) => {
            " for each color of the target."
        }
        crate::ActivationCostCount::OfTarget(crate::ActivationTargetNumber::Counters(_)) => {
            " for each "
        }
    });
    if let crate::ActivationCostCount::OfTarget(crate::ActivationTargetNumber::Counters(counter)) =
        adjustment.count
    {
        output.text(super::token::counter_text(counter));
        output.text(" counter on the target.");
    }
}

fn append_mana_spend_restrictions(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    restrictions: &[crate::ManaSpendRestrictionDefinition],
) {
    // All terms together are one predicate and print one sentence, before
    // what the mana does to what it pays for.
    let mut terms = Vec::new();
    let mut riders = Vec::new();
    for restriction in restrictions {
        match restriction {
            crate::ManaSpendRestrictionDefinition::NotForGenericCosts => {
                output.text(" This mana can't be spent to pay generic mana costs.");
            }
            crate::ManaSpendRestrictionDefinition::Term(term) => terms.push(*term),
            crate::ManaSpendRestrictionDefinition::Rider(rider) => riders.push(*rider),
            // A note on a unit of mana, which no ability prints.
            crate::ManaSpendRestrictionDefinition::ProducedBy(_) => {}
        }
    }
    if !terms.is_empty() {
        mana_spend::append(output, catalog, &terms);
    }
    for rider in riders {
        let wording = rider.wording(&catalog.registries);
        output.text(format!(
            " Rider: {}.",
            wording.as_deref().unwrap_or("unsupported")
        ));
    }
}

fn append_bound(output: &mut TokenBuilder, condition: crate::ActivationCondition) {
    output.text(match condition.comparison {
        vizier_rules::IntegerComparison::Equal => "exactly ",
        vizier_rules::IntegerComparison::NotEqual => "not exactly ",
        vizier_rules::IntegerComparison::LessThan => "fewer than ",
        vizier_rules::IntegerComparison::LessThanOrEqual => "no more than ",
        vizier_rules::IntegerComparison::GreaterThan => "more than ",
        vizier_rules::IntegerComparison::GreaterThanOrEqual => "at least ",
    });
    output.token(number(condition.operand, NumberStyle::Word));
}
