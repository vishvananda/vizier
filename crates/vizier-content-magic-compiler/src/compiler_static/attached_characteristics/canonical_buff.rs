#[cfg(test)]
use crate::{AbilityAst, EffectSpec, StaticPermanentEffect};

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{ReminderPolicy, RulesTextRenderer};

    pub(crate) fn compiles_roundtrips_and_renders_an_additive_subtype_grant() {
        let oracle_text = "Enchant nonblack creature\nEnchanted creature gets +1/+2, has flying, and is an Angel in addition to its other types.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000a101",
            "name": "Generic Angel Grant Aura",
            "layout": "normal",
            "mana_cost": "{1}{W}",
            "type_line": "Enchantment — Aura",
            "oracle_text": oracle_text,
            "keywords": ["Enchant"]
        })
        .to_string();
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source, &ruleset).expect("compile");
        let AbilityAst::StaticEffects { effects, .. } = &compiled.abilities[1].ast else {
            panic!("static effects")
        };
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::StaticSelectedPermanentEffects { effects, .. }]
                if effects == &[
                    StaticPermanentEffect::ModifyPowerToughness { power: 1, toughness: 2 },
                    StaticPermanentEffect::GrantKeyword(crate::GrantedKeyword::Flying),
                    StaticPermanentEffect::ChangeCardTypes {
                        card_types: Vec::new(),
                        subtype: Some("Angel".to_owned()),
                        type_change: crate::CardTypeChangeMode::RetainExisting,
                    }
                ]
        ));
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let artifact = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&artifact).expect("decode artifact");
        assert_eq!(crate::encode_cardpack(&pack).expect("encode"), artifact);
        let rendered = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&pack.catalog).expect("rules text"),
            oracle_text
        );
    }
}
