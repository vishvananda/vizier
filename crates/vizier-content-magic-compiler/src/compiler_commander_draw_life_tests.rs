//! Count-source compilation, typed decoding, artifact and rules-text contracts.
use crate::{DrawLifeCount, EffectPrimitive, EffectRecipient, EffectSpec};

pub(crate) fn commander_count_compiles_and_roundtrips() {
    let text = "You draw X cards and you lose X life, where X is the mana value of a commander you own on the battlefield or in the command zone.";
    let rules = crate::default_ruleset().unwrap();
    for name in ["Generic Commander Insight", "Another Numeric Spell"] {
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000cd11",
            "name":name, "layout":"normal", "type_line":"Instant",
            "mana_cost":"{4}{B}", "oracle_text":text,
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &rules).unwrap();
        assert_eq!(
            compiled.abilities[0].spec.effects,
            vec![EffectSpec::Primitive(
                EffectPrimitive::BoundDrawAndLifeLoss {
                    count: DrawLifeCount::CommanderManaValue,
                    recipient: EffectRecipient::AbilityController
                }
            )]
        );
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        crate::catalog_ability_shapes(&loaded.catalog).unwrap();
        let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&loaded.catalog).unwrap(), text);
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    }
}
