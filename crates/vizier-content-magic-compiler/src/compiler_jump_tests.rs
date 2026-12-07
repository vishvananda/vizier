use crate::{EffectCondition, EffectSpec, GrantedKeyword, StaticObjectRelation};

pub(crate) fn jump_and_equipment_mana_compile_roundtrip_and_render() {
    let ruleset = crate::default_ruleset().unwrap();
    for (prefix, subject) in ["", "Jump — "].into_iter().flat_map(|prefix| {
        [
            "this creature",
            "Generic Jumper, Sky Knight",
            "Generic Jumper",
        ]
        .map(|subject| (prefix, subject))
    }) {
        let text = format!(
            "{prefix}During your turn, {subject} has flying.\n{{T}}: Add {{R}}. Spend this mana only to cast an Equipment spell or activate an equip ability."
        );
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000a133",
            "name": "Generic Jumper, Sky Knight", "layout": "normal", "mana_cost": "{R}",
            "type_line": "Creature — Knight", "power": "1", "toughness": "1",
            "oracle_text": text, "keywords": if prefix.is_empty() { vec![] } else { vec!["Jump"] }
        })
        .to_string();
        let compiled = crate::compile_json_line(&source, &ruleset).expect("compile");
        assert_eq!(
            compiled.abilities.len(),
            2,
            "ability word is not intrinsic flying"
        );
        assert_eq!(
            compiled.abilities[1]
                .spec
                .activation
                .as_ref()
                .unwrap()
                .mana_spend_restrictions,
            [crate::ManaSpendRestrictionSpec::CastEquipmentOrActivateEquip]
        );
        assert!(matches!(
            compiled.abilities[0].spec.effects.as_slice(),
            [EffectSpec::Conditional {
                condition: EffectCondition::SourceControllerIsActivePlayer,
                effect,
                otherwise: None,
            }] if matches!(effect.as_ref(), EffectSpec::StaticPowerToughness {
                power: 0,
                toughness: 0,
                selector,
                keyword: Some(GrantedKeyword::Flying),
            } if selector.object_relation == StaticObjectRelation::Source)
        ));
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let decoded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&decoded).unwrap(), bytes);
        let rendered = crate::RulesTextRenderer::new(&decoded.catalog, crate::ReminderPolicy::None)
            .render_card(decoded.catalog.cards[0].id)
            .plain_text(&decoded.catalog)
            .unwrap();
        assert_eq!(rendered, text);
    }
}
