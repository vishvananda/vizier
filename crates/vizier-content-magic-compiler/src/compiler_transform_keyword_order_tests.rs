use crate::{
    ReminderPolicy, RulesTextRenderer, compile_json_line, default_ruleset,
    normalize_oracle_for_comparison,
};

pub(crate) fn assert_transform_layout_marker_does_not_hide_printed_keyword_order() {
    let front_text = "Menace (This creature can't be blocked except by two or more creatures.)\nDaybound (If a player casts no spells during their own turn, it becomes night next turn.)";
    for (front_text, back_text, keywords) in [
        (
            front_text,
            "Menace (This creature can't be blocked except by two or more creatures.)\nNightbound (If a player casts at least two spells during their own turn, it becomes day next turn.)",
            ["Transform", "Daybound", "Menace", "Nightbound"],
        ),
        (
            front_text,
            "Nightbound (If a player casts at least two spells during their own turn, it becomes day next turn.)\nMenace (This creature can't be blocked except by two or more creatures.)",
            ["Transform", "Daybound", "Menace", "Nightbound"],
        ),
        (
            "{2}{R}{G}: Create a 2/2 green Wolf creature token.\nDaybound (If a player casts no spells during their own turn, it becomes night next turn.)",
            "Trample\nOther creatures you control get +1/+0.\nNightbound (If a player casts at least two spells during their own turn, it becomes day next turn.)",
            ["Transform", "Daybound", "Trample", "Nightbound"],
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-0000-0000-00000000dfc1",
            "name": "Generic Transform Keyword Order",
            "layout": "transform",
            "mana_cost": "{2}{R}",
            "type_line": "Creature — Human // Creature — Werewolf",
            "keywords": keywords,
            "card_faces": [
                {
                    "name": "Generic Human",
                    "mana_cost": "{2}{R}",
                    "type_line": "Creature — Human",
                    "oracle_text": front_text,
                    "power": "2",
                    "toughness": "2"
                },
                {
                    "name": "Generic Werewolf",
                    "mana_cost": "",
                    "type_line": "Creature — Werewolf",
                    "oracle_text": back_text,
                    "power": "3",
                    "toughness": "3"
                }
            ]
        });
        let source_keywords = keywords.map(str::to_owned).to_vec();
        let rules = default_ruleset().expect("ruleset");
        // Face order comes from each face's text, regardless of the optional
        // printing-wide text or metadata order. Printing metadata remains stable.
        for top_level_text in [
            None,
            Some(serde_json::Value::Null),
            Some(serde_json::json!("")),
            Some(serde_json::json!(" \n")),
            Some(serde_json::json!(format!("{front_text}\n//\n{back_text}"))),
        ] {
            let mut source = source.clone();
            if let Some(text) = top_level_text {
                source["oracle_text"] = text;
            }
            let compiled = compile_json_line(&source.to_string(), &rules).expect("source compiles");
            if source["oracle_text"]
                .as_str()
                .is_none_or(|text| text.trim().is_empty())
            {
                assert_eq!(compiled.card.keywords, source_keywords);
            }
            let evidence =
                crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
            let bytes =
                crate::compile_cardpack_artifact(&source.to_string(), &evidence).expect("artifact");
            let loaded = crate::load_cardpack(&bytes).expect("loaded");
            assert_eq!(crate::encode_cardpack(&loaded).expect("encoded"), bytes);
            let catalog = &loaded.catalog;
            let card = &catalog.cards[0];
            for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
                let text_renderer = RulesTextRenderer::new(catalog, policy);
                for (face_id, expected) in card.faces.iter().zip([front_text, back_text]) {
                    let report = text_renderer.render_face(card.id, *face_id);
                    assert!(report.is_complete(), "{:?}", report.errors);
                    let rendered = report.plain_text(catalog).expect("rendered text");
                    assert_eq!(
                        normalize_oracle_for_comparison(&rendered, &source_keywords)
                            .expect("rendered"),
                        normalize_oracle_for_comparison(expected, &source_keywords)
                            .expect("source"),
                        "{rendered}"
                    );
                    let face = catalog.face(*face_id).expect("face");
                    let current = text_renderer.render_current(
                        face.name,
                        &face.abilities,
                        &face.keywords,
                        &[],
                    );
                    assert!(current.is_complete(), "{:?}", current.errors);
                    assert_eq!(current.plain_text(catalog).expect("current"), rendered);
                }
            }
        }
    }
}
