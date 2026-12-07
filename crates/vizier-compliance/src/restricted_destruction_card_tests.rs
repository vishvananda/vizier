//! Counterexamples retain the catalog spells and their canonical set fixtures.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

macro_rules! case_source {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}

pub(crate) fn catalog_destruction_enforces_each_target_restriction() {
    let cases = [
        (
            "Clear a Path",
            case_source!("DGM/clear-a-path"),
            "$defender",
            "$attacker",
        ),
        ("Plummet", case_source!("M11/plummet"), "$flyer", "$ground"),
        (
            "Wing Snare",
            case_source!("ULG/wing-snare"),
            "$flyer",
            "$ground",
        ),
        (
            "Defenestrate",
            case_source!("MID/defenestrate"),
            "$ground",
            "$flyer",
        ),
        (
            "Human Frailty",
            case_source!("AVR/human-frailty"),
            "$human",
            "$goblin",
        ),
        (
            "Eyeblight's Ending",
            case_source!("LRW/eyeblight-s-ending"),
            "$human",
            "$elf",
        ),
        (
            "Walk the Plank",
            case_source!("XLN/walk-the-plank"),
            "$human",
            "$merfolk",
        ),
        (
            "Rend Flesh",
            case_source!("CHK/rend-flesh"),
            "$human",
            "$spirit",
        ),
    ];
    let mut names = cases.map(|(name, _, _, _)| name).to_vec();
    names.extend([
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Urza's Bauble",
    ]);
    let compiler = CasePackCompiler::for_named_cards(&names).expect("catalog Oracle cards");
    for (name, source, valid, forbidden) in cases {
        let source = source.replace(
            "state {",
            "state { card \"Urza's Bauble\" as $artifact { owner = B; controller = B; zone = battlefield; }",
        );
        let parsed = parse_input(&source, "restricted-destruction.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        for target in [valid, forbidden, "$artifact", "A", "B"] {
            let header = source.split_once("actions {").unwrap().0;
            let attempted =
                format!("{header}actions {{ A cast \"{name}\" as $spell targeting {target}; }}");
            let input =
                elaborate_input(parse_input(&attempted, "target.mtg").unwrap(), &pack).unwrap();
            let executed =
                execute_fixture(build_fixture(&input, pack.clone()).unwrap(), &input).unwrap();
            let legal = target == valid;
            assert_eq!(
                executed.report.category,
                if legal {
                    CaseCategory::Legal
                } else {
                    CaseCategory::Illegal
                },
                "{name}: {target}"
            );
            assert_eq!(executed.report.outcomes.len(), 1, "{name}: {target}");
            assert_eq!(
                executed.report.outcomes[0].result(),
                if legal {
                    ActionResult::Committed
                } else {
                    ActionResult::Rejected
                }
            );
            if legal {
                assert!(executed.report.replay_checked);
                let output = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
                assert!(
                    output.contains(&format!("{valid}.zone = B.graveyard;")),
                    "{name}: {output}"
                );
                assert!(
                    output.contains(&format!("{forbidden}.zone = battlefield;")),
                    "{name}: {output}"
                );
            }
        }
    }
}
