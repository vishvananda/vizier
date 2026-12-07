use crate::{EffectSpec, ReminderPolicy, RulesTextRenderer, StaticPermanentEffect};

pub(crate) fn attachment_locks_compile_decode_and_render_with_each_printed_exception() {
    for (index, subject, tail) in [
        (0, "creature", ""),
        (1, "permanent", ""),
        (
            2,
            "creature",
            " Its controller may exile three cards from their graveyard for that player to ignore this effect until end of turn.",
        ),
        (
            3,
            "creature",
            " That creature's controller may sacrifice a permanent of their choice for that player to ignore this effect until end of turn.",
        ),
    ] {
        let text = format!(
            "Enchant {subject}\nEnchanted {subject} can't attack or block, and its activated abilities can't be activated.{tail}"
        );
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-00000000a14{index}"),
            "name": "Generic Attachment Lock", "layout": "normal",
            "mana_cost": "{W}", "type_line": "Enchantment — Aura",
            "oracle_text": text, "keywords": ["Enchant"]
        })
        .to_string();
        let rules = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source, &rules).expect("typed lock");
        let mut expected = vec![
            StaticPermanentEffect::RestrictAttacking,
            StaticPermanentEffect::RestrictBlocking,
            StaticPermanentEffect::RestrictActivatedAbilities,
        ];
        if index >= 2 {
            expected.push(
                StaticPermanentEffect::AllowControllerIgnoreAttachedRestrictions {
                    sacrifice: index == 3,
                },
            );
        }
        assert!(matches!(
            compiled.abilities[1].spec.effects.as_slice(),
            [EffectSpec::StaticSelectedPermanentEffects { selector, effects }]
                if selector.attached_to_source() && effects == &expected
        ));
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let artifact = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&artifact).expect("decode");
        assert_eq!(crate::encode_cardpack(&pack).expect("encode"), artifact);
        let catalog = pack.catalog;
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).expect("text"), text);
    }
}
