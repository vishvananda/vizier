//! Recipient impact: new resolution-time creature counts, distinct graveyard card
//! types, printed token costs, composed temporary animation/grants, and a guarded
//! optional return of the immediate source successor. Shared owners are
//! `query_distinct`, the typed rules IR/query contracts, the existing copy and
//! continuous-effect programs, Magic's scoped query/optional-resolution hooks,
//! recipient successor hypotheses and observable predecessor search keys.
//! The canonical and paired generic fixtures below exercise initial views,
//! issued activations, token creation, combat, duration and optional decisions.
//! Local comparisons round-trip recipient views; unified integration admission
//! remains unverified by this packet.

#[path = "aura_packet_root_tests.rs"]
pub(crate) mod roots;

pub(crate) fn cards_and_foundations_agree_through_player_view() {
    animation_colors_and_repeated_triggers_have_the_printed_results();
    let oracle = include_str!("../../../fixtures/cards/aura-activated-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    crate::player_view_retained_cost_tests::compare_cases_with_oracle(
        &[
            ("sets/ROE/splinter-twin", 0),
            ("sets/SPM/friendly-neighborhood", 0),
            ("sets/M3C/tarmogoyf-nest", 0),
            ("sets/BOK/genju-of-the-fields", 0),
            ("foundation/05-effects/activated-copy-token-controller", 0),
            (
                "foundation/05-effects/controlled-creature-pump-locks-count",
                0,
            ),
            (
                "foundation/05-effects/named-token-distinct-graveyard-types",
                0,
            ),
            (
                "foundation/05-effects/attached-animation-repeated-damage-triggers",
                0,
            ),
            (
                "foundation/05-effects/attached-land-death-return-declined",
                0,
            ),
        ],
        &oracle,
    );
}

pub(crate) fn copy_readiness_and_count_pump_timing_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        (
            "foundation/05-effects/activated-copy-token-summoning-sickness",
            1,
        ),
        (
            "foundation/05-effects/controlled-creature-pump-sorcery-timing",
            1,
        ),
    ]);
}

fn animation_colors_and_repeated_triggers_have_the_printed_results() {
    let source = include_str!("testdata/attached-animation-repeated-damage-triggers-original.mtg");
    let colors = ["white", "blue", "black", "red", "green"];
    let sources =
        colors.map(|color| source.replace("2/5 white Spirit", &format!("2/5 {color} Spirit")));
    let references = sources.iter().map(String::as_bytes).collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&references).unwrap();
    for (color, source) in colors.iter().zip(&sources) {
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = run(source.as_bytes(), "generic animation colors", path);
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, 0, "{output}");
            for expected in [
                format!("$land.colors = [{color}];"),
                "A.life = 24;".into(),
                "B.life = 18;".into(),
                "stack.objects = [];".into(),
                "stack.pending_triggers = [];".into(),
            ] {
                assert!(
                    output.lines().any(|line| line == expected),
                    "missing {expected}: {output}"
                );
            }
        }
    }
}
