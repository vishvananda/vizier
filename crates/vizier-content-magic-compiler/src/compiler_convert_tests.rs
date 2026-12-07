use crate::{ReminderPolicy, RulesTextRenderer};

const SOURCES: &str = include_str!("../../../fixtures/cards/foundation-convert.jsonl");

pub(crate) fn convert_reuses_transform_ir_and_preserves_vocabulary_in_artifacts() {
    let ruleset = crate::default_ruleset().unwrap();
    for source in SOURCES.lines() {
        let compiled = crate::compile_json_line(source, &ruleset).unwrap();
        for ability in &compiled.abilities {
            assert!(ability.program.operations.iter().any(|operation| matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::TransformObject,
                    ..
                }
            )));
        }
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_cardpack_artifact(source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        let card = &loaded.catalog.cards[0];
        assert!(card.keywords.is_empty());
        let renderer = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None);
        for (index, face) in card.faces.iter().enumerate() {
            let report = renderer.render_face(card.id, *face);
            assert!(report.is_complete(), "{:?}", report.errors);
            let verb = if compiled.card.faces[index]
                .oracle_text
                .contains("Transform ")
            {
                "Transform"
            } else {
                "Convert"
            };
            let noun = if verb == "Convert"
                && !compiled.card.faces[index]
                    .type_line
                    .card_types
                    .iter()
                    .any(|kind| kind == "Creature")
            {
                "permanent"
            } else {
                "creature"
            };
            assert!(
                report
                    .plain_text(&loaded.catalog)
                    .unwrap()
                    .contains(&format!("{verb} this {noun}."))
            );
        }
    }
}
