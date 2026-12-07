use crate::{EffectSpec, PermanentType, TargetSpecPredicate};

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000ae02",
        "name": "Generic Vehicle Aura", "layout": "normal",
        "type_line": "Enchantment — Aura", "oracle_text": text,
        "keywords": ["Enchant"]
    })
    .to_string()
}

pub(crate) fn creature_or_vehicle_lowers_to_type_or_subtype_union() {
    let rules = crate::default_ruleset().unwrap();
    for text in ["Enchant creature or Vehicle", "Enchant Vehicle or creature"] {
        let compiled = crate::compile_json_line(&source(text), &rules).unwrap();
        let spell = &compiled.abilities[0].spec;
        assert_eq!(spell.targets.len(), 1);
        assert_eq!(
            spell.targets[0].predicate,
            TargetSpecPredicate::PermanentTypesOrSubtypes {
                card_types: vec![PermanentType::Creature],
                subtypes: vec!["Vehicle".to_owned()],
            }
        );
        assert_eq!(spell.effects, [EffectSpec::AuraAttachment]);
    }
}

pub(crate) fn creature_or_vehicle_refuses_unrepresented_restrictions() {
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "Enchant creature or Vehicle card",
        "Enchant creature or Vehicle you control",
        "Enchant creature or Vehicle an opponent controls",
    ] {
        assert!(
            crate::compile_json_line(&source(text), &rules).is_err(),
            "{text}"
        );
    }
}

pub(crate) fn creature_or_vehicle_roundtrips_and_renders_with_attached_modifier() {
    let text = "Flash\nEnchant creature or Vehicle\nEnchanted creature gets -3/-0.";
    let source = source(text);
    let rules = crate::default_ruleset().unwrap();
    let compiled = crate::compile_json_line(&source, &rules).unwrap();
    let evidence = crate::draft_evidence(&[compiled]).unwrap();
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&loaded.catalog).unwrap(), text);
}
