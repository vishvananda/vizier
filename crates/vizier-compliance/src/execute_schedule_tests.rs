use super::*;
use vizier_content_magic::{
    AbilityAst, AbilityZone, DelayedObjectEvent, EffectDuration, EffectRecipient, EffectSpec,
    GrantedKeyword, NumberExpr,
};
use vizier_magic::CardPack;

fn pack() -> CardPack {
    static PACK: std::sync::OnceLock<CardPack> = std::sync::OnceLock::new();
    PACK.get_or_init(|| {
        let ruleset = vizier_content_magic::default_ruleset().unwrap();
        let seed = crate::oracle_fixture_compiler().compile_json_line(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000620","name":"Seed","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: Target creature gains islandwalk until end of turn. When that creature dies this turn, destroy this artifact."}"#,
            &ruleset,
        ).unwrap();
        let mut cards = Vec::new();
        for (index, name) in ["Source", "Zone"].into_iter().enumerate() {
            let source = serde_json::from_value(serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-{:012}", 621 + index),
                "name": name, "layout": "normal", "type_line": "Creature", "power": "2", "toughness": "3",
            })).unwrap();
            let mut ast = seed.abilities[0].ast.clone();
            let AbilityAst::ActivatedEffects { targets, effects, duration, .. } = &mut ast else { panic!("activated seed"); };
            let recipient = if index == 0 { EffectRecipient::Source } else { EffectRecipient::Target };
            *duration = Some(EffectDuration::UntilEndOfTurn);
            *effects = vec![if index == 0 {
                targets.clear();
                EffectSpec::Pump { power: NumberExpr::Constant(2), toughness: NumberExpr::Constant(3), recipient }
            } else { EffectSpec::PumpPowerByTargetPower { recipient } }];
            effects.extend([GrantedKeyword::Flying, GrantedKeyword::Trample].map(|keyword| EffectSpec::GrantKeyword { keyword, recipient }));
            effects.push(if index == 0 {
                EffectSpec::ScheduleEffect {
                boundary: vizier_content_magic::ScheduleBoundaryKind::any(vizier_content_magic::ScheduleStep::End),
                unless_paid: None,
                effect: vizier_content_magic::ScheduledPayload::CapturedObject {
                    subject: vizier_content_magic::EffectRecipient::Source,
                    action: vizier_content_magic::ScheduledObjectAction::SacrificeByObjectController,
                },
            }
            } else {
                EffectSpec::CreateDelayedZoneChangeTrigger {
                    event: DelayedObjectEvent::ZoneChange {
                        from_zone: AbilityZone::Battlefield,
                        to_zone: AbilityZone::Graveyard,
                    },
                    subject: recipient,
                    effect: Box::new(EffectSpec::SacrificeBoundObject),
                }
            });
            cards.push(vizier_content_magic::compile_structured_card(source, &[vizier_content_magic::StructuredAbility { face_index: 0, ordinal: 0, ast }], &ruleset).unwrap());
        }
        for source in [
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000624","name":"Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"2"}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000625","name":"Removal","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Destroy target permanent."}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000626","name":"Bounce","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Return target creature to its owner's hand."}"#,
        ] { cards.push(crate::oracle_fixture_compiler().compile_json_line(source, &ruleset).unwrap()); }
        let compiled = vizier_content_magic::compile_catalog(&ruleset, cards, None, vizier_content_magic::CatalogRulesTextPolicy::RequireComplete).unwrap();
        CardPack::from_compiled_catalog(compiled.catalog, compiled.ruleset, compiled.canonical_hash).unwrap()
    }).clone()
}

fn run(name: &str, actions: &str) -> super::super::ExecutedFixture {
    let source = format!(
        r#"
compliance = 3;
id = "foundation.effects.crossed_schedule";
case = "Captured scheduling composes independent fields";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
state {{
  turn {{ number = 2; active = A; phase = postcombat_main; step = none; upcoming = [B, A]; }}
  priority {{ holder = A; started_with = A; passed = []; }}
  card "{name}" as $source {{ owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }}
  card "Subject" as $target {{ owner = B; controller = B; zone = battlefield; }}
}}
actions {{ {actions} }}
"#
    );
    let pack = pack();
    let input =
        elaborate_input(parse_input(&source, "crossed-schedule.mtg").unwrap(), &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let result = execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        result.report.category,
        CaseCategory::Legal,
        "{:?}",
        result.report.diagnostic
    );
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    assert!(result.report.replay_checked);
    result
}

fn keywords(result: &super::super::ExecutedFixture, alias: &str, stats: (i64, i64)) {
    let values = result
        .fixture
        .engine
        .current_characteristics(result.fixture.objects[alias])
        .unwrap();
    assert_eq!(
        (values.power.unwrap().get(), values.toughness.unwrap().get()),
        stats
    );
    for keyword in ["Flying", "Trample"] {
        let id = pack()
            .catalog()
            .registries
            .keywords
            .id_for(keyword)
            .unwrap();
        assert!(values.keywords.contains(&id));
    }
}

#[test]
fn source_keyword_and_stat_group_survives_until_its_scheduled_sacrifice() {
    crate::combat_draw_packet_review_tests::see_red_tracks_any_attack_and_only_its_controllers_end_step();

    crate::entry_reduction_packet_tests::cryologist_warp_exiles_at_end_step_recasts_later_and_does_not_repeat();
    crate::fading_foundation_tests::chamber_entry_upkeeps_life_and_sacrifice_agree_through_both_recipients();
    crate::fading_foundation_tests::skyshroud_entry_upkeeps_and_sacrifice_agree_through_both_recipients();

    crate::flying_upkeep_packet_tests::phasing_returns_each_card_and_aura_before_untap_and_hides_it_while_out();
    crate::flying_upkeep_packet_tests::phasing_rechecks_targets_at_resolution_foundation();
    crate::ritual_of_steel_packet_tests::draw_occurs_once_and_bonus_persists_into_later_turns();
    let activation = "A activate $source ability printed 1;";
    let active = run("Source", activation);
    keywords(&active, "source", (4, 6));
    let after = run(
        "Source",
        &format!(
            "{activation} {}",
            "A pass priority; B pass priority;".repeat(2)
        ),
    );
    assert!(
        after
            .fixture
            .engine
            .current_characteristics(after.fixture.objects["source"])
            .is_err()
    );
    assert!(
        after
            .fixture
            .engine
            .current_characteristics(after.fixture.objects["target"])
            .is_ok()
    );
}

#[test]
fn zone_schedule_keeps_snapshot_keywords_and_source_payload_independent() {
    crate::fading_foundation_tests::cloudskate_entry_upkeeps_and_flying_agree_through_both_recipients();

    crate::haste_hexproof_packet_tests::hellspark_normal_end_step_and_unearth_end_step_and_bounce();
    crate::haste_hexproof_packet_tests::source_sacrifice_and_variable_power_counter_foundations_cover_both_recipients();

    crate::ritual_of_steel_packet_tests::departure_before_entry_trigger_resolution_preserves_the_draw();
    let activation = "A activate $source ability printed 1 targeting $target;";
    let active = run("Zone", activation);
    keywords(&active, "target", (4, 2));
    let after = run(
        "Zone",
        &format!("{activation} A cast \"Removal\" as $spell targeting $target;"),
    );
    assert!(
        after
            .fixture
            .engine
            .current_characteristics(after.fixture.objects["target"])
            .is_err()
    );
    assert!(
        after
            .fixture
            .engine
            .current_characteristics(after.fixture.objects["source"])
            .is_err()
    );
    let bounced = run(
        "Zone",
        &format!("{activation} A cast \"Bounce\" as $spell targeting $target;"),
    );
    assert!(
        bounced
            .fixture
            .engine
            .current_characteristics(bounced.fixture.objects["target"])
            .is_err()
    );
    assert!(
        bounced
            .fixture
            .engine
            .current_characteristics(bounced.fixture.objects["source"])
            .is_ok()
    );
}
