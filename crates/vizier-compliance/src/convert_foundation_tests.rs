//! Convert uses the existing face-state action at both recipient boundaries.
#[test]
fn original_grouped_token_draw_retains_exact_count() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "foundation/05-effects/token-combat-damage-grouped-original",
        include_bytes!("testdata/token-combat-damage-grouped-original.mtg").as_slice(),
        include_str!("testdata/token-combat-damage-grouped-original.check"),
    )]);
}

#[test]
fn single_faced_copy_has_the_convert_trigger_but_cannot_create_its_token() {
    let source =
        include_str!("../../../compliance/cases/foundation/05-effects/convert-failed-no-token.mtg");
    let cast = "  A cast \"Sol Ring\" as $spell;";
    assert!(source.contains(cast));
    let prefix = source.replace(cast, "  A cast \"Sol Ring\" as $spell hold;");
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "single-faced Soundwave copy with pending cast trigger",
            prefix.as_bytes(),
            "legal;\nstack.objects = [$spell, $created_ability_1];\n$created_ability_1.controller = A;\n",
        ),
        (
            "foundation/05-effects/convert-failed-no-token-original",
            include_bytes!("testdata/convert-failed-no-token-original.mtg").as_slice(),
            include_str!("testdata/convert-failed-no-token-original.check"),
        ),
    ]);
}

#[test]
fn original_valiant_counter_operand_remains_paired() {
    let template = include_str!("testdata/counter-variant-original.mtg");
    let source = vizier_compliance_core::template::expand_input(template, None).unwrap();
    let check = vizier_compliance_core::template::expand_check(
        include_str!("testdata/counter-variant-original.check"),
        template,
        None,
    )
    .unwrap();
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "foundation/valiant/counter-variant-original",
        source.as_bytes(),
        &check,
    )]);
}

pub(crate) fn convert_faces_and_near_miss_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/05-effects/convert-front-to-back", 0),
        ("foundation/05-effects/token-combat-damage-grouped", 0),
        ("foundation/05-effects/token-damage-copy-cast", 0),
        ("foundation/05-effects/token-damage-copy-declined", 0),
        ("foundation/05-effects/token-damage-graveyard-exact", 0),
        ("foundation/05-effects/token-damage-graveyard-sorcery", 0),
        (
            "foundation/05-effects/token-damage-graveyard-wrong-amount",
            0,
        ),
        (
            "foundation/05-effects/token-damage-graveyard-wrong-player",
            0,
        ),
        ("foundation/05-effects/token-damage-graveyard-wrong-type", 0),
        (
            "foundation/05-effects/token-combat-damage-nontoken-near-miss",
            0,
        ),
        ("foundation/05-effects/convert-odd-spell-token", 0),
        ("foundation/05-effects/convert-even-spell-token", 0),
        ("foundation/05-effects/convert-failed-no-token", 0),
        ("foundation/05-effects/convert-stacked-only-once", 0),
        ("foundation/05-effects/convert-back-to-front", 0),
        ("foundation/05-effects/convert-single-faced-near-miss", 0),
    ]);
    resolved_outcomes_agree_through_player_view();
}

fn resolved_outcomes_agree_through_player_view() {
    let cases: &[(&str, &[&str])] = &[
        (
            "convert-stacked-only-once",
            &[
                "$subject.name = \"Soundwave, Sonic Spy\";",
                "$created_token_1.name = \"Laserbeak\";",
            ],
        ),
        (
            "token-combat-damage-grouped",
            &[
                "A.hand.objects = [$drawn];",
                "A.library.objects = [$remaining];",
            ],
        ),
        (
            "token-damage-copy-cast",
            &[
                "$target.zone = exile;",
                "$observer.name = \"Soundwave, Superior Captain\";",
                "A.hand.objects = [$remaining];",
            ],
        ),
        ("token-damage-graveyard-exact", &["$target.zone = exile;"]),
        ("token-damage-graveyard-sorcery", &["$target.zone = exile;"]),
    ];
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let sources = cases
        .iter()
        .map(|(name, _)| {
            std::fs::read(root.join(format!("compliance/cases/foundation/05-effects/{name}.mtg")))
                .unwrap()
        })
        .collect::<Vec<_>>();
    let references = sources.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&references).unwrap();
    for ((name, expected), source) in cases.iter().zip(&sources) {
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = run(source, name, path);
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, 0, "{name}: {output}");
            for fact in expected
                .iter()
                .chain(std::iter::once(&"stack.objects = [];"))
            {
                assert!(
                    output.lines().any(|line| line == *fact),
                    "{name}: missing {fact}: {output}"
                );
            }
            if *name == "convert-stacked-only-once" {
                assert!(
                    !output.contains("$created_token_2.name"),
                    "{name}: converted twice: {output}"
                );
            }
        }
    }
}
