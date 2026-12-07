use crate::{AbilityAst, EffectSpec, StaticPermanentSelector};

type ParsedClause = (AbilityAst, &'static str, &'static str);

pub(crate) fn grant_poisonous(selector: StaticPermanentSelector, amount: u32) -> ParsedClause {
    (
        AbilityAst::StaticGrantAbility {
            condition: None,
            selector,
            granted: Box::new(crate::compiler_triggers::damage_trigger_ast(
                crate::TriggerSubject::SourceCombatDamage,
                Some(crate::TargetSpecPredicate::Player),
                EffectSpec::TriggerPlayerChange {
                    effect: crate::TriggerEffect::PutCounterOnPlayer {
                        counter: crate::CounterKind::Poison,
                        amount,
                    },
                },
            )),
            granted_syntax: "trigger.source_damages_player_counter",
            granted_mechanic: "trigger.source_damages_player_counter",
            granted_ability_ordinal: 0,
        },
        "static.selected_permanent_grant_poisonous",
        "continuous.grant_ability",
    )
}
