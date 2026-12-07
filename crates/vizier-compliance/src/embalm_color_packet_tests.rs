//! Recipient impact: these cases compose existing embalm copy exceptions,
//! cycling, combat capacity, vigilance and recorded entry-color mana.
//! Owners are `compiler_embalm`, `token_embalm`, combat legality, entry values
//! and recorded-color mana. No representation or projection changes.
//! Positive proof: set.AKH.oketra-s-attendant, set.AKH.trueheart-duelist,
//! set.AKH.unwavering-initiate and set.CSP.coldsteel-heart. Negative proof:
//! `foundation.effects.embalm_rejects_nonempty_stack`,
//! `foundation.combat.additional_block_capacity_rejects_three_attackers` and
//! `foundation.mana.recorded_color_other_color_rejected`, selected in the shards.
//! Local paired execution checks each action boundary; unified integration
//! recipient admission remains unverified without its source-bound report.

use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

const EMBALM_CASES: [(&str, &str); 3] = [
    (
        "Oketra's Attendant",
        include_str!("../../../compliance/cases/sets/AKH/oketra-s-attendant.mtg"),
    ),
    (
        "Trueheart Duelist",
        include_str!("../../../compliance/cases/sets/AKH/trueheart-duelist.mtg"),
    ),
    (
        "Unwavering Initiate",
        include_str!("../../../compliance/cases/sets/AKH/unwavering-initiate.mtg"),
    ),
];

pub(crate) fn embalmed_cards_have_no_mana_cost_and_preserve_their_abilities() {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Oketra's Attendant",
        "Trueheart Duelist",
        "Unwavering Initiate",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ])
    .unwrap();
    for (name, source) in EMBALM_CASES {
        let parsed = parse_input(source, name).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let mut native = None;
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute_fixture_with_path(
                build_fixture(&input, pack.clone()).unwrap(),
                &input,
                path,
            )
            .unwrap_or_else(|error| panic!("{name} {path:?}: {error}"));
            assert_eq!(result.report.category, CaseCategory::Legal, "{name}");
            assert!(result.report.replay_checked, "{name}");
            assert_eq!(result.report.outcomes.len(), input.actions.len());
            let engine = &result.fixture.engine;
            let aliases = crate::observe::live_aliases(engine, &result.lineages);
            let token = aliases["created_token_1"];
            let representation = engine
                .state()
                .active_object(token)
                .unwrap()
                .representation
                .card_like()
                .unwrap();
            assert_eq!(
                representation.copy.as_ref().unwrap().copiable.mana_cost,
                None,
                "{name}: embalm removes the copied mana cost"
            );
            let original = aliases["embalm"];
            let original = engine.current_characteristics(original).unwrap();
            let copy = engine.current_characteristics(token).unwrap();
            assert_eq!(copy.abilities, original.abilities, "{name}");
            assert_eq!(copy.keywords, original.keywords, "{name}");
            let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
            if let Some(expected) = &native {
                assert_eq!(&output, expected, "{name}: paired observation");
            } else {
                native = Some(output);
            }
        }
    }
}

pub(crate) fn coldsteel_hearts_record_independent_colors_through_player_view() {
    let source = include_str!("../../../compliance/cases/sets/CSP/coldsteel-heart.mtg");
    let compiler = CasePackCompiler::for_named_cards(&[
        "Coldsteel Heart",
        "Voltaic Key",
        "Yoked Ox",
        "Urza's Bauble",
        "Mending Touch",
        "Reach Through Mists",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ])
    .unwrap();
    let parsed = parse_input(source, "Coldsteel Heart").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut native = None;
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path)
                .unwrap();
        assert_eq!(result.report.category, CaseCategory::Legal);
        assert_eq!(result.report.outcomes.len(), input.actions.len());
        assert!(result.report.replay_checked);
        let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
        for fact in [
            "$entry_heart.tapped = true;",
            "$mana_heart.tapped = true;",
            "$blue_heart.tapped = true;",
            "$green_spell.zone = A.graveyard;",
            "$blue_spell.zone = A.graveyard;",
        ] {
            assert!(output.lines().any(|line| line == fact), "{fact}\n{output}");
        }
        if let Some(expected) = &native {
            assert_eq!(&output, expected);
        } else {
            native = Some(output);
        }
    }
}

pub(crate) fn embalm_and_blocking_rejections_through_both_paths() {
    // Recipient admission can reject an illegal action before native dispatch.
    // The adapter distinguishes that refusal from missing PlayerView coverage.
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/05-effects/embalm-rejects-battlefield", 1),
        ("foundation/05-effects/embalm-rejects-end-step", 1),
        ("foundation/05-effects/embalm-rejects-foreign-graveyard", 1),
        ("foundation/05-effects/embalm-rejects-nonempty-stack", 1),
        ("foundation/05-effects/embalm-rejects-opponent-turn", 1),
        ("foundation/05-effects/embalm-rejects-unpaid-mana", 1),
        (
            "foundation/03-combat/additional-block-capacity-rejects-three-attackers",
            1,
        ),
    ]);
}

/// Preserve hypothetical zero-cost and existing-Zombie copy semantics internally.
pub(crate) fn zero_cost_zombie_copy_cases_agree_through_player_view() {
    let cases: [(&[u8], &str); 2] = [
        (
            include_bytes!("testdata/embalm-zero-cost.mtg"),
            include_str!("testdata/embalm-zero-cost.check"),
        ),
        (
            include_bytes!("testdata/eternalize-zero.mtg"),
            include_str!("testdata/eternalize-zero.check"),
        ),
    ];
    let mut execute =
        crate::adapter::fixture_session_for_sources(&cases.map(|(source, _)| source)).unwrap();
    for (source, expected) in cases {
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute(source, "zero-cost-zombie-copy", path);
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, 0, "{path:?}: {output}");
            for fact in expected
                .lines()
                .filter(|line| !line.is_empty() && *line != "legal;")
            {
                assert!(
                    output.lines().any(|line| line == fact),
                    "{path:?}: missing {fact}: {output}"
                );
            }
        }
    }
}
