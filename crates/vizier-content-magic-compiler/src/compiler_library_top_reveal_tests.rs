use crate::{ReminderPolicy, RulesTextRenderer, compile_json_line, default_ruleset};
use vizier_content_magic::{StaticLibraryTopPermission, decode_static_library_top_permission};
use vizier_rules::{Operation, RestrictionKind};

pub(crate) fn top_reveal_round_trips_and_rejects_a_changed_program() {
    let text = "Play with the top card of your library revealed.";
    let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009711",
        "name":"Generic Public Top", "layout":"normal", "type_line":"Artifact", "mana_cost":"{2}", "oracle_text":text}).to_string();
    let compiled = compile_json_line(&source, &default_ruleset().unwrap()).unwrap();
    let mut program = compiled.abilities[0].program.clone();
    assert_eq!(
        decode_static_library_top_permission(&program),
        Ok(StaticLibraryTopPermission::Reveal)
    );
    assert_eq!(RestrictionKind::RevealLibraryTop.tag(), 118);
    assert_eq!(
        RestrictionKind::from_tag(118),
        Some(RestrictionKind::RevealLibraryTop)
    );
    assert_eq!(RestrictionKind::from_tag(u8::MAX), None);
    program.operations.insert(0, Operation::Return);
    assert!(decode_static_library_top_permission(&program).is_err());
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
    let loaded =
        crate::load_cardpack(&crate::compile_cardpack_artifact(&source, &evidence).unwrap())
            .unwrap();
    let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&loaded.catalog).unwrap(), text);
}
