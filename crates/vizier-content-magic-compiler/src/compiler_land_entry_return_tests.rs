const RETURN: &str = "When this land enters, return a land you control to its owner's hand.";

pub(super) fn entry_return_compiles_roundtrips_and_renders_without_identity() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for tail in [
        "",
        " If another Desert was returned this way, surveil 1.",
        " If another Desert was returned this way, surveil 3.",
    ] {
        let oracle = format!("{RETURN}{tail}");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000001", "name": "Generic Return Land",
            "layout": "normal", "type_line": "Land — Desert", "oracle_text": oracle,
        })
        .to_string();
        let default = crate::compile_oracle_fixture(&source, &ruleset).expect("default compile");
        let ability = &default.abilities[0];
        assert!(
            ability.spec.targets.is_empty(),
            "the land is chosen, never targeted"
        );
        if tail.is_empty() {
            assert!(ability.program.operations.iter().any(|op| matches!(
                op,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::ObjectSelection,
                    ..
                }
            )));
        } else {
            assert_eq!(
                ability.spec.resolution_object_choice.as_ref(),
                Some(&super::land_choice())
            );
        }
        ruleset.verify(&ability.program).expect("typed program");
        let evidence = crate::draft_evidence(&[default]).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&bytes).expect("roundtrip");
        crate::catalog_ability_shapes(&pack.catalog).expect("typed shape");
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).expect("text"), oracle);
    }
}

pub(super) fn entry_return_decoder_rejects_a_changed_move_or_missing_rider_guard() {
    use vizier_rules::{Operation, ProposalKind, RegionKind};
    let mut changed = vizier_content_magic::land_entry_return::program(Some(("Desert", 1)));
    let Operation::ForEach { operations, .. } = &mut changed.operations[1] else {
        panic!("chosen movement");
    };
    let destination = operations
        .iter_mut()
        .find(|op| {
            matches!(
                op,
                Operation::ResolveRegion {
                    kind: RegionKind::Hand,
                    ..
                }
            )
        })
        .unwrap();
    let Operation::ResolveRegion { kind, .. } = destination else {
        unreachable!()
    };
    *kind = RegionKind::Graveyard;
    assert!(vizier_content_magic::land_entry_return::decode(&changed).is_none());
    let mut changed = vizier_content_magic::land_entry_return::program(Some(("Desert", 1)));
    let Operation::ForEach { operations, .. } = &mut changed.operations[1] else {
        unreachable!()
    };
    operations.retain(|op| {
        !matches!(
            op,
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                ..
            }
        )
    });
    assert!(vizier_content_magic::land_entry_return::decode(&changed).is_none());
    let invalid = vizier_content_magic::land_entry_return::program(Some(("Desert", 0)));
    assert!(vizier_content_magic::land_entry_return::decode(&invalid).is_none());
}
