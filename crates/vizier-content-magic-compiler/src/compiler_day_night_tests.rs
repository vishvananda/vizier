use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
    ruleset_for_cards,
};

const CARDS: &str = include_str!("../../../fixtures/cards/foundation-day-night.jsonl");

fn bound_keywords_compile_on_their_printed_faces_and_render() {
    let rules = default_ruleset().unwrap();
    for line in CARDS.lines() {
        let compiled = compile_json_line(line, &rules).unwrap();
        let linked = ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = build_catalog(vec![compiled], &linked).unwrap();
        let card = &catalog.cards[0];
        if card.faces.len() == 2 {
            let day = catalog.registries.keywords.id_for("Daybound");
            let night = catalog.registries.keywords.id_for("Nightbound");
            let front = catalog.face(card.faces[0]).unwrap();
            let back = catalog.face(card.faces[1]).unwrap();
            if let (Some(day), Some(night)) = (day, night) {
                assert!(front.keywords.contains(&day));
                assert!(!front.keywords.contains(&night));
                assert!(back.keywords.contains(&night));
                assert!(!back.keywords.contains(&day));
            }
        }
        for face in &card.faces {
            let rendered =
                RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_face(card.id, *face);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            let text = rendered.plain_text(&catalog).unwrap();
            let face = catalog.face(*face).unwrap();
            for keyword in &face.keywords {
                let keyword = &catalog
                    .registries
                    .keywords
                    .get(*keyword)
                    .unwrap()
                    .external_id;
                assert!(text.contains(keyword), "{text}: {keyword}");
            }
        }
    }
}

fn bound_keyword_near_miss_is_rejected() {
    let rules = default_ruleset().unwrap();
    let line = CARDS
        .lines()
        .next()
        .unwrap()
        .replace("Daybound", "Dayboundish");
    assert!(compile_json_line(&line, &rules).is_err());
}

pub(crate) fn assertions() {
    crate::compiler_day_entry::tests::entry_and_change_compile_roundtrip_and_render_without_identity();
    crate::compiler_day_entry::tests::initialization_decoder_refuses_invalid_programs();
    bound_keywords_compile_on_their_printed_faces_and_render();
    bound_keyword_near_miss_is_rejected();
}
