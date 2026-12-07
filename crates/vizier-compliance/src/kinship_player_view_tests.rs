//! Both recipients execute the same kinship fixtures through wire-round-tripped views.
pub(crate) fn kinship_foundation_agrees_through_recipient_roots() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut paths: Vec<String> = [
        "life",
        "discard",
        "mill",
        "loss",
        "near-miss",
        "empty",
        "decline-look",
        "decline-reveal",
        "kindred",
        "departed-source",
        "opponent-upkeep",
        "multiplayer-discard",
    ]
    .iter()
    .map(|name| format!("compliance/cases/foundation/kinship/{name}.mtg"))
    .collect();
    paths.extend(
        [
            "wandering-graybeard",
            "squeaking-pie-grubfellows",
            "ink-dissolver",
            "nightshade-schemers",
        ]
        .iter()
        .map(|name| format!("compliance/cases/sets/MOR/{name}.mtg")),
    );
    let sources: Vec<Vec<u8>> = paths
        .iter()
        .map(|path| std::fs::read(root.join(path)).unwrap())
        .collect();
    let names = [
        "Wandering Graybeard",
        "Squeaking Pie Grubfellows",
        "Ink Dissolver",
        "Nightshade Schemers",
        "Apprentice Wizard",
        "Ashnod's Altar",
        "Bonesplitter",
        "Firdoch Core",
        "Goblin Piker",
        "Merfolk of the Pearl Trident",
        "Urza's Bauble",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ];
    let oracle =
        std::fs::read_to_string(root.join("fixtures/cards/foundation-kinship-exemplars.jsonl"))
            .unwrap();
    let additional = oracle
        .lines()
        .map(|line| serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap())
        .filter(|card| names.contains(&card.name.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(additional.len(), 4);
    let compiler =
        crate::CasePackCompiler::for_named_cards_with_sources(&names, &additional).unwrap();
    for (path, source) in paths.iter().zip(&sources) {
        let native = run(source, &compiler, crate::ExecutionPath::Native);
        let recipient = run(source, &compiler, crate::ExecutionPath::PlayerView);
        for (boundary, result) in [("native", &native), ("PlayerView", &recipient)] {
            let output = result;
            let check = std::fs::read_to_string(root.join(path).with_extension("check")).unwrap();
            for expected in check.lines().filter(|line| !line.is_empty()) {
                assert!(
                    output.lines().any(|line| line == expected),
                    "{boundary} {path}: missing {expected}\n{output}"
                );
            }
        }
        assert_eq!(recipient, native, "observation {path}");
    }
}

fn run(source: &[u8], compiler: &crate::CasePackCompiler, path: crate::ExecutionPath) -> String {
    let source = std::str::from_utf8(source).unwrap();
    let parsed = crate::parse_input(source, "kinship-paired.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let result = crate::execute_fixture_with_path(fixture, &input, path)
        .unwrap_or_else(|error| panic!("{path:?}: {error:?}"));
    assert_eq!(
        result.report.category,
        crate::CaseCategory::Legal,
        "{path:?}: {:?}",
        result.report
    );
    assert!(result.report.replay_checked);
    crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap()
}
