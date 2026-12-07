use crate::{
    CaseCategory, CasePackCompiler, ComplianceErrorKind, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};

// These variants edit the source's printed mana cost or fabricate a basic
// nonland to isolate both halves of the filter. Keep them out of the corpus.
const BASIC: &str = include_str!("testdata/typecycling-basic-land-mutation-baseline.mtg");
const SUBTYPE: &str = include_str!("testdata/typecycling-plains-mutation-baseline.mtg");

#[test]
fn synthetic_artifactcycling_searches_by_card_type_on_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "synthetic-artifactcycling",
        include_bytes!("testdata/typecycling-artifact-original.mtg"),
        include_str!("testdata/typecycling-artifact-original.check"),
    )]);
}

const COUGAR: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/sets/SCG/chartooth-cougar.mtg"
));
const AURA: &str = include_str!("testdata/sets-MH2-world-weary-mutation.mtg");

fn run(source: &str, legal: bool) -> String {
    let parsed = parse_input(source, "typecycling-counterexample.mtg").unwrap();
    let compiler = CasePackCompiler::for_named_cards(&[
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "World-Weary",
        "Chartooth Cougar",
        "Colossapede",
        "Demystify",
        "Maze of Ith",
    ])
    .unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let result = match execute_fixture(fixture, &input) {
        Ok(result) => result,
        Err(error) => {
            assert!(!legal, "{error}");
            assert_eq!(error.kind(), ComplianceErrorKind::Invalid, "{error}");
            return error.to_string();
        }
    };
    assert_eq!(
        result.report.category == CaseCategory::Legal,
        legal,
        "{:?}",
        result.report
    );
    if !legal {
        return format!("{:?}", result.report);
    }
    assert!(result.report.replay_checked);
    if source.contains("choice 0 = $") {
        for player in result.fixture.players.values() {
            assert!(result.fixture.engine.batches().iter().flat_map(|batch| &batch.events).any(|event| {
                matches!(&event.kind, vizier_magic::state::MagicEventKind::ObjectKnowledgeGranted { viewer, grants, .. }
                    if viewer == player && !grants.is_empty())
            }), "the found card must be revealed to each player");
        }
    }
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

pub(crate) fn basic_landcycling_filters_both_types_and_allows_finding_nothing() {
    let source = BASIC.replace(
        "abilities { activated typecycling basic_land { mana_cost = [colored blue 1]; } }",
        "oracle_text = \"Basic landcycling {U}\";",
    );
    let output = run(&source, true);
    assert!(output.contains("$basic.zone = A.hand;"), "{output}");
    assert!(output.contains("A.library.identity_epoch = 1;"), "{output}");
    run(
        &source.replace("choice 0 = $basic", "choice 0 = $nonbasic"),
        false,
    );
    run(
        &source.replace(
            "types = [land]; subtypes = [plains]; }",
            "types = [artifact]; subtypes = [plains]; }",
        ),
        false,
    );
    let output = run(&source.replace("choice 0 = $basic", "choice 0 = []"), true);
    assert!(output.contains("$basic.zone = A.library;"), "{output}");
    assert!(output.contains("A.library.identity_epoch = 1;"), "{output}");
    let no_match = source
        .replace("supertypes = [basic]; ", "")
        .replace("  A choose for $cycler choice 0 = $basic;\n", "");
    let output = run(&no_match, true);
    assert!(output.contains("A.library.identity_epoch = 1;"), "{output}");
    assert!(output.contains("$cycler.zone = A.graveyard;"), "{output}");
}

pub(crate) fn forest_and_mountaincycling_find_nonbasic_subtypes_and_reject_other_lands() {
    for subtype in ["Forest", "Mountain"] {
        let source = SUBTYPE
            .replace(
                "abilities { activated typecycling subtype plains { mana_cost = [generic 2]; } }",
                &format!("oracle_text = \"{subtype}cycling {{2}}\";"),
            )
            .replace(
                "subtypes = [plains]",
                &format!("subtypes = [{}]", subtype.to_lowercase()),
            );
        let output = run(&source, true);
        assert!(output.contains("$plains.zone = A.hand;"), "{output}");
        run(
            &source.replace("choice 0 = $plains", "choice 0 = $other"),
            false,
        );
        let output = run(&source.replace("choice 0 = $plains", "choice 0 = []"), true);
        assert!(output.contains("$plains.zone = A.library;"), "{output}");
    }
}

pub(crate) fn landcycling_requires_its_mana_and_a_source_in_hand() {
    let source = BASIC.replace(
        "abilities { activated typecycling basic_land { mana_cost = [colored blue 1]; } }",
        "oracle_text = \"Basic landcycling {1}{B}\";",
    );
    let source = source.replace("pool = { blue: 1 };", "pool = { black: 1, colorless: 1 };");
    run(&source, true);
    run(
        &source.replace("black: 1, colorless: 1", "colorless: 2"),
        false,
    );
    run(&source.replace("black: 1, colorless: 1", "black: 1"), false);
    run(
        &source.replace("zone = hand;", "zone = battlefield;"),
        false,
    );
}

pub(crate) fn repeated_cougar_activations_expire_at_cleanup_after_restore() {
    let source = COUGAR
        .replace("state {", "state {\n  turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }\n  priority { holder = A; started_with = A; passed = []; }")
        .replace("  A choose for $cycler choice 0 = $mountain;", "  A choose for $cycler choice 0 = $mountain;\n  checkpoint;\n  A pass priority;\n  B pass priority;");
    let output = run(&source, true);
    assert!(output.contains("$cougar.power = 4;"), "{output}");
    assert!(output.contains("$cougar.toughness = 4;"), "{output}");
}

pub(crate) fn world_weary_modifier_ends_when_the_aura_leaves() {
    let source = AURA
        .replace("black: 7", "black: 7, white: 1")
        .replace("  A choose for $cycler choice 0 = $forest;", "  A choose for $cycler choice 0 = $forest;\n  A cast \"Demystify\" as $remove targeting $aura;");
    let output = run(&source, true);
    assert!(output.contains("$aura.zone = A.graveyard;"), "{output}");
    assert!(output.contains("$victim.power = 5;"), "{output}");
    assert!(output.contains("$victim.toughness = 5;"), "{output}");
}
