use crate::{CardCastingRestriction, default_ruleset};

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
            assert_eq!(
                card.card.casting_restrictions,
                [CardCastingRestriction::DeclareAttackersStepIfAttacked].into()
            );
            assert_eq!(card.frame_syntax.len(), 1);
            let evidence = crate::draft_evidence(&[card]).unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            let pack = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
            assert!(
                pack.catalog.cards[0]
                    .casting_restrictions
                    .contains(&CardCastingRestriction::DeclareAttackersStepIfAttacked)
            );
        }
    }
    let restriction = CardCastingRestriction::DeclareAttackersStepIfAttacked;
    assert_eq!(crate::casting_restriction_text(restriction), CLAUSE);
    assert_eq!(crate::parse_casting_restriction(CLAUSE), Some(restriction));
    for near_miss in [
        CLAUSE.replace("been attacked", "attacked"),
        CLAUSE.replace("this step", "this turn"),
        CLAUSE.replace("attackers step", "blockers step"),
    ] {
        assert!(crate::parse_casting_restriction(&near_miss).is_none());
    }
}
