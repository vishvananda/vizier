//! Entry unions compose with the shared counter primitive and optional resolution.
use crate::{CounterChangeAmount, EffectPrimitive, EffectRecipient, EffectSpec, TriggerSubject};

pub(super) fn subtype_entry_counters_compile_render_and_roundtrip() {
    let ruleset = crate::default_ruleset().unwrap();
    for subtype in ["Ally", "Elf"] {
        for (counter, kind) in [
            ("+1/+1", crate::CounterKind::PlusOnePlusOne),
            ("+2/+2", crate::CounterKind::PlusTwoPlusTwo),
            ("+1/+2", crate::CounterKind::PlusOnePlusTwo),
        ] {
            for optional in [false, true] {
                for (quantity, amount) in [("a", 1), ("two", 2)] {
                    let instruction = format!(
                        "{}put {quantity} {counter} counter{} on this creature.",
                        if optional { "you may " } else { "" },
                        if amount == 1 { "" } else { "s" },
                    );
                    for entry in ["enters", "enters the battlefield"] {
                        let text = format!(
                            "Whenever this creature or another {subtype} you control {entry}, {instruction}"
                        );
                        let input = serde_json::json!({
                            "oracle_id": "00000000-0000-4000-8000-00000000a712",
                            "name": "Generic Observer", "layout": "normal",
                            "type_line": "Creature — Human", "power": "1", "toughness": "3",
                            "oracle_text": text,
                        })
                        .to_string();
                        let card = crate::compile_json_line(&input, &ruleset).unwrap();
                        let spec = &card.abilities[0].spec;
                        assert!(spec.targets.is_empty(), "self counters do not target");
                        assert_eq!(
                            spec.trigger.as_ref().expect("entry trigger").subject,
                            TriggerSubject::SourceOrMatching
                        );
                        assert_eq!(
                            spec.effects,
                            vec![EffectSpec::Primitive(
                                EffectPrimitive::ChangeObjectCounters {
                                    optional,
                                    counter: Some(kind),
                                    amount: CounterChangeAmount::Fixed(amount),
                                    recipient: EffectRecipient::Source,
                                }
                            )]
                        );
                        let linked =
                            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
                                .unwrap();
                        let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
                        assert_eq!(
                            catalog.abilities[0]
                                .traits
                                .contains(&crate::AbilityTrait::OptionalResolution),
                            optional
                        );
                        let report =
                            crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                                .render_card(catalog.cards[0].id);
                        assert!(report.is_complete(), "{text}: {:?}", report.errors);
                        assert_eq!(
                            report.plain_text(&catalog).unwrap(),
                            format!(
                                "Whenever this creature or another {subtype} you control enters, {}",
                                instruction.replace("put two ", "put 2 ")
                            )
                        );
                        crate::catalog_ability_shapes(&catalog).expect("typed shape");
                        let evidence = crate::draft_evidence(&[card]).unwrap();
                        let bytes = crate::compile_cardpack_artifact(&input, &evidence).unwrap();
                        let loaded = crate::load_cardpack(&bytes).unwrap();
                        assert_eq!(loaded.catalog.abilities, catalog.abilities);
                        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
                    }
                }
            }
        }
    }
}
