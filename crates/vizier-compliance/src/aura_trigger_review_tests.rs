//! Recipient impact: existing counter, draw, power and hand queries compose with
//! granted untap/attack and attached-death triggers. Per-turn limits use object
//! designations keyed by granting source and definition in `trigger_once_each_turn`.
//! Source counters use the existing LKI reference query; counter-then-power draws
//! use the ordinary instruction cursor. Unified integration admission remains
//! unverified. The fixture tests check each boundary through serialized views for
//! both recipients, including initial views, optional choices, departure and resolution.
use crate::ExecutionPath;

fn run(keys: &[&str], path: ExecutionPath) {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/06-triggers"
    ));
    let sources = keys
        .iter()
        .map(|key| std::fs::read(root.join(format!("aura-{key}.mtg"))).unwrap())
        .collect::<Vec<_>>();
    let references = sources.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&references).unwrap();
    let mut failures = Vec::new();
    for (key, source) in keys.iter().zip(&sources) {
        let expected = std::fs::read_to_string(root.join(format!("aura-{key}.check"))).unwrap();
        let result = execute(source, key, path);
        let output = String::from_utf8_lossy(&result.output);
        let missing = expected
            .lines()
            .filter(|line| !line.is_empty())
            .filter(|fact| !output.lines().any(|line| line.trim() == fact.trim()))
            .collect::<Vec<_>>();
        if result.code != 0 || !missing.is_empty() {
            failures.push(format!(
                "{key}: code {}; missing {missing:?}\n{output}",
                result.code
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub(crate) fn aura_trigger_foundations_run_natively() {
    run(
        &[
            "untap-reward",
            "untap-reward-new-grant",
            "untap-reward-multiple",
            "untap-reward-next-turn",
            "untap-reward-control",
            "page-research",
            "page-research-multiple",
            "page-research-declined",
            "page-research-exile",
            "hand-size",
            "hand-size-below",
            "hand-size-cleanup",
            "counter-growth",
            "counter-growth-below",
            "counter-growth-departed",
        ],
        ExecutionPath::Native,
    );
}

pub(crate) fn aura_trigger_foundations_run_through_player_views() {
    run(
        &[
            "untap-reward",
            "page-research",
            "hand-size",
            "counter-growth",
        ],
        ExecutionPath::PlayerView,
    );
}

pub(crate) fn independent_untap_grants_run_through_player_views() {
    run(
        &["untap-reward-new-grant", "untap-reward-multiple"],
        ExecutionPath::PlayerView,
    );
}

pub(crate) fn untap_limit_lifetimes_run_through_player_views() {
    run(
        &["untap-reward-next-turn", "untap-reward-control"],
        ExecutionPath::PlayerView,
    );
}

pub(crate) fn page_counter_choices_and_departures_run_through_player_views() {
    run(
        &[
            "page-research-multiple",
            "page-research-declined",
            "page-research-exile",
        ],
        ExecutionPath::PlayerView,
    );
}

pub(crate) fn attack_thresholds_and_cleanup_run_through_player_views() {
    run(
        &[
            "hand-size-below",
            "hand-size-cleanup",
            "counter-growth-below",
            "counter-growth-departed",
        ],
        ExecutionPath::PlayerView,
    );
}

pub(crate) fn hand_size_condition_is_rechecked_at_resolution() {
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        run(&["hand-size-resolution"], path);
    }
}
