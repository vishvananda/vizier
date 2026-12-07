use crate::{StaticCostModifier, decode_static_cost_modifier, default_ruleset};

pub(crate) fn tapped_target_reductions_compile_render_and_roundtrip() {
    let ruleset = default_ruleset().unwrap();
    for (amount, kind, effect) in [
        (1, "Instant", "Destroy"),
        (2, "Sorcery", "Exile"),
        (3, "Instant", "Exile"),
        (9, "Sorcery", "Destroy"),
    ] {
        let text = format!(
            "This spell costs {{{amount}}} less to cast if it targets a tapped creature.\n{effect} target creature."
        );
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000009371",
            "name": "Generic Target Discount", "layout": "normal",
            "type_line": kind, "mana_cost": "{4}{W}", "oracle_text": text,
        })
        .to_string();
        let card = crate::compile_oracle_fixture(&source, &ruleset).expect("compile");
        assert_eq!(
            decode_static_cost_modifier(&card.abilities[0].program),
            Ok(StaticCostModifier::SelfSpellReductionIfTargetsTappedCreature { generic: amount })
        );
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&pack.catalog).unwrap(), text);
        assert_eq!(
            vizier_rules::RestrictionKind::SelfSpellCostReductionIfTargetsTappedCreature.tag(),
            125
        );
        assert_eq!(
            vizier_rules::RestrictionKind::from_tag(125),
            Some(vizier_rules::RestrictionKind::SelfSpellCostReductionIfTargetsTappedCreature)
        );
        assert_eq!(vizier_rules::RestrictionKind::from_tag(u8::MAX), None);
    }
}
