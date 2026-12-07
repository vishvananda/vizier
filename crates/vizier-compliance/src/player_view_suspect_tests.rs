//! Suspect uses the same typed action, designation and combat facts for both recipients.
use crate::player_view_sequence_tests::{checkpoint, pass, payment, ready, rebuild, submit};
use vizier_magic::{AbilityActivation, MagicCommand};
pub(crate) fn suspect_foundations_and_exemplars_agree_through_player_view() {
    compare_cases(&[
        ("foundation/05-effects/suspect-rejects-single-blocker", 1),
        ("foundation/05-effects/suspect-allows-two-blockers", 0),
        ("foundation/05-effects/suspect-cannot-block", 1),
        ("foundation/05-effects/suspect-untouched-can-block", 0),
        ("foundation/05-effects/suspect-zero-targets", 0),
        ("foundation/05-effects/suspect-no-longer-can-block", 0),
        ("foundation/05-effects/suspect-no-longer-single-blocker", 0),
        ("foundation/05-effects/suspect-uncleared-block-control", 1),
        ("foundation/05-effects/suspect-uncleared-menace-control", 1),
        ("sets/MKM/absolving-lammasu-death-decline", 0),
        ("sets/MKM/absolving-lammasu-death-fizzle", 0),
        (
            "foundation/05-effects/suspect-already-suspected-no-trigger",
            0,
        ),
        (
            "foundation/05-effects/suspect-intervening-condition-rechecked",
            0,
        ),
        ("foundation/05-effects/suspect-copy-is-not-suspected", 0),
        (
            "foundation/05-effects/suspect-blocking-before-ability-loss",
            0,
        ),
        (
            "foundation/05-effects/suspect-blocking-after-ability-loss",
            1,
        ),
        (
            "foundation/05-effects/suspect-menace-before-ability-loss",
            0,
        ),
        ("foundation/05-effects/suspect-menace-after-ability-loss", 1),
        ("foundation/05-effects/suspect-conditional-counters", 0),
        ("foundation/05-effects/suspect-returned-cannot-block", 1),
        ("foundation/05-effects/suspect-attack-declined", 0),
        ("foundation/05-effects/suspect-attack-accepted", 1),
        ("foundation/05-effects/suspect-departure-resets", 0),
        ("sets/MKM/rubblebelt-braggart", 0),
        ("sets/MKM/it-doesn-t-add-up", 0),
        ("sets/MKM/reasonable-doubt", 0),
        ("sets/MKM/repeat-offender", 0),
    ]);
}
pub(crate) fn suspect_designation_and_conditional_continuation_rebuild_for_both_recipients() {
    let mut fixture = ready(include_str!(
        "../../../compliance/cases/foundation/05-effects/suspect-conditional-counters.mtg"
    ));
    let player = fixture.players["A"];
    submit(
        &mut fixture.engine,
        player,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: fixture.objects["subject"],
                ability_ordinal: 0,
            },
        },
    );
    // The printed Repeat Offender has a mana activation cost. Complete its
    // pending payment before exercising priority and recipient roots.
    assert!(fixture.engine.pending_payment().is_some());
    payment(&mut fixture.engine, true);
    for boundary in 0..4 {
        for viewer in fixture.engine.players() {
            let graph = fixture.engine.semantic_reference_graph(viewer).unwrap();
            let mut root = rebuild(&fixture.engine, &graph).unwrap_or_else(|error| {
                panic!("suspect boundary {boundary}, viewer {viewer:?}: {error:?}")
            });
            let mut native = checkpoint(&fixture.engine);
            for recipient in fixture.engine.players() {
                assert_eq!(
                    root.semantic_reference_graph(recipient).unwrap(),
                    fixture.engine.semantic_reference_graph(recipient).unwrap()
                );
            }
            if boundary < 3 {
                pass(&mut root);
                pass(&mut native);
                for recipient in fixture.engine.players() {
                    assert_eq!(
                        root.semantic_reference_graph(recipient).unwrap(),
                        native.semantic_reference_graph(recipient).unwrap()
                    );
                }
            }
        }
        if boundary < 3 {
            pass(&mut fixture.engine);
        }
    }
}

fn compare_cases(cases: &[(&str, u8)]) {
    let compiler = crate::CasePackCompiler::for_oracle_sources(include_str!(
        "../../../fixtures/cards/foundation-suspect.jsonl"
    ))
    .unwrap();
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut failures = Vec::new();
    for (name, expected) in cases {
        let source =
            std::fs::read_to_string(root.join(format!("compliance/cases/{name}.mtg"))).unwrap();
        let parsed = crate::parse_input(&source, name).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let mut observations = Vec::new();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            vizier_magic::fault_capture::arm();
            let executed = crate::execute_fixture_with_path(
                crate::build_fixture(&input, pack.clone()).unwrap(),
                &input,
                path,
            )
            .unwrap_or_else(|error| panic!("{name} {path:?}: {error:?}"));
            let notes = vizier_magic::fault_capture::notes();
            vizier_magic::fault_capture::disarm();
            let category = if *expected == 1 {
                crate::CaseCategory::Illegal
            } else {
                crate::CaseCategory::Legal
            };
            if executed.report.category != category {
                failures.push(format!("{name} {path:?}: {:?}; {notes:?}", executed.report));
            }
            if executed.report.category == crate::CaseCategory::Legal {
                assert!(executed.report.replay_checked);
                observations.push(
                    crate::serialize_observation(&crate::observe(&executed, &input).unwrap())
                        .unwrap(),
                );
            }
        }
        if observations.len() == 2 {
            assert_eq!(observations[0], observations[1], "{name}");
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
