use crate::{CounterKind, EffectSpec};

pub(crate) fn crystal_entry_and_counter_cost_compose_and_round_trip() {
    let rules = crate::default_ruleset().unwrap();
    for (type_line, noun) in [
        ("Enchantment", "enchantment"),
        ("Artifact", "artifact"),
        ("Creature", "creature"),
    ] {
        for prefix in ["", "Converge — "] {
            let text = format!(
                "{prefix}This {noun} enters with a crystal counter on it for each color of mana spent to cast it.\nRemove a crystal counter from this {noun}: Tap target creature.\n{{W}}{{U}}{{B}}{{R}}{{G}}: Scry 3."
            );
            let source = serde_json::json!({
                "oracle_id":"00000000-0000-4000-8000-00000000c150",
                "name":"Generic Crystal Store", "layout":"normal",
                "type_line":type_line, "mana_cost":"{5}",
                "power":"2", "toughness":"3", "oracle_text":text
            })
            .to_string();
            let compiled = crate::compile_json_line(&source, &rules).unwrap();
            assert!(matches!(
                compiled.abilities[0].spec.effects.as_slice(),
                [EffectSpec::ManaColorsSpent { effect }]
                    if matches!(effect.as_ref(), EffectSpec::EntersWithCounters {
                        counter: CounterKind::Crystal, ..
                    })
            ));
            assert_eq!(
                compiled.abilities[1]
                    .spec
                    .activation
                    .as_ref()
                    .unwrap()
                    .source_counter_cost,
                Some(crate::SourceCounterCostSpec {
                    counter: CounterKind::Crystal,
                    count: 1
                })
            );
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let pack = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
            let rendered =
                crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                    .render_card(pack.catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&pack.catalog).unwrap(), text);
        }
    }
}
