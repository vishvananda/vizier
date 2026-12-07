//! The same Oracle fixtures execute through native and both recipient boundaries.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

fn run_case(source: &str, expected: &str) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    static PRINTED_COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = if source.contains("6ff995f9-080d-4316-8fbe-39bf195db91b") {
        PRINTED_COMPILER.get_or_init(|| {
            let bola = serde_json::from_str(include_str!("testdata/bola-slinger.jsonl")).unwrap();
            CasePackCompiler::for_named_cards_with_sources(
                &[
                    "Bola Slinger",
                    "Clone",
                    "Crashing Drawbridge",
                    "Sol Ring",
                    "Colossodon Yearling",
                    "Urza's Bauble",
                    "Grizzly Bears",
                ],
                &[bola],
            )
            .unwrap()
        })
    } else {
        COMPILER.get_or_init(|| CasePackCompiler::for_named_cards(&[]).unwrap())
    };
    let parsed = parse_input(source, "backup-foundation.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut observations = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let executed =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path)
                .unwrap();
        let category = if expected.starts_with("illegal;") {
            CaseCategory::Illegal
        } else {
            CaseCategory::Legal
        };
        assert_eq!(
            executed.report.category, category,
            "{path:?}: {:?}",
            executed.report
        );
        if category == CaseCategory::Legal {
            assert!(executed.report.replay_checked);
            let text = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
            for assertion in expected
                .lines()
                .filter(|line| !line.is_empty() && *line != "legal;")
            {
                let matches = if let Some(field) = assertion.strip_suffix(" = absent;") {
                    !text
                        .lines()
                        .any(|line| line.starts_with(&format!("{field} = ")))
                } else {
                    text.lines().any(|line| line == assertion)
                };
                assert!(matches, "{path:?}: missing {assertion}\n{text}");
            }
            observations.push(text);
        }
    }
    if observations.len() == 2 {
        assert_eq!(observations[0], observations[1]);
    }
}

macro_rules! foundation_case {
    ($name:ident, $slug:literal) => {
        fn $name() {
            run_case(
                include_str!(concat!(
                    "../../../compliance/cases/foundation/05-effects/",
                    $slug,
                    ".mtg"
                )),
                include_str!(concat!(
                    "../../../compliance/cases/foundation/05-effects/",
                    $slug,
                    ".check"
                )),
            );
        }
    };
}
foundation_case!(copied_trigger_instances, "backup-copy-instances");
foundation_case!(activated_transfer, "backup-activated");
foundation_case!(expires_at_cleanup, "backup-expires");
foundation_case!(multiple_independent_triggers, "backup-multiple");
foundation_case!(noncreature_near_miss, "backup-noncreature");
foundation_case!(other_keywords, "backup-other");
foundation_case!(self_counters, "backup-self");
foundation_case!(source_leaves, "backup-source-leaves");
foundation_case!(triggered_transfer, "backup-triggered");
foundation_case!(
    triggered_opponent_creature,
    "backup-triggered-opponent-creature"
);
foundation_case!(
    triggered_friendly_rejected,
    "backup-triggered-friendly-rejected"
);

foundation_case!(duplicate_trigger_instances, "backup-duplicate-triggers");
foundation_case!(
    single_trigger_control,
    "backup-printed-single-trigger-control"
);

#[test]
fn printed_backup_trigger_count_and_copy_controls() {
    copied_trigger_instances();
    duplicate_trigger_instances();
    single_trigger_control();
}
foundation_case!(external_grant_near_miss, "backup-external-grant");
foundation_case!(target_leaves, "backup-target-leaves");

pub(crate) fn assert_foundations() {
    crate::dash_modular_packet_tests::death_greeters_champion();
    crate::dash_modular_packet_tests::backup_double_strike_expires_but_printed_double_strike_remains();

    copied_trigger_instances();
    activated_transfer();
    expires_at_cleanup();
    multiple_independent_triggers();
    noncreature_near_miss();
    other_keywords();
    self_counters();
    source_leaves();
    triggered_transfer();
    triggered_opponent_creature();
    triggered_friendly_rejected();
    duplicate_trigger_instances();
    external_grant_near_miss();
    target_leaves();
}

#[test]
fn hypothetical_backup_variants_preserve_zero_and_ordering() {
    for (source, check) in [
        (
            include_str!("testdata/backup-zero.mtg"),
            include_str!("testdata/backup-zero.check"),
        ),
        (
            include_str!("testdata/backup-no-following.mtg"),
            include_str!("testdata/backup-no-following.check"),
        ),
        (
            include_str!("testdata/backup-printed-order.mtg"),
            include_str!("testdata/backup-printed-order.check"),
        ),
        (
            include_str!("testdata/backup-copy-order.mtg"),
            include_str!("testdata/backup-copy-order.check"),
        ),
    ] {
        run_case(source, check);
    }
}

#[test]
fn original_backup_triggered_pump_agrees_through_both_boundaries() {
    run_case(
        include_str!("testdata/backup-triggered-original.mtg"),
        include_str!("testdata/backup-triggered-original.check"),
    );
}

#[test]
fn original_copied_and_duplicate_backup_triggers_remain_exact() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "private.backup.copy_instances_original",
            include_bytes!("testdata/backup-copy-instances-original.mtg").as_slice(),
            include_str!("testdata/backup-copy-instances-original.check"),
        ),
        (
            "private.backup.duplicate_triggers_original",
            include_bytes!("testdata/backup-duplicate-triggers-original.mtg").as_slice(),
            include_str!("testdata/backup-duplicate-triggers-original.check"),
        ),
    ]);
}
