use crate::{ReminderPolicy, RulesTextRenderer};

const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000f102","name":"Generic Start // Generic Finish","layout":"split","card_faces":[{"name":"Generic Start","mana_cost":"{1}{W}","type_line":"Instant","oracle_text":"You gain 1 life.\nFuse (You may cast one or both halves of this card from your hand.)"},{"name":"Generic Finish","mana_cost":"{2}{U}","type_line":"Instant","oracle_text":"You gain 3 life.\nFuse"}]}"#;

pub(crate) fn fuse_derives_ordered_bodies_combined_cost_and_keeps_printed_text() {
    let rules = crate::default_ruleset().unwrap();
    let compiled = crate::compile_json_line(SOURCE, &rules).unwrap();
    assert_eq!(compiled.card.faces.len(), 3);
    let fused = compiled
        .abilities
        .iter()
        .find(|ability| ability.face_index == 2)
        .unwrap();
    assert_eq!(fused.modes.len(), 2);
    let choice = fused.spec.mode_choice.as_ref().unwrap();
    assert_eq!((choice.minimum, choice.maximum), (2, 2));
    for (index, mode) in fused.modes.iter().enumerate() {
        assert_eq!(mode.program, compiled.abilities[index].program);
    }
    let evidence = crate::draft_evidence(&[compiled]).unwrap();
    let bytes = crate::compile_cardpack_artifact(SOURCE, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    let card = &loaded.catalog.cards[0];
    let cost = loaded
        .catalog
        .cost(loaded.catalog.face(card.faces[2]).unwrap().mana_cost)
        .unwrap();
    assert_eq!(cost.symbols.len(), 4);
    let text = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
        .render_card(card.id)
        .plain_text(&loaded.catalog)
        .unwrap();
    assert_eq!(text, "You gain 1 life.\nFuse\n//\nYou gain 3 life.\nFuse");
}

pub(crate) fn metadata_does_not_grant_fuse() {
    let mut source: serde_json::Value = serde_json::from_str(SOURCE).unwrap();
    source["keywords"] = serde_json::json!(["Fuse"]);
    for face in source["card_faces"].as_array_mut().unwrap() {
        face["oracle_text"] = serde_json::json!("You gain 1 life.");
    }
    let rules = crate::default_ruleset().unwrap();
    let compiled = crate::compile_json_line(&source.to_string(), &rules).unwrap();
    assert_eq!(compiled.card.faces.len(), 2);
    assert!(
        !compiled
            .card
            .keywords
            .iter()
            .any(|keyword| keyword == "Fuse")
    );
}

pub(crate) fn fused_temporary_bodies_keep_their_owners_and_render_without_a_mode_menu() {
    let mut source: serde_json::Value = serde_json::from_str(SOURCE).unwrap();
    source["card_faces"][0]["oracle_text"] =
        serde_json::json!("Target creature gets +2/+4 until end of turn.\nFuse");
    source["card_faces"][1]["oracle_text"] =
        serde_json::json!("Target creature gets -6/-0 until end of turn.\nFuse");
    let source = source.to_string();
    let rules = crate::default_ruleset().unwrap();
    let compiled = crate::compile_json_line(&source, &rules).unwrap();
    assert!(!compiled.abilities[0].continuous_programs.is_empty());
    assert!(!compiled.abilities[1].continuous_programs.is_empty());
    assert!(compiled.abilities[2].continuous_programs.is_empty());
    let evidence = crate::draft_evidence(&[compiled]).unwrap();
    let loaded =
        crate::load_cardpack(&crate::compile_cardpack_artifact(&source, &evidence).unwrap())
            .unwrap();
    let card = &loaded.catalog.cards[0];
    let fused = loaded.catalog.face(card.faces[2]).unwrap();
    let renderer = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None);
    let printed = renderer
        .render_card(card.id)
        .plain_text(&loaded.catalog)
        .unwrap();
    let current = renderer.render_current(fused.name, &fused.abilities, &fused.keywords, &[]);
    assert!(current.is_complete(), "{:?}", current.errors);
    assert_eq!(current.plain_text(&loaded.catalog).unwrap(), printed);
    assert_eq!(
        renderer
            .render_face(card.id, fused.id)
            .plain_text(&loaded.catalog)
            .unwrap(),
        printed
    );
    assert!(!printed.contains("Choose"));
}

pub(crate) fn printed_bodies_keep_their_existing_programs_under_fuse() {
    let rules = crate::default_ruleset().unwrap();
    let mut checked = 0;
    for line in include_str!("../../../fixtures/cards/fuse-exemplars.jsonl").lines() {
        let mut card: serde_json::Value = serde_json::from_str(line).unwrap();
        if !card["keywords"]
            .as_array()
            .is_some_and(|keywords| keywords.iter().any(|keyword| keyword == "Fuse"))
        {
            continue;
        }
        card["keywords"]
            .as_array_mut()
            .unwrap()
            .retain(|keyword| keyword != "Fuse");
        for face in card["card_faces"].as_array_mut().unwrap() {
            let text = face["oracle_text"].as_str().unwrap();
            face["oracle_text"] = text
                .lines()
                .filter(|line| !line.starts_with("Fuse"))
                .collect::<Vec<_>>()
                .join("\n")
                .into();
        }
        if let Ok(unfused) = crate::compiler::compile_oracle_fixture(&card.to_string(), &rules) {
            let fused = crate::compiler::compile_oracle_fixture(line, &rules)
                .unwrap_or_else(|error| panic!("{}: {:?}", card["name"], error.diagnostics));
            for (first, second) in unfused.abilities.iter().zip(&fused.abilities) {
                assert_eq!(first.program, second.program);
                assert_eq!(first.spec, second.spec);
            }
            checked += 1;
        }
    }
    assert!(checked >= 3);
}

pub(crate) fn a_half_that_arms_a_trigger_refuses_fuse() {
    let mut source: serde_json::Value = serde_json::from_str(SOURCE).unwrap();
    source["card_faces"][0]["oracle_text"] =
        serde_json::json!("Whenever a creature enters this turn, you may draw a card.\nFuse");
    let rules = crate::default_ruleset().unwrap();
    let coverage = crate::compile_json_line(&source.to_string(), &rules).unwrap_err();
    assert!(
        coverage
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.detail.contains("no link to the delayed trigger")),
        "{:?}",
        coverage.diagnostics
    );
}
