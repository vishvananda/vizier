//! Borne Upon a Wind grants spell-only Flash timing through the Native and `PlayerView` boundaries.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use std::sync::OnceLock;
use vizier_content_magic::CardSource;
use vizier_protocol::vizier::test::compliance::v1 as proto;

const BORNE: &str = r#"{"oracle_id":"ce19962d-94f9-4b2b-b668-963c0acce308","name":"Borne Upon a Wind","layout":"normal","mana_cost":"{1}{U}","type_line":"Instant","oracle_text":"You may cast spells this turn as though they had flash.\nDraw a card.","colors":["U"],"color_identity":["U"],"keywords":[]}"#;

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: OnceLock<CasePackCompiler> = OnceLock::new();
    COMPILER.get_or_init(|| {
        let source: CardSource = serde_json::from_str(BORNE).unwrap();
        CasePackCompiler::for_named_cards_with_sources(
            &[
                "Borne Upon a Wind",
                "Alesha's Vanguard",
                "Bygone Colossus",
                "Insatiable Skittermaw",
                "Urza's Bauble",
                "Counterspell",
                "Island",
            ],
            &[source],
        )
        .unwrap()
    })
}

fn verify_legal(source: &str, check: &str) {
    let parsed = parse_input(source, "borne-flash-paired.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut observations = Vec::new();

    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let executed =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path)
                .unwrap_or_else(|error| panic!("{path:?}: {error}\n{source}"));
        assert_eq!(
            executed.report.category,
            CaseCategory::Legal,
            "{path:?}: {:?}",
            executed.report
        );
        assert!(executed.report.replay_checked);
        let output = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
        for assertion in check
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            assert!(
                output.lines().any(|line| line == assertion),
                "{path:?}: missing {assertion}\n{output}"
            );
        }
        observations.push(output);
    }

    assert_eq!(observations[0], observations[1]);
}

fn without_final_action(source: &str, action: &str) -> String {
    let line = format!("  {action};\n");
    let (before, after) = source
        .rsplit_once(&line)
        .unwrap_or_else(|| panic!("missing final action {action:?}\n{source}"));
    assert_eq!(after, "}\n", "the refused action must be final\n{source}");
    format!("{before}{after}")
}

fn verify_illegal_final(
    source: &str,
    action: &str,
    expected_native_reason: &str,
    prefix_check: &str,
) {
    // The public illegal case alone cannot distinguish an intended final
    // refusal from an earlier failure, so first run its exact action prefix.
    verify_legal(&without_final_action(source, action), prefix_check);

    let mut native_reason = None;
    let mut recipient_reason = None;

    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        // Keep recipient-root execution on the recipient leg, but let Native
        // dispatch the refused action so it can verify the real rule reason.
        let native_source;
        let path_source = match path {
            ExecutionPath::Native => {
                native_source = source.replacen("\"boundary:recipient-root-order\", ", "", 1);
                &native_source
            }
            ExecutionPath::PlayerView => source,
        };
        let parsed = parse_input(path_source, "borne-flash-negative.mtg").unwrap();
        let pack = compiler().compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        match execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path)
        {
            Ok(executed) => {
                assert_eq!(
                    executed.report.category,
                    CaseCategory::Illegal,
                    "{path:?}: {:?}",
                    executed.report
                );
                assert_eq!(executed.report.outcomes.len(), input.actions.len());
                let (last, setup) = executed.report.outcomes.split_last().unwrap();
                assert!(
                    setup.iter().all(|outcome| matches!(
                        outcome.result(),
                        proto::ActionResult::Committed | proto::ActionResult::Suspended
                    )),
                    "setup must commit before the final refusal: {:?}",
                    executed.report
                );
                assert_eq!(last.result(), proto::ActionResult::Rejected);
                let reason = last
                    .reason
                    .as_deref()
                    .expect("rejected final action has a reason")
                    .to_owned();
                assert_eq!(executed.report.diagnostic.as_deref(), Some(reason.as_str()));
                match path {
                    ExecutionPath::Native => native_reason = Some(reason),
                    ExecutionPath::PlayerView => recipient_reason = Some(reason),
                }
            }
            Err(error)
                if path == ExecutionPath::PlayerView
                    && error.kind() == crate::ComplianceErrorKind::RecipientRejected =>
            {
                // A recipient may refuse an unavailable action before native
                // dispatch. Its exact action prefix was proved above.
                recipient_reason = Some("recipient-boundary refusal".to_owned());
            }
            Err(error) => panic!("{path:?}: {error}\n{source}"),
        }
    }

    assert_eq!(native_reason.as_deref(), Some(expected_native_reason));
    assert!(recipient_reason.is_some());
    if recipient_reason.as_deref() != Some("recipient-boundary refusal") {
        assert_eq!(recipient_reason, native_reason);
    }
}

#[test]
fn printed_borne_dash_and_void_cases_agree_through_both_recipients() {
    verify_legal(
        include_str!("../../../compliance/cases/foundation/02-casting/dash-opponent-end-step.mtg"),
        include_str!(
            "../../../compliance/cases/foundation/02-casting/dash-opponent-end-step.check"
        ),
    );
    verify_legal(
        include_str!("../../../compliance/cases/foundation/void/borne-opponent-warp-countered.mtg"),
        include_str!(
            "../../../compliance/cases/foundation/void/borne-opponent-warp-countered.check"
        ),
    );
}

#[test]
fn warp_and_land_refusals_reach_the_final_action_on_both_recipients() {
    verify_illegal_final(
        include_str!("../../../compliance/cases/foundation/02-casting/warp-same-turn-rejected.mtg"),
        "A cast $subject",
        "not_in_hand",
        "legal;\n$wind.zone = A.graveyard;\n$wind_draw.zone = A.hand;\n$subject.zone = exile;\nA.cards_drawn = 1;\nstack.objects = [];\n",
    );
    verify_illegal_final(
        include_str!(
            "../../../compliance/cases/foundation/02-casting/borne-flash-does-not-allow-land-play.mtg"
        ),
        "B play $land",
        "land_timing",
        "legal;\n$wind.zone = B.graveyard;\n$wind_draw.zone = B.hand;\n$land.zone = B.hand;\nB.cards_drawn = 1;\nstack.objects = [];\n",
    );
}
