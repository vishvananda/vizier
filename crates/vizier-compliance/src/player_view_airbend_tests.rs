//! Paired recipient views, wire round trips and independent roots at every boundary.
pub(super) fn airbend_permissions_and_near_misses_use_recipient_roots() {
    run(&[
        ("foundation/airbend/x-zero", 0),
        ("foundation/airbend/reject-nonzero-x", 1),
        ("foundation/airbend/owner", 0),
        ("foundation/airbend/nonland", 0),
        ("foundation/airbend/ordinary-exile", 1),
        ("foundation/airbend/foreign-caster", 1),
        ("foundation/airbend/reject-land", 1),
        ("foundation/airbend/cast-not-play-land", 1),
    ]);
}
pub(super) fn airbend_targeting_and_bounded_entry_use_recipient_roots() {
    run(&[
        ("foundation/airbend/targeted-subject", 0),
        ("foundation/airbend/glider-staff-bounded-entry", 0),
        ("testdata/airbend-stack-original", 0),
    ]);
}
pub(super) fn airbend_spell_exemplars_use_recipient_roots() {
    run(&[
        ("sets/TLA/airbending-lesson", 0),
        ("sets/TLA/airbender-s-reversal", 0),
    ]);
}
pub(super) fn airbend_permanent_exemplars_use_recipient_roots() {
    run(&[("sets/TLA/glider-staff", 0), ("sets/TLE/monk-gyatso", 0)]);
}

#[test]
fn unprinted_bounded_airbend_group_keeps_exact_entry_and_plural_selection_on_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "airbend-bounded-entry-original",
        include_bytes!("testdata/airbend-bounded-entry-original.mtg").as_slice(),
        include_str!("testdata/airbend-bounded-entry-original.check"),
    )]);
}
fn run(cases: &[(&str, u8)]) {
    let compiler = crate::CasePackCompiler::for_oracle_sources(include_str!(
        "../../../fixtures/cards/airbend-foundation-exemplars.jsonl"
    ))
    .unwrap();
    for &(path, expected) in cases {
        let root = std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases"
        ));
        let source = if path == "testdata/airbend-stack-original" {
            include_str!("testdata/airbend-stack-original.mtg").to_owned()
        } else {
            std::fs::read_to_string(root.join(format!("{path}.mtg"))).unwrap()
        };
        let parsed = crate::parse_input(&source, path).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let mut observations = Vec::new();
        for execution in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let mut input = input.clone();
            if matches!(execution, crate::ExecutionPath::PlayerView) {
                input
                    .header
                    .as_mut()
                    .unwrap()
                    .tags
                    .push("boundary:recipient-root-order".to_owned());
            }
            let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
            let executed = match crate::execute_fixture_with_path(fixture, &input, execution) {
                Ok(executed) => executed,
                Err(error)
                    if expected == 1
                        && error.kind() == crate::ComplianceErrorKind::RecipientRejected =>
                {
                    continue;
                }
                Err(error) => panic!("{path} {execution:?}: {error}"),
            };
            assert_eq!(
                executed.report.category,
                if expected == 0 {
                    crate::CaseCategory::Legal
                } else {
                    crate::CaseCategory::Illegal
                },
                "{path} {execution:?}: {:?}",
                executed.report
            );
            if expected == 0 {
                assert!(executed.report.replay_checked, "{path} {execution:?}");
            }
            if expected == 0 {
                let observation = crate::observe(&executed, &input).unwrap();
                observations.push(crate::serialize_observation(&observation).unwrap());
            }
        }
        if expected == 0 {
            assert_eq!(observations[0], observations[1], "{path}");
            let expected = if path == "testdata/airbend-stack-original" {
                include_str!("testdata/airbend-stack-original.check").to_owned()
            } else {
                std::fs::read_to_string(root.join(format!("{path}.check"))).unwrap()
            };
            for fact in expected
                .lines()
                .filter(|line| !line.is_empty() && *line != "legal;")
            {
                assert!(
                    observations[0].lines().any(|line| line == fact),
                    "{path}: missing {fact} in {}",
                    observations[0]
                );
            }
        }
    }
}

#[test]
fn hypothetical_airbend_stack_spell_retains_paired_recipient_roots() {
    let source = include_str!("testdata/airbend-stack-original.mtg").replacen(
        "tags = [",
        "tags = [\"boundary:recipient-root-order\", ",
        1,
    );
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "airbend-stack-original",
        source.as_bytes(),
        include_str!("testdata/airbend-stack-original.check"),
    )]);
}
