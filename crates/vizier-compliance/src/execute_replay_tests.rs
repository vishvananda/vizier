use super::{BOLT, CaseCategory, ComplianceErrorKind, build_fixture};
use super::{elaborate_input, execute_fixture, parse_input, proto};
use crate::execute::terminal_replay_covers_fixture;

fn directive(kind: proto::runner_directive::Kind) -> proto::Action {
    proto::Action {
        kind: Some(proto::action::Kind::Runner(proto::RunnerDirective {
            kind: Some(kind),
        })),
        ..proto::Action::default()
    }
}

#[test]
fn only_terminal_explicit_replay_of_a_fresh_fixture_replaces_the_fallback() {
    crate::survival_foundation_tests::assert_survival_foundation();
    let replay = directive(proto::runner_directive::Kind::AssertReplay(true));
    let checkpoint = directive(proto::runner_directive::Kind::Checkpoint(true));
    let disabled = directive(proto::runner_directive::Kind::AssertReplay(false));
    for (actions, sufficient) in [
        (vec![], false),
        (vec![checkpoint.clone()], false),
        (vec![replay.clone()], true),
        (vec![checkpoint.clone(), replay.clone()], true),
        (vec![replay.clone(), checkpoint], false),
        (vec![replay, proto::Action::default()], false),
        (vec![disabled], false),
    ] {
        assert_eq!(terminal_replay_covers_fixture(false, &actions), sufficient);
        assert!(!terminal_replay_covers_fixture(true, &actions));
    }
}

#[test]
fn replay_deduplication_preserves_state_outcomes_and_rejections() {
    crate::mana_freeze_lock_packet_tests::nuisance_expires_after_exactly_one_controller_untap();

    crate::upkeep_transform_packet_tests::assigned_cards_use_per_player_previous_turn_thresholds();
    crate::entry_tapped_menace_packet_tests::embraal_bruiser_tracks_artifact_entry_and_departure();
    crate::upkeep_transform_tests::exemplar_sequence_transforms_both_ways_on_generic_subject();
    crate::upkeep_transform_tests::intervening_if_is_rechecked_before_transform_resolution();
    let parsed = parse_input(BOLT, "replay.mtg").expect("parse");
    let pack = crate::compile_fixture_pack(&parsed).expect("pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let baseline = execute_fixture(
        build_fixture(&input, pack.clone()).expect("fixture"),
        &input,
    )
    .expect("implicit replay");
    let replay = directive(proto::runner_directive::Kind::AssertReplay(true));
    let checkpoint = directive(proto::runner_directive::Kind::Checkpoint(true));
    for suffix in [
        vec![replay.clone()],
        vec![checkpoint.clone(), replay.clone()],
        vec![replay.clone(), checkpoint],
    ] {
        let mut explicit = input.clone();
        explicit.actions.extend(suffix);
        let result = execute_fixture(
            build_fixture(&explicit, pack.clone()).expect("fresh fixture"),
            &explicit,
        )
        .expect("explicit replay");
        assert!(result.report.replay_checked);
        assert_eq!(result.report.category, CaseCategory::Legal);
        assert_eq!(
            result.fixture.engine.state(),
            baseline.fixture.engine.state()
        );
        assert_eq!(result.report.outcomes.len(), explicit.actions.len());
        assert_eq!(
            result.report.outcomes[..input.actions.len()],
            baseline.report.outcomes
        );
        assert!(
            result.report.outcomes[input.actions.len()..]
                .iter()
                .all(|outcome| {
                    outcome.result == i32::from(proto::ActionResult::Committed)
                        && outcome.reason.is_none()
                })
        );
    }
    let mut invalid = input.clone();
    invalid
        .actions
        .push(directive(proto::runner_directive::Kind::AssertReplay(
            false,
        )));
    let error = execute_fixture(build_fixture(&invalid, pack).expect("fixture"), &invalid)
        .err()
        .expect("invalid directive cannot be skipped");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    // Preserve the old fallback contract for a caller supplying prior batches.
    let mut resumed = input;
    resumed.actions = vec![replay];
    let error = execute_fixture(baseline.fixture, &resumed)
        .err()
        .expect("prior batches do not use the fresh-fixture shortcut");
    assert_eq!(error.kind(), ComplianceErrorKind::EngineFault);
}
