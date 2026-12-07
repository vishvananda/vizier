use super::*;
use crate::{
    GrantedKeyword, ReminderPolicy, RulesTextRenderer, default_ruleset, draft_evidence,
    load_cardpack,
};

pub(crate) fn monster_body_and_creation_round_trip_from_oracle() {
    let ruleset = default_ruleset().expect("ruleset");
    for text in [
        "Create a Monster Role token attached to target creature.",
        "Create a Monster Role token attached to target creature you control. When you do, that creature fights up to one target creature you don't control.",
        "Target creature gets +2/+0 until end of turn. Create a Monster Role token attached to it.",
        "One or two target creatures each gain haste until end of turn. For each of those creatures, create a Monster Role token attached to it.",
        "Create a Monster Role token attached to target creature you control.",
        "Tap target creature. Create a Monster Role token attached to it.",
        "When this creature enters, create a Monster Role token attached to it.",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000008301",
            "name": "Generic Monster Maker", "layout": "normal",
            "type_line": if text.starts_with("When") { "Creature" } else { "Sorcery" },
            "power": "2", "toughness": "2", "oracle_text": text,
            "keywords": ["Role token"]
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect(text);
        let [token] = compiled.tokens.as_slice() else {
            panic!("one Monster body")
        };
        assert_eq!(token.spec.name, "Monster");
        assert_eq!(token.spec.permanent_types, [PermanentType::Enchantment]);
        assert_eq!(token.spec.subtypes, ["Aura", "Role"]);
        assert!(token.spec.colors.is_empty());
        assert!(
            matches!(&token.spec.abilities[1], AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::StaticPowerToughness {
                power: 1, toughness: 1, keyword: Some(GrantedKeyword::Trample), ..
            }]))
        );
        let evidence =
            draft_evidence(&[compiled]).unwrap_or_else(|error| panic!("{text}: {error:?}"));
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let pack = load_cardpack(&bytes).expect("decode");
        assert_eq!(crate::encode_cardpack(&pack).expect("encode"), bytes);
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).expect("text"), text);
        let token = &pack.catalog.tokens[0];
        let body = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None).render_current(
            token.name,
            &token.abilities,
            &token.keywords,
            &[],
        );
        assert_eq!(
            body.plain_text(&pack.catalog).expect("body"),
            "Enchant creature\nEnchanted creature gets +1/+1 and has trample."
        );
    }
}
