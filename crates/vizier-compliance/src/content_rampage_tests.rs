use super::local_card_input;
use crate::parse_input;
use vizier_protocol::vizier::test::compliance::v1 as proto;

fn input(ability: &str) -> String {
    r#"
compliance = 3;
id = "test.rampage_equivalence";
case = "local and Oracle Rampage share semantics";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {
  card @subject {
    name = "Generic Rampaging Creature";
    mana_cost = [colored red 1];
    colors = [red];
    types = [creature];
    power = 3;
    toughness = 3;
    abilities { static rampage 2; }
  }
}
state {}
actions {}
"#
    .replace("static rampage 2;", ability)
}

#[test]
fn rampage_local_and_oracle_inputs_share_semantics() {
    crate::haste_hexproof_packet_tests::rampage_ignores_first_blocker_and_expires();
    crate::haste_hexproof_packet_tests::rampage_scales_and_keeps_simultaneous_instances_independent(
    );

    let ruleset = vizier_content_magic::default_ruleset().unwrap();
    for amount in [1, 2, 3, 16] {
        let input =
            parse_input(&input(&format!("static rampage {amount};")), "rampage.mtg").unwrap();
        let local = local_card_input(&input.definitions[0])
            .unwrap()
            .compile(&ruleset)
            .unwrap();
        let oracle = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000186",
            "name": "Generic Rampaging Creature", "layout": "normal",
            "mana_cost": "{R}", "type_line": "Creature", "power": "3", "toughness": "3",
            "oracle_text": format!("Rampage {amount}"), "colors": ["R"], "keywords": ["Rampage"],
        })
        .to_string();
        let oracle = crate::oracle_fixture_compiler()
            .compile_json_line(&oracle, &ruleset)
            .unwrap();
        assert_eq!(local.abilities.len(), oracle.abilities.len());
        for (local, oracle) in local.abilities.iter().zip(&oracle.abilities) {
            // The structured compiler retains EffectSpec spelling. The node
            // path emits its grant and trigger directly into the programs.
            assert_eq!(local.spec.kind, oracle.spec.kind);
            assert_eq!(local.spec.active_zones, oracle.spec.active_zones);
            assert_eq!(local.program, oracle.program);
            assert_eq!(local.continuous_programs, oracle.continuous_programs);
        }
        for card in [local, oracle] {
            let linked =
                vizier_content_magic::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
                    .unwrap();
            let catalog = vizier_content_magic::build_catalog(vec![card], &linked).unwrap();
            let grant = catalog
                .abilities
                .iter()
                .find(|a| a.kind == vizier_content_magic::AbilityKind::Static)
                .unwrap();
            assert_eq!(
                vizier_content_magic::decode_rampage_keyword(&catalog, grant)
                    .unwrap()
                    .amount,
                amount
            );
            let report = vizier_content_magic::RulesTextRenderer::new(
                &catalog,
                vizier_content_magic::ReminderPolicy::None,
            )
            .render_card(catalog.cards[0].id);
            assert!(report.is_complete());
            assert_eq!(
                report.plain_text(&catalog).unwrap(),
                format!(
                    "Rampage {amount} (Whenever this creature becomes blocked, it gets +{amount}/+{amount} until end of turn for each creature blocking it beyond the first.)"
                )
            );
        }
    }
}

#[test]
fn rampage_local_parser_rejects_invalid_amounts() {
    for operands in ["", "0", "-1", "two", "2 3", "9223372036854775808"] {
        assert!(
            parse_input(
                &input(&format!("static rampage {operands};")),
                "rampage.mtg"
            )
            .is_err(),
            "{operands}"
        );
    }
    assert!(vizier_content_magic::rampage_keyword(0).is_none());
    assert!(vizier_content_magic::rampage_keyword(-1).is_none());
}

#[test]
fn rampage_local_protocol_rejects_invalid_operands() {
    let parsed = parse_input(&input("static rampage 2;"), "rampage.mtg").unwrap();
    for mutation in 0..4 {
        let mut definition = parsed.definitions[0].clone();
        let Some(proto::local_definition::Kind::Card(card)) = definition.kind.as_mut() else {
            panic!("card")
        };
        let operation = &mut card.abilities[0].operations[0];
        match mutation {
            0 => operation.operands.clear(),
            1 => operation.operands.push(operation.operands[0].clone()),
            2 | 3 => {
                operation.operands[0].kind = Some(proto::value::Kind::Integer(if mutation == 2 {
                    0
                } else {
                    -1
                }));
            }
            _ => unreachable!(),
        }
        assert!(
            local_card_input(&definition).is_err(),
            "mutation {mutation}"
        );
    }
}
