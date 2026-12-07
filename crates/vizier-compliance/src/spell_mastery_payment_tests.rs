//! The printed counter case covers the payment-to-scry continuation and replay.
//! Shared owners are the source-count IR guard, `query_aggregate` and the typed
//! resolution cursor. Paired native/recipient execution proves the issued scry
//! continuation, post-counter count, paid/unpaid paths and replay. Foundation
//! positive/negative pairs also retain live/static threshold rechecks.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

#[test]
pub(crate) fn counter_payment_can_open_a_scry_group_and_rechecks_the_post_counter_graveyard() {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Wastes",
        "Calculated Dismissal",
        "Divination",
        "Memnite",
        "Opt",
        "Reach Through Mists",
    ])
    .unwrap();
    let original =
        include_str!("../../../compliance/cases/foundation/spell-mastery/own-counter-recheck.mtg");
    for positive in [true, false] {
        let source = if positive {
            original.to_owned()
        } else {
            original
                .replace(
                    "  card oracle \"713332c1-5bd8-400f-bfff-c1ca0697a043\" as $seed { owner = A; zone = graveyard; }\n",
                    "",
                )
                .replace(
                    "  A choose for $subject choice 0 = ordered [$second];\n",
                    "",
                )
        };
        if !positive {
            assert!(!source.contains(" as $seed "));
        }
        let parsed = parse_input(&source, "spell-mastery-payment.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute_fixture_with_path(
                build_fixture(&input, pack.clone()).unwrap(),
                &input,
                path,
            )
            .unwrap();
            assert_eq!(
                result.report.category,
                CaseCategory::Legal,
                "{:?}",
                result.report
            );
            assert_eq!(result.report.outcomes.len(), input.actions.len());
            assert!(result.report.replay_checked);
            let text = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
            let order = if positive {
                "A.library.objects = [$second, $bottom, $first];"
            } else {
                "A.library.objects = [$bottom, $second, $first];"
            };
            assert!(text.contains(order), "{text}");
            assert!(text.contains("A.life = 20;"), "{text}");
        }
    }
    let source = include_str!("../../../compliance/cases/sets/ORI/calculated-dismissal.mtg");
    let parsed = parse_input(source, "mastery-cross-player-payment.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path)
                .unwrap();
        assert_eq!(
            result.report.category,
            CaseCategory::Legal,
            "{path:?}: {:?}",
            result.report
        );
        assert!(result.report.replay_checked);
        let text = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
        for line in include_str!("../../../compliance/cases/sets/ORI/calculated-dismissal.check")
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            assert!(
                text.lines().any(|actual| actual == line),
                "{path:?}: missing {line}\n{text}"
            );
        }
    }
}
