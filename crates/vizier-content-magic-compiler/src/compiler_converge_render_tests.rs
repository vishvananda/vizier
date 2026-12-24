use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
    ruleset_for_cards,
};

// Recipient impact: compiler_converge and rules_text/converge_render preserve
// the existing payment query, entry replacement, token and discard actions;
// Positive set.ZNR.springmantle-cleric
// and set.MH2.sweep-the-skies exercise counters and tokens; negative
// foundation.converge.entry_colorless and
// foundation.converge.flying_tokens_reject_ground_blocker cover the limits.
// Initial views, payment suspension, stack/zone changes and resolution still
// need recipient proof: PlayerView support remains unverified by this native
// compiler and compliance evidence.
pub(crate) fn assert_rendering_preserves_ability_word_presence() {
    let ruleset = default_ruleset().expect("ruleset");
    for (type_line, body, is_token_case) in [
        (
            "Creature — Elf Cleric",
            "This creature enters with a +1/+1 counter on it for each color of mana spent to cast it.",
            false,
        ),
        (
            "Sorcery",
            "Create a 1/1 colorless Thopter artifact creature token with flying for each color of mana spent to cast this spell.",
            true,
        ),
        (
            "Sorcery",
            "Target player discards X cards, where X is the number of colors of mana spent to cast this spell.",
            false,
        ),
    ] {
        for has_ability_word in [false, true] {
            let oracle_text = if has_ability_word {
                format!("Converge — {body}")
            } else {
                body.to_owned()
            };
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000c101",
                "name": "Generic Paid Colors",
                "layout": "normal",
                "mana_cost": "{4}{G}",
                "type_line": type_line,
                "power": "2",
                "toughness": "3",
                "oracle_text": oracle_text,
                "keywords": if has_ability_word { vec!["Converge"] } else { vec![] },
            })
            .to_string();
            let compiled = compile_json_line(&source, &ruleset).expect("compile card");
            if is_token_case {
                use vizier_rules::{Operation, ProposalKind, QueryKind};
                let ability = &compiled.abilities[0];
                assert!(crate::catalog_builder::display::is_node_lowered(ability));
                assert!(
                    matches!(ability.program.operations.as_slice(), [
                    Operation::Query { kind: QueryKind::SpellManaColorsSpent, out, inputs: payment },
                    Operation::ProposeEvent { kind: ProposalKind::CreateToken, inputs },
                    Operation::Return,
                ] if payment.is_empty() && inputs[2] == *out),
                    "{:?}",
                    ability.program
                );
            }
            let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let evidence =
                crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
            let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), oracle_text);
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
            let decoded = crate::load_cardpack(&bytes).expect("decoded artifact");
            assert_eq!(decoded.catalog.programs, catalog.programs);
            let report = RulesTextRenderer::new(&decoded.catalog, ReminderPolicy::None)
                .render_card(decoded.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&decoded.catalog).unwrap(), oracle_text);
            assert_eq!(
                crate::encode_cardpack(&decoded).expect("encoded artifact"),
                bytes
            );
        }
    }
}
