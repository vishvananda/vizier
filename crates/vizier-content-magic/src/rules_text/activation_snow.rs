use super::fragments::TokenBuilder;
use super::token::{NumberStyle, NumberToken, RulesTextToken};
use crate::{
    ActivationCondition, ActivationConditionValue, ActivationDefinition, ActivationTiming,
    ActivationTracking, NumberExpr,
};

pub(super) fn append_activation_suffix(
    output: &mut TokenBuilder,
    activation: &ActivationDefinition,
    condition: ActivationCondition,
) -> bool {
    if activation.timing == ActivationTiming::Combat
        && activation.tracking == ActivationTracking::None
    {
        output.text(" Activate only during combat and only if ");
        append_condition_body(output, condition);
        output.text(".");
        return true;
    }
    if activation.timing == ActivationTiming::Any
        && activation.tracking == ActivationTracking::OncePerObject
    {
        output.text(" Activate only once and only if ");
        append_condition_body(output, condition);
        output.text(".");
        return true;
    }
    if activation.timing == ActivationTiming::Any && activation.tracking == ActivationTracking::None
    {
        output.text(" Activate only if ");
        append_condition_body(output, condition);
        output.text(".");
        return true;
    }
    false
}

pub(super) fn append_condition_body(output: &mut TokenBuilder, condition: ActivationCondition) {
    let (subject, mountain) = match condition.value {
        ActivationConditionValue::ActivatorControlsSnowLand => ("you", false),
        ActivationConditionValue::ActivatorControlsSnowMountain => ("you", true),
        ActivationConditionValue::DefendingPlayerControlsSnowLand => ("defending player", false),
        _ => unreachable!("snow activation condition renderer"),
    };
    let noun = if mountain {
        "snow Mountains"
    } else {
        "snow lands"
    };
    let verb = if subject == "you" {
        " control "
    } else {
        " controls "
    };
    if condition.comparison == vizier_rules::IntegerComparison::Equal && condition.operand == 0 {
        output.text(subject);
        output.text(verb);
        output.text("no ");
        output.text(noun);
        return;
    }
    if condition.comparison == vizier_rules::IntegerComparison::GreaterThanOrEqual
        && condition.operand == 1
    {
        output.text(subject);
        output.text(verb);
        output.text(if mountain {
            "a snow Mountain"
        } else {
            "a snow land"
        });
        return;
    }
    output.text(subject);
    output.text(verb);
    output.text(match condition.comparison {
        vizier_rules::IntegerComparison::Equal => "exactly ",
        vizier_rules::IntegerComparison::NotEqual => "not exactly ",
        vizier_rules::IntegerComparison::LessThan => "fewer than ",
        vizier_rules::IntegerComparison::LessThanOrEqual => "no more than ",
        vizier_rules::IntegerComparison::GreaterThan => "more than ",
        vizier_rules::IntegerComparison::GreaterThanOrEqual => "at least ",
    });
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(condition.operand),
        style: NumberStyle::Word,
    }));
    output.text(" ");
    output.text(noun);
}
