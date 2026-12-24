use crate::{ReminderPolicy, RulesTextRenderer, compile_json_line, default_ruleset};

const CARDS: &str = include_str!("../../../fixtures/cards/foundation-disturb.jsonl");

pub(crate) fn disturb_cost_and_both_faces_compile_roundtrip_and_render() {
    let ruleset = default_ruleset().unwrap();
    for source in CARDS
        .lines()
        .take(7)
        .filter(|line| line.contains("Disturb"))
    {
        let compiled = compile_json_line(source, &ruleset).unwrap();
        assert!(compiled.card.faces[0].disturb_cost.is_some());
        assert!(compiled.card.faces[1].disturb_cost.is_none());
        assert!(compiled.coverage.mechanic_ids.contains("casting.disturb"));
        if source.contains("from anywhere, exile it instead.") {
            assert!(compiled.abilities.iter().any(|ability| {
                ability.face_index == 1
                    && ability.spec.active_zones == [crate::AbilityZone::Any]
                    && matches!(
                        crate::decode_static_restriction(&ability.program),
                        Ok(crate::StaticRestriction::GraveyardExile(rule))
                            if rule.of_source_anywhere()
                    )
            }));
        }
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let pack = crate::compile_cardpack_artifact(source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&pack).unwrap();
        let card = &loaded.catalog.cards[0];
        let front = loaded.catalog.face(card.default_face).unwrap();
        assert!(front.disturb_cost.is_some());
        assert_ne!(front.mana_cost, front.disturb_cost.unwrap());
        let renderer = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None);
        let text = renderer.render_card(card.id);
        assert!(text.is_complete(), "{:?}", text.errors);
        let cost: String = compiled.card.faces[0]
            .disturb_cost
            .as_ref()
            .unwrap()
            .symbols
            .iter()
            .map(crate::mana_symbol_text)
            .collect();
        assert_eq!(
            text.plain_text(&loaded.catalog).unwrap(),
            format!("Disturb {cost}")
        );
    }
}

pub(crate) fn disturb_refuses_wrong_layout_face_duplicate_and_near_miss() {
    let ruleset = default_ruleset().unwrap();
    let original: serde_json::Value = serde_json::from_str(CARDS.lines().next().unwrap()).unwrap();
    for variant in 0..5 {
        let mut source = original.clone();
        match variant {
            0 => source["layout"] = "modal_dfc".into(),
            1 => source["card_faces"][1]["oracle_text"] = "Disturb {G}".into(),
            2 => source["card_faces"][0]["oracle_text"] = "Disturb {G}\nDisturb {U}".into(),
            3 => source["card_faces"][0]["oracle_text"] = "Disturbed {G}".into(),
            4 => source["card_faces"][0]["oracle_text"] = "Disturb {G}, pay 3 life".into(),
            _ => unreachable!(),
        }
        assert!(
            compile_json_line(&source.to_string(), &ruleset).is_err(),
            "variant {variant}"
        );
    }
}
