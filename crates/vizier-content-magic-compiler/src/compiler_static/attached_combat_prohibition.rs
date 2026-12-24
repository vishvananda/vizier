#[cfg(test)]
pub(crate) mod tests {
    use crate::{ReminderPolicy, RulesTextRenderer};
    use vizier_content_magic::{StaticOperation, decode_static_operations};

    pub(crate) fn attached_prohibition_compiles_decodes_roundtrips_and_renders() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for type_line in ["Enchantment — Aura", "Kindred Enchantment — Rebel Aura"] {
            let text = "Enchant creature\nEnchanted creature can't attack or block.";
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000f702",
                "name": "Generic Combat Restraint",
                "layout": "normal", "mana_cost": "{1}{W}",
                "type_line": type_line, "oracle_text": text, "keywords": ["Enchant"]
            })
            .to_string();
            let compiled = crate::compile_json_line(&source, &ruleset).expect("compile Aura");
            // The parts of a printed ability share its position.
            let parts = compiled
                .abilities
                .iter()
                .filter(|ability| ability.ordinal == 1)
                .map(|ability| decode_static_operations(&ability.program).unwrap())
                .collect::<Vec<_>>();
            assert_eq!(
                parts,
                [
                    vec![StaticOperation::CantAttack],
                    vec![StaticOperation::CantBlock]
                ]
            );
            let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
            let artifact = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
            let pack = crate::load_cardpack(&artifact).expect("decode");
            assert_eq!(crate::encode_cardpack(&pack).expect("encode"), artifact);
            let catalog = pack.catalog;
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).expect("rules text"), text);
        }
    }
}
