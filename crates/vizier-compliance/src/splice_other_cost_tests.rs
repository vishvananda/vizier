//! Native and replay proof of typed splice payments; recipient admission remains unverified.
use crate::CaseCategory;
fn run(source: &str, category: CaseCategory) -> String {
    static COMPILER: std::sync::OnceLock<crate::CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        crate::CasePackCompiler::for_named_cards(&[
            "Plains", "Island", "Swamp", "Mountain", "Forest",
        ])
        .unwrap()
    });
    crate::splice_nonmana_tests::run_with_compiler(compiler, source, category)
}

macro_rules! private_case {
    ($name:literal) => {
        (
            include_str!(concat!("testdata/", $name, ".mtg")),
            include_str!(concat!("testdata/", $name, ".check")),
        )
    };
}

macro_rules! case {
    ($name:literal) => {
        (
            include_str!(concat!(
                "../../../compliance/cases/foundation/02-casting/splice-",
                $name,
                ".mtg"
            )),
            include_str!(concat!(
                "../../../compliance/cases/foundation/02-casting/splice-",
                $name,
                ".check"
            )),
        )
    };
}

pub(crate) fn other_splice_payments_execute_replay_and_preserve_unselected_resources() {
    for (source, expected) in [
        case!("exile-paid"),
        case!("exile-declined"),
        private_case!("splice-return-paid"),
        private_case!("splice-life-paid"),
        case!("conditional-no-swamp"),
    ] {
        let observed = run(source, CaseCategory::Legal);
        for fact in expected
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            assert!(
                observed.lines().any(|line| line == fact),
                "missing {fact}: {observed}"
            );
        }
    }
}

pub(crate) fn exile_splice_refuses_wrong_graveyard_zone_count_duplicate_and_host() {
    for (source, _) in [
        case!("exile-wrong-graveyard"),
        case!("exile-wrong-zone"),
        case!("exile-short-payment"),
        case!("exile-duplicate"),
        case!("exile-non-arcane"),
    ] {
        run(source, CaseCategory::Illegal);
    }
}

pub(crate) fn return_and_life_splice_refuse_ineligible_payments_and_targets() {
    for (source, _) in [
        private_case!("splice-return-wrong-controller"),
        private_case!("splice-return-wrong-subtype"),
        private_case!("splice-life-forbidden"),
        case!("conditional-black-target"),
    ] {
        run(source, CaseCategory::Illegal);
    }
}

pub(crate) fn horobis_whisper_splices_then_casts_through_catalog_admission() {
    let source = serde_json::from_str::<vizier_content_magic::CardSource>(r#"{"oracle_id":"2447f1f4-3569-4afb-a119-2ad9778eaf39","name":"Horobi's Whisper","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Instant — Arcane","oracle_text":"If you control a Swamp, destroy target nonblack creature.\nSplice onto Arcane—Exile four cards from your graveyard. (As you cast an Arcane spell, you may reveal this card from your hand and pay its splice cost. If you do, add this card's effects to that spell.)","keywords":["Splice"]}"#).unwrap();
    let compiler = crate::CasePackCompiler::for_named_cards_with_sources(
        &[
            "Horobi's Whisper",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ],
        &[source],
    )
    .unwrap();
    let parsed = crate::parse_input(
        include_str!("../../../compliance/cases/sets/BOK/horobi-s-whisper.mtg"),
        "horobi.mtg",
    )
    .unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let executed = crate::execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{:?}",
        executed.report
    );
    assert!(executed.report.replay_checked);
    let observed =
        crate::serialize_observation(&crate::observe(&executed, &input).unwrap()).unwrap();
    for fact in include_str!("../../../compliance/cases/sets/BOK/horobi-s-whisper.check")
        .lines()
        .filter(|line| !line.is_empty() && *line != "legal;")
    {
        assert!(
            observed.lines().any(|line| line == fact),
            "missing {fact}: {observed}"
        );
    }
}

pub(crate) fn singular_return_declined_life_and_resolution_time_condition_execute() {
    for (source, expected) in [
        private_case!("splice-return-single"),
        private_case!("splice-life-declined"),
        case!("conditional-swamp-removed"),
    ] {
        let observed = run(source, CaseCategory::Legal);
        for fact in expected
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            assert!(
                observed.lines().any(|line| line == fact),
                "missing {fact}: {observed}"
            );
        }
    }
}

#[test]
fn unprinted_splice_life_payments_match_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "splice-life-paid",
            include_bytes!("testdata/splice-life-paid.mtg"),
            include_str!("testdata/splice-life-paid.check"),
        ),
        (
            "splice-life-declined",
            include_bytes!("testdata/splice-life-declined.mtg"),
            include_str!("testdata/splice-life-declined.check"),
        ),
        (
            "splice-life-forbidden",
            include_bytes!("testdata/splice-life-forbidden.mtg"),
            include_str!("testdata/splice-life-forbidden.check"),
        ),
    ]);
}

#[test]
fn hypothetical_nonmana_splice_payments_match_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "splice-nonmana-creatures",
            include_bytes!("testdata/splice-nonmana-creatures.mtg"),
            include_str!("testdata/splice-nonmana-creatures.check"),
        ),
        (
            "splice-return-paid",
            include_bytes!("testdata/splice-return-paid.mtg"),
            include_str!("testdata/splice-return-paid.check"),
        ),
        (
            "splice-return-single",
            include_bytes!("testdata/splice-return-single.mtg"),
            include_str!("testdata/splice-return-single.check"),
        ),
        (
            "splice-return-wrong-controller",
            include_bytes!("testdata/splice-return-wrong-controller.mtg"),
            include_str!("testdata/splice-return-wrong-controller.check"),
        ),
        (
            "splice-return-wrong-subtype",
            include_bytes!("testdata/splice-return-wrong-subtype.mtg"),
            include_str!("testdata/splice-return-wrong-subtype.check"),
        ),
    ]);
}

#[test]
fn hypothetical_creature_splice_rebuilds_independent_recipient_roots() {
    let source = include_str!("testdata/splice-nonmana-creatures.mtg").replacen(
        "tags = [",
        "tags = [\"boundary:recipient-root-order\", ",
        1,
    );
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "creature-splice-independent-roots",
        source.as_bytes(),
        include_str!("testdata/splice-nonmana-creatures.check"),
    )]);
}
