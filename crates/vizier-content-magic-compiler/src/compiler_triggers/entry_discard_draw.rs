//! Compiled fixtures for self-entry optional discard and draw.

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn entry_discard_draw_compiles_and_renders() {
        let ruleset = crate::default_ruleset().unwrap();
        for (subject, entry, draw) in [
            ("creature", "enters", "a card"),
            ("artifact", "enters the battlefield", "two cards"),
        ] {
            let text = format!(
                "When this {subject} {entry}, you may discard a card. If you do, draw {draw}."
            );
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000001",
                "name":"Generic Discard Draw Host", "layout":"normal", "type_line": if subject == "creature" {"Creature"} else {"Artifact"},
                "power":"2", "toughness":"2", "oracle_text":text});
            let card = crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
            assert_eq!(
                vizier_content_magic::optional_discard_followup::decode(&card.abilities[0].program),
                Some(if draw == "a card" { 1 } else { 2 })
            );
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            // The renderer canonicalizes the legacy battlefield wording.
            assert_eq!(
                rendered.plain_text(&catalog).unwrap(),
                text.replace("enters the battlefield", "enters")
            );
        }
    }
}
