use crate::EffectSpec;

const REMINDER: &str = " (Then you may exile this spell card encoded on a creature you control. Whenever that creature deals combat damage to a player, its controller may cast a copy of the encoded card without paying its mana cost.)";

pub(crate) fn cipher_compiles_after_each_exemplar_effect_without_changing_targets() {
    let ruleset = crate::default_ruleset().unwrap();
    for body in [
        "Draw a card.",
        "Target player discards a card.",
        "Target player mills three cards.",
        "Return target creature card from your graveyard to your hand.",
    ] {
        let plain = crate::compile_json_line(&source(body), &ruleset).unwrap();
        for reminder in ["", REMINDER] {
            let source = source(&format!("{body}\nCipher{reminder}"));
            let compiled = crate::compile_json_line(&source, &ruleset).unwrap();
            assert_eq!(compiled.abilities.len(), 2);
            let ability = &compiled.abilities[0];
            assert_eq!(ability.spec.effects.last(), Some(&EffectSpec::CipherEncode));
            assert_eq!(ability.spec.targets, plain.abilities[0].spec.targets);
            assert!(compiled.card.keywords.is_empty());
            assert!(
                vizier_content_magic::cipher_program::decode_encoding_prefix(&ability.program)
                    .is_some()
            );
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            let text = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                .render_card(loaded.catalog.cards[0].id)
                .plain_text(&loaded.catalog)
                .unwrap();
            assert_eq!(text, format!("{body}\nCipher"));
        }
    }
}

pub(crate) fn cipher_preserves_the_primary_program_and_effect() {
    let ruleset = crate::default_ruleset().unwrap();
    let plain = crate::compile_json_line(&source("Draw a card."), &ruleset).unwrap();
    let cipher = crate::compile_json_line(&source("Draw a card.\nCipher"), &ruleset).unwrap();
    let decoded =
        vizier_content_magic::cipher_program::decode_encoding_prefix(&cipher.abilities[0].program)
            .unwrap();
    assert_eq!(decoded.operations, plain.abilities[0].program.operations);
    assert_eq!(decoded.parameters, plain.abilities[0].program.parameters);
    assert_eq!(
        cipher.abilities[0].spec.effects[0],
        plain.abilities[0].spec.effects[0]
    );
}

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000007299",
        "name": "Generic Encoded Instruction",
        "layout": "normal", "mana_cost": "{0}", "type_line": "Sorcery",
        "oracle_text": text, "keywords": if text.contains("Cipher") { vec!["Cipher"] } else { Vec::new() },
    }).to_string()
}
