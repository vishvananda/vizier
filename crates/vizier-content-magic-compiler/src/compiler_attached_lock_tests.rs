use crate::{
    EffectSpec, ReminderPolicy, RulesTextRenderer, StaticOperation, StaticPermanentEffect,
};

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
        // The parts of a printed ability share its position. The offer to
        // ignore the effect keeps the restrictions that it covers together.
        let parts = compiled
            .abilities
            .iter()
            .filter(|ability| ability.ordinal == 1)
            .collect::<Vec<_>>();
        if index < 2 {
            let operations = parts
                .iter()
                .map(|ability| crate::decode_static_operations(&ability.program).unwrap())
                .collect::<Vec<_>>();
            assert_eq!(
                operations,
                [
                    vec![StaticOperation::CantAttack],
                    vec![StaticOperation::CantBlock],
                    vec![StaticOperation::CantActivateAbilities],
                ]
            );
        } else {
            let expected = [
                StaticPermanentEffect::RestrictAttacking,
                StaticPermanentEffect::RestrictBlocking,
                StaticPermanentEffect::RestrictActivatedAbilities,
                StaticPermanentEffect::AllowControllerIgnoreAttachedRestrictions {
                    sacrifice: index == 3,
                },
            ];
            assert!(matches!(
                parts[0].spec.effects.as_slice(),
                [EffectSpec::StaticSelectedPermanentEffects { selector, effects }]
                    if selector.attached_to_source() && effects[..] == expected
            ));
        }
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
