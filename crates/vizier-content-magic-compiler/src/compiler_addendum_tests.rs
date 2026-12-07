use crate::{CoverageStatus, default_ruleset};

pub(crate) fn ordinary_and_instead_instructions_lower_to_a_cast_timing_guard() {
    for text in [
        "Draw two cards.\nAddendum — If you cast this spell during your main phase, you gain 2 life.",
        "Return target creature to its owner's hand.\nAddendum — If you cast this spell during your main phase, draw a card.",
        "Draw three cards.\nAddendum — If you cast this spell during your main phase, instead scry 3, then draw three cards.",
        "Target creature gets +2/+2 until end of turn.\nAddendum — If you cast this spell during your main phase, that creature gains flying until end of turn.",
    ] {
        let line = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000008501", "name":"Generic Main Phase Spell", "layout":"normal", "type_line":"Instant", "oracle_text":text, "keywords":["Addendum"]}).to_string();
        let card = crate::compile_oracle_fixture(&line, &default_ruleset().unwrap()).unwrap();
        assert_ne!(
            card.coverage.status,
            CoverageStatus::Unsupported,
            "{text}: {:?}",
            card.coverage
        );
        for ability in &card.abilities {
            for contribution in &ability.continuous_programs {
                assert!(
                    vizier_content_magic::decode_static_operation(contribution).is_ok(),
                    "{contribution:?}"
                );
                assert!(
                    contribution
                        .captures
                        .iter()
                        .all(|c| ability.program.captures.contains(c)),
                    "{text}: {:?} needs {:?}",
                    ability.program,
                    contribution
                );
            }
        }
        let evidence =
            crate::draft_evidence(&[card]).unwrap_or_else(|error| panic!("{text}: {error:?}"));
        let bytes = crate::compile_oracle_fixture_artifact(&line, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
    }
}

pub(crate) fn assert_addendum_contract() {
    ordinary_and_instead_instructions_lower_to_a_cast_timing_guard();
}
