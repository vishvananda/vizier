use crate::*;
use vizier_rules::{Operation, ProgramKind, RestrictionKind};

pub(crate) fn generic_permissions_compile_render_and_round_trip() {
    for kind in [
        "Artifact",
        "Creature — Snake Cleric",
        "Artifact Creature — Beast",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000007731",
            "name": "Generic Graveyard Permission",
            "layout": "normal", "type_line": kind, "power": "2", "toughness": "3",
            "oracle_text": "You may play lands from your graveyard.",
        })
        .to_string();
        let card = crate::compile_oracle_fixture(&source, &default_ruleset().unwrap()).unwrap();
        let evidence = draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = load_cardpack(&bytes).unwrap();
        assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
        let catalog = &loaded.catalog;
        let report =
            RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(catalog).unwrap(),
            "You may play lands from your graveyard."
        );
        let program = catalog
            .program(catalog.abilities[0].primary_program().unwrap())
            .unwrap();
        assert_eq!(
            decode_static_land_play_permission(program),
            Ok(StaticLandPlayPermission::FromGraveyard)
        );
    }
}

pub(crate) fn graveyard_decoder_refuses_noncanonical_programs_and_preserves_tag() {
    let valid = crate::runtime_test_support::constant_restriction_program(
        vec![],
        RestrictionKind::PlayLandsFromGraveyard,
    );
    assert_eq!(RestrictionKind::PlayLandsFromGraveyard.tag(), 128);
    assert_eq!(
        RestrictionKind::from_tag(128),
        Some(RestrictionKind::PlayLandsFromGraveyard)
    );
    assert_eq!(
        decode_static_land_play_permission(&valid),
        Ok(StaticLandPlayPermission::FromGraveyard)
    );
    let mut invalid = valid.clone();
    invalid.kind = ProgramKind::Resolution;
    assert!(decode_static_land_play_permission(&invalid).is_err());
    invalid = valid.clone();
    invalid.operations.push(Operation::Return);
    assert!(decode_static_land_play_permission(&invalid).is_err());
    let invalid = crate::runtime_test_support::constant_restriction_program(
        vec![1],
        RestrictionKind::PlayLandsFromGraveyard,
    );
    assert!(decode_static_land_play_permission(&invalid).is_err());
}
