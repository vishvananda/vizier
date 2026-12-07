use crate::{ReminderPolicy, RulesTextRenderer};

fn source(text: &str) -> String {
    serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000fac7",
        "name":"Generic, Pack Observer", "layout":"normal", "type_line":"Creature",
        "power":"2", "toughness":"3", "oracle_text":text, "keywords":["Pack tactics"]})
    .to_string()
}

fn pack_tactics_compiles_renders_and_roundtrips_effects_and_thresholds() {
    let base = crate::default_ruleset().unwrap();
    for body in [
        "put a +1/+1 counter on this creature.",
        "this creature gains first strike until end of turn.",
        "venture into the dungeon.",
        "you may put a Dragon creature card from your hand onto the battlefield tapped and attacking.",
    ] {
        for threshold in [6, 8] {
            for label in ["Pack tactics — ", ""] {
                let text = format!(
                    "{label}Whenever this creature attacks, if you attacked with creatures with total power {threshold} or greater this combat, {body}"
                );
                let json = source(&text);
                let compiled = crate::compile_json_line(&json, &base)
                    .unwrap_or_else(|e| panic!("{text}: {e:?}"));
                assert!(compiled.card.keywords.is_empty());
                assert_eq!(
                    compiled.abilities[0]
                        .spec
                        .trigger
                        .as_ref()
                        .unwrap()
                        .observation_condition,
                    Some(
                        crate::TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(
                            threshold
                        )
                    )
                );
                let evidence = crate::draft_evidence(&[compiled]).unwrap();
                let bytes = crate::compile_cardpack_artifact(&json, &evidence).unwrap();
                let loaded = crate::load_cardpack(&bytes).unwrap();
                assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
                let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id);
                assert!(report.is_complete(), "{text}: {:?}", report.errors);
                assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
            }
        }
    }
}

pub(crate) fn assert_contract() {
    pack_tactics_compiles_renders_and_roundtrips_effects_and_thresholds();
}
