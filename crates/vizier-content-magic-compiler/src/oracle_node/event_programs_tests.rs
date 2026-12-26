//! Life gain that a rule turns into the same loss (rule 614.1a), and a draw
//! rule that leaves the first draw of a draw step.

fn compiled(text: &str) -> (super::CompilePath, Result<crate::CompiledCard, String>) {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"51b114cd-c174-4d74-a854-07c68b41fc9d", "name":"Generic Remedy",
        "layout":"normal", "mana_cost":"{2}{B}", "type_line":"Enchantment",
        "oracle_text": text,
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    (path, result.map_err(|error| format!("{error:?}")))
}

#[test]
fn an_opponents_gain_becomes_the_same_loss() {
    let (path, result) =
        compiled("If an opponent would gain life, that player loses that much life instead.");
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let [rule] = card.abilities.as_slice() else {
        panic!("one ability");
    };
    assert_eq!(
        crate::decode_static_restriction(&rule.program),
        Ok(crate::StaticRestriction::ReplaceLifeGain {
            each_player: false,
            loses: true,
            own_effect: false
        })
    );
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn another_loser_or_amount_is_refused() {
    for text in [
        // Another player loses.
        "If an opponent would gain life, you lose that much life instead.",
        // Another amount.
        "If an opponent would gain life, that player loses 1 life instead.",
        // The gain stays and a loss is added.
        "If an opponent would gain life, that player gains that much life and loses that much life instead.",
    ] {
        let (_, result) = compiled(text);
        assert!(result.is_err(), "{text}");
    }
}

#[test]
fn a_draw_rule_can_leave_the_first_draw_of_a_draw_step() {
    for (text, except_first_in_draw_step) in [
        (
            "If you would draw a card except the first one you draw in each of your draw steps, draw two cards instead.",
            true,
        ),
        ("If you would draw a card, draw two cards instead.", false),
    ] {
        let (path, result) = compiled(text);
        assert_eq!(path, super::CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let [ability] = card.abilities.as_slice() else {
            panic!("one ability");
        };
        assert_eq!(
            crate::decode_static_restriction(&ability.program),
            Ok(crate::StaticRestriction::DrawRule(Box::new(
                vizier_rules::DrawRule {
                    players: vizier_rules::ProtectedPlayers::Controller,
                    optional: false,
                    except_first_in_draw_step,
                    first_each_turn: false,
                    steps: vec![vizier_rules::DrawRuleStep::Draw { count: 2 }],
                }
            )))
        );
    }
}
