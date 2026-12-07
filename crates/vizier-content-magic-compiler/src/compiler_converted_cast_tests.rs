use crate::{ReminderPolicy, RulesTextRenderer, compile_json_line, default_ruleset};

const SOURCES: &str = include_str!("../../../fixtures/cards/foundation-converted-cast.jsonl");

pub(crate) fn converted_cost_has_source_receipts_and_roundtrips_through_catalog() {
    converted_cost_and_named_continuation_preserve_clause_order();
    let ruleset = default_ruleset().unwrap();
    for source in SOURCES.lines() {
        let compiled = compile_json_line(source, &ruleset).unwrap();
        assert!(compiled.card.faces[0].converted_cast_cost.is_some());
        assert!(compiled.card.faces[1].converted_cast_cost.is_none());
        compiled.validate_frame_sources().unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_cardpack_artifact(source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        let card = &loaded.catalog.cards[0];
        let cost = loaded
            .catalog
            .face(card.default_face)
            .unwrap()
            .converted_cast_cost
            .unwrap();
        let symbols = &loaded.catalog.cost(cost).unwrap().symbols;
        assert!(!symbols.is_empty());
        let report =
            RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None).render_card(card.id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let printed: String = compiled.card.faces[0]
            .converted_cast_cost
            .as_ref()
            .unwrap()
            .symbols
            .iter()
            .map(crate::mana_symbol_text)
            .collect();
        assert_eq!(
            report.plain_text(&loaded.catalog).unwrap(),
            format!("More Than Meets the Eye {printed}")
        );
        let mut changed = compiled.clone();
        changed.card.faces[0]
            .converted_cast_cost
            .as_mut()
            .unwrap()
            .symbols
            .push(crate::ManaSymbol::Generic(1));
        assert!(changed.validate_frame_sources().is_err());
    }
}

fn converted_cost_and_named_continuation_preserve_clause_order() {
    let fixture = include_str!("../../../fixtures/cards/foundation-token-damage.jsonl")
        .lines()
        .nth(1)
        .unwrap();
    let rules = default_ruleset().unwrap();
    for (front_name, back_name) in [
        ("Any Copy Robot, Front", "Any Copy Robot, Back"),
        ("Another Copy Robot, Front", "Another Copy Robot, Back"),
    ] {
        for short in [false, true] {
            for cost_first in [false, true] {
                let mut source: serde_json::Value = serde_json::from_str(fixture).unwrap();
                let old_name = source["card_faces"][0]["name"].as_str().unwrap().to_owned();
                source["name"] = format!("{front_name} // {back_name}").into();
                source["card_faces"][0]["name"] = front_name.into();
                source["card_faces"][1]["name"] = back_name.into();
                let oracle = source["card_faces"][0]["oracle_text"].as_str().unwrap();
                let (cost, trigger) = oracle.split_once('\n').unwrap();
                let subject = if short {
                    front_name.split(',').next().unwrap()
                } else {
                    front_name
                };
                let trigger = trigger
                    .replace(
                        &format!("convert {old_name}."),
                        &format!("convert {subject}."),
                    )
                    .replace("convert this permanent.", &format!("convert {subject}."));
                let expected = if cost_first {
                    format!("{cost}\n{trigger}")
                } else {
                    format!("{trigger}\n{cost}")
                };
                source["card_faces"][0]["oracle_text"] = expected.clone().into();
                let source = source.to_string();
                let compiled = crate::compile_json_line(&source, &rules).unwrap();
                let evidence = crate::draft_evidence(&[compiled]).unwrap();
                let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
                let pack = crate::load_cardpack(&artifact).unwrap();
                let card = &pack.catalog.cards[0];
                let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
                    .render_card(card.id);
                assert!(report.is_complete(), "{:?}", report.errors);
                assert_eq!(report.plain_text(&pack.catalog).unwrap(), expected);
            }
        }
    }
}

pub(crate) fn converted_cost_refuses_wrong_layout_back_face_duplicate_and_near_miss() {
    let ruleset = default_ruleset().unwrap();
    let original: serde_json::Value =
        serde_json::from_str(SOURCES.lines().next().unwrap()).unwrap();
    for variant in 0..5 {
        let mut source = original.clone();
        match variant {
            0 => source["layout"] = "modal_dfc".into(),
            1 => source["card_faces"][1]["oracle_text"] = "More Than Meets the Eye {U}".into(),
            2 => {
                source["card_faces"][0]["oracle_text"] =
                    "More Than Meets the Eye {U}\nMore Than Meets the Eye {W}".into();
            }
            3 => source["card_faces"][0]["oracle_text"] = "More Than Meets the Eyes {U}".into(),
            4 => {
                source["card_faces"][0]["oracle_text"] =
                    "More Than Meets the Eye {U}, pay 3 life".into();
            }
            _ => unreachable!(),
        }
        assert!(
            compile_json_line(&source.to_string(), &ruleset).is_err(),
            "variant {variant}"
        );
    }
}
