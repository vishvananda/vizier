use super::*;

pub(crate) fn entry_and_change_compile_roundtrip_and_render_without_identity() {
    let rules = crate::default_ruleset().unwrap();
    for name in ["Generic Day Initiator", "Different Mage"] {
        let oracle = "If it's neither day nor night, it becomes day as this creature enters.\nWhenever day becomes night or night becomes day, draw a card.";
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000009501", "name":name,
            "layout":"normal", "mana_cost":"{0}", "type_line":"Creature — Wizard",
            "power":"2", "toughness":"3", "oracle_text":oracle
        })
        .to_string();
        let compiled = crate::compile_json_line(&source, &rules).unwrap();
        assert_eq!(compiled.abilities.len(), 2);
        assert_eq!(
            vizier_content_magic::decode_static_operation(&compiled.abilities[0].program),
            Ok(vizier_content_magic::StaticOperation::InitializeDayAsEnters)
        );
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&pack.catalog).unwrap(), oracle);
    }
}

pub(crate) fn initialization_decoder_refuses_invalid_programs() {
    let mut invalid = program();
    invalid.kind = ProgramKind::ContinuousContribution;
    assert!(vizier_content_magic::decode_static_operation(&invalid).is_err());
    invalid = program();
    invalid.operations.insert(
        0,
        vizier_rules::Operation::ConstInt {
            out: vizier_rules::Register::new(0, vizier_rules::ValueType::Int),
            value: 1,
        },
    );
    assert!(vizier_content_magic::decode_static_operation(&invalid).is_err());
}
