//! Guard the current catalog's live-entry boundary until invocation contexts
//! also carry the independently staged optional handlers and resolution costs.

#[test]
fn published_live_programs_do_not_bypass_separate_resolution_handlers() {
    crate::game::aura_reincarnation::assert_return_contract();
    super::chosen_movement::assert_chosen_movement_contract();
    // Retained scalar choices compose with a later draw without a separate native handler.
    super::tap_state_draw_tests::consecutive_choices_preserve_draw_and_checkpoint();
    super::destroy_rider_tests::destruction_precedes_scry_and_choices_resume_once();
    super::destroy_rider_tests::illegal_power_target_skips_both_riders();
    super::destroy_rider_tests::investigate_clue_has_paid_sacrifice_draw();
    super::request::damage_scry::tests::assert_damage_precedes_scry_in_composed_resolution();
    super::scry_entry_tests::entry_scry_uses_existing_resumable_evaluator();
    assert_destroy_surveil_invocation();
    super::top_destination::tests::destroy_precedes_surveil_and_subset_choices_resume_without_repeating_it();
    let pack = crate::game::test_support::supported_playtest_pack();
    let mut inspected = 0;
    let mut graveyard_attachments = 0;
    for definition in &pack.catalog().abilities {
        let Some(program_id) = definition.primary_program() else {
            continue;
        };
        let (program, _) = pack.verified_program(program_id).expect("verified program");
        if !super::handles(program) {
            continue;
        }
        if vizier_content_magic::attached_controller_return::source_parameter(program).is_some() {
            // The optional attachment handler runs before generic trigger resolution.
            assert!(definition.trigger.as_ref().is_some_and(|trigger| {
                trigger.event == vizier_content_magic::TriggerEventKind::ZoneChange
                    && trigger.subject == vizier_content_magic::TriggerSubject::AttachedObject
                    && trigger.from_zone == Some(vizier_content_magic::AbilityZone::Battlefield)
            }));
            assert!(!super::supports_invocation(definition, program));
            graveyard_attachments += 1;
            continue;
        }
        if definition.resolution_sacrifice.is_some() {
            // The sacrifice question has its own owner. It commits the answer
            // and then runs the consequence whole.
            assert!(!super::supports_invocation(definition, program));
            continue;
        }
        if definition.resolution_object_choice.is_some()
            && crate::game::program_action::contains(
                &program.operations,
                vizier_rules::ActionKind::Amass,
            )
        {
            // The choice of an Army has its own owner too (rule 701.47a).
            assert!(!super::supports_invocation(definition, program));
            continue;
        }
        inspected += 1;
        assert!(
            super::supports_invocation(definition, program),
            "compose the staged invocation context before admitting {definition:#?}"
        );
    }
    assert!(inspected > 0, "the published pack must exercise live entry");
    assert!(
        graveyard_attachments > 0,
        "the published pack must exercise graveyard attachment"
    );
    println!("audited {inspected} published live-entry abilities");
}

fn assert_destroy_surveil_invocation() {
    for (text, expected_staging, expected_routing) in [
        ("Destroy target creature.\nSurveil 2.", true, true),
        ("Destroy target creature.", false, true),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000220",
            "name": "Generic Destruction Survey",
            "layout": "normal",
            "mana_cost": "{3}{B}{B}",
            "type_line": "Sorcery",
            "oracle_text": text,
        })
        .to_string();
        let pack = crate::game::test_support::oracle_fixture_pack(&source);
        let definition = &pack.catalog().abilities[0];
        let (program, _) = pack
            .verified_program(definition.primary_program().unwrap())
            .unwrap();
        assert_eq!(super::handles(program), expected_staging);
        assert_eq!(
            super::supports_invocation(definition, program),
            expected_routing
        );
    }
}
