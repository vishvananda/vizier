//! Variable casualty retains the ordinary cast election and typed spell-copy owner.
use crate::{AbilityAst, EffectSpec, SpellCopySpec, TriggerConditionSpec};

pub(super) fn variable(copy_with_loyalty: bool) -> (AbilityAst, &'static str, &'static str) {
    let (mut ast, syntax, mechanic) = super::compiler_casualty::casualty(0);
    let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = &mut ast
    else {
        unreachable!("casualty is a cast trigger");
    };
    trigger.intervening_condition = Some(TriggerConditionSpec::SourceCasualtyVariablePaid);
    if copy_with_loyalty {
        *effects = vec![EffectSpec::CopyTargetSpell(
            SpellCopySpec::SourceOnceWithLoyaltyX,
        )];
    }
    (ast, syntax, mechanic)
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn variable_cost_copy_exceptions_roundtrip() {
        let rules = crate::default_ruleset().unwrap();
        for text in [
            "Casualty X. The copy isn't legendary and has starting loyalty X.\n+1: Each opponent loses 2 life unless they discard a card. If you control a Demon or Devil, you gain 2 life.\n−2: Create a 1/1 red Devil creature token with \"When this token dies, it deals 1 damage to any target.\"\n−7: Target player draws seven cards and loses 7 life.",
            "Casualty X\nYou gain 3 life.",
            "Casualty X. The copy isn't legendary and has starting loyalty X.\n+1: You gain 1 life.",
        ] {
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000015304", "name":"Generic Variable Sacrifice", "layout":"normal", "type_line":"Legendary Planeswalker", "loyalty":"3", "oracle_text":text,"keywords":["Casualty"]}).to_string();
            let compiled = crate::compile_json_line(&source, &rules).unwrap();
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            let report =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
        }
    }
}
