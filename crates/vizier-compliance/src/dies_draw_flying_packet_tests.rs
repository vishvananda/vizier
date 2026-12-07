use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const CASES: [(&str, &str); 8] = [
    (
        "Ithilien Kingfisher",
        include_str!("testdata/sets-LTR-ithilien-kingfisher-mutation.mtg"),
    ),
    (
        "Kingfisher",
        include_str!("testdata/sets-UDS-kingfisher-mutation.mtg"),
    ),
    (
        "Palace Familiar",
        include_str!("testdata/sets-DTK-palace-familiar-mutation.mtg"),
    ),
    (
        "Runewing",
        include_str!("testdata/sets-RTR-runewing-mutation.mtg"),
    ),
    (
        "Messenger Drake",
        include_str!("testdata/sets-M14-messenger-drake-mutation.mtg"),
    ),
    (
        "Darkslick Drake",
        include_str!("testdata/sets-SOM-darkslick-drake-mutation.mtg"),
    ),
    (
        "Malcator's Watcher",
        include_str!("testdata/sets-LTR-ithilien-kingfisher-mutation.mtg"),
    ),
    (
        "Buzz Bots",
        include_str!("testdata/sets-TMT-buzz-bots-mutation.mtg"),
    ),
];

pub(crate) fn catalog_flyers_reject_ground_and_accept_flying_or_reach_blockers() {
    let mut names = CASES.iter().map(|(name, _)| *name).collect::<Vec<_>>();
    names.extend([
        "Swamp",
        "Mountain",
        "Island",
        "Balduvian Bears",
        "Aven Envoy",
        "Grappling Sundew",
    ]);
    let compiler = CasePackCompiler::for_named_cards(&names).expect("Oracle catalog");
    for (blocker, legal) in [
        ("Balduvian Bears", false),
        ("Aven Envoy", true),
        ("Grappling Sundew", true),
    ] {
        let source = blocking_case(CASES[0].1, blocker);
        let first = parse_input(&source, "flying-block.mtg").expect("parse");
        let pack = compiler.compile_fixture(&first).expect("pack");
        for (name, source) in CASES {
            // This migrated card now has generated cases; reuse the same blocking
            // setup while still exercising its own catalog definition.
            let source = source.replace("Ithilien Kingfisher", name);
            let source = blocking_case(&source, blocker);
            let parsed = parse_input(&source, "flying-block.mtg").expect("parse");
            assert_eq!(parsed.definitions, first.definitions);
            let input = elaborate_input(parsed, &pack).expect("elaborate");
            let fixture = build_fixture(&input, pack.clone()).expect("fixture");
            let executed = execute_fixture(fixture, &input).expect("execute");
            assert_eq!(
                executed.report.category,
                if legal {
                    CaseCategory::Legal
                } else {
                    CaseCategory::Illegal
                },
                "{name} blocked by {blocker}"
            );
            // Only the final block may reject: a failed setup proves no restriction.
            assert_eq!(executed.report.outcomes.len(), input.actions.len());
            let outcomes = &executed.report.outcomes;
            assert!(
                outcomes[..outcomes.len() - 1]
                    .iter()
                    .all(|outcome| outcome.result() == proto::ActionResult::Committed)
            );
            assert_eq!(
                outcomes.last().unwrap().result(),
                if legal {
                    proto::ActionResult::Committed
                } else {
                    proto::ActionResult::Rejected
                }
            );
            if legal {
                assert!(executed.report.replay_checked);
            }
        }
    }
}

fn blocking_case(source: &str, blocker: &str) -> String {
    let (header, _) = source.split_once("actions {").expect("canonical actions");
    let ground = r#"card "Balduvian Bears" as $blocker"#;
    assert!(header.contains(ground));
    let header = header.replace(ground, &format!("card \"{blocker}\" as $blocker"));
    format!(
        "{header}actions {{\n  A attack [$survivor] at B hold;\n  B block [$blocker -> $survivor];\n}}\n"
    )
}
