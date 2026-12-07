//! Self-attack trigger with an intervening controller hand-size condition.

use crate::{AbilityAst, EffectCondition, TriggerConditionSpec};

pub(crate) fn attack_pump(
    minimum: u32,
    power: crate::NumberExpr,
    toughness: crate::NumberExpr,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut ast =
        crate::compiler_triggers::source_combat_pump::source_attack_pump(power, toughness);
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    trigger.intervening_condition = Some(TriggerConditionSpec::All(vec![
        EffectCondition::SourceControllerHandSizeAtLeast(minimum),
    ]));
    Some((
        ast,
        "trigger.source_attacks_hand_size_pump",
        "trigger.source_attacks_hand_size_pump",
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectCondition, TriggerConditionSpec};

    pub(crate) fn attaches_the_intervening_hand_size_condition_to_the_attack_trigger() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "Whenever this creature attacks, if you have ten or more cards in hand, it gets +10/+10 until end of turn.",
            "Creature — Demon",
        );
        let ast = &card.abilities[0].ast;
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = ast
        else {
            panic!("triggered ability");
        };
        assert_eq!(effects.len(), 1);
        assert_eq!(
            trigger.intervening_condition,
            Some(TriggerConditionSpec::All(vec![
                EffectCondition::SourceControllerHandSizeAtLeast(10),
            ]))
        );
    }
}
