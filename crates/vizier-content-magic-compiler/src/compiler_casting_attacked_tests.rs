use crate::default_ruleset;

const CLAUSE: &str = "Cast this spell only during the declare attackers step and only if you've been attacked this step.";

pub(crate) fn attacked_step_restriction_compiles_independently_and_round_trips() {
    let sources = [
        "Draw a card.",
        "Untap all creatures you control.",
        "Destroy target attacking creature.",
        "Creatures you control get +2/+2 until end of turn.",
    ];
    for (index, effect) in sources.into_iter().enumerate() {
        for text in [format!("{CLAUSE}\n{effect}"), format!("{effect}\n{CLAUSE}")] {
            let source = serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-000000000a0{index}"),
                "name": "Generic Attacked Step Spell", "layout": "normal",
                "type_line": "Instant", "mana_cost": "{W}", "oracle_text": text,
            })
            .to_string();
            let card = crate::compile_oracle_fixture(&source, &default_ruleset().unwrap()).unwrap();
            assert!(card.card.casting_restrictions.is_empty());
            assert_eq!(
                card.abilities
                    .iter()
                    .filter(|ability| ability.mechanic_id == "casting.condition")
                    .count(),
                1
            );
            assert!(card.frame_syntax.is_empty());
            if effect == "Draw a card." {
                assert!(card.abilities[0].display.is_some());
                let matched =
                    crate::compiler::compile_oracle_fixture(&source, &default_ruleset().unwrap())
                        .unwrap();
                assert_eq!(card.abilities[0].program, matched.abilities[0].program);
                assert_eq!(card.frame_syntax, matched.frame_syntax);
            }
            let evidence = crate::draft_evidence(&[card]).unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            let pack = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
            assert!(
                pack.catalog
                    .abilities
                    .iter()
                    .any(|ability| ability.programs.condition.is_some())
            );
        }
    }
    // "Attacked this step" is read only inside the declare attackers step.
    let near_miss = CLAUSE.replace("attackers step", "blockers step");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000a09",
        "name": "Generic Attacked Step Spell", "layout": "normal",
        "type_line": "Instant", "mana_cost": "{W}",
        "oracle_text": format!("{near_miss}\nDraw a card."),
    })
    .to_string();
    assert!(crate::compile_oracle_fixture(&source, &default_ruleset().unwrap()).is_err());
}
