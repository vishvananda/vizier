//! Recipient impact: a typed received-damage subject and an ordered destruction,
//! damage, mandatory object-selection and attachment composition. Native proof
//! and local `PlayerView` wire/root proof cover each command boundary; unified
//! integration publication admission remains unverified by this local report.
//! Owners: `damage_triggers`, `trigger_capture_schema`, `resolution_evaluation`,
//! `attached_destroy_damage_program` and `attach_object`.
use crate::{CaseCategory, ExecutionPath};

pub(super) fn card_and_foundations(index: usize) {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    let names: &[&str] = match index {
        0 => &[
            "sets/EOE/cryoshatter",
            "foundation/05-effects/attached-creature-damage-destroy",
            "foundation/05-effects/attached-creature-damage-direction",
            "foundation/05-effects/attached-creature-damage-reattached",
            "foundation/05-effects/attached-counter-departed-threshold",
            "foundation/05-effects/attached-opponent-optional-draw",
        ],
        1 => &[
            "sets/HML/orcish-mine",
            "foundation/05-effects/entry-ore-counters",
            "foundation/05-effects/ore-counter-events",
        ],
        2 => &[
            "sets/ODY/steam-vines",
            "foundation/05-effects/attached-reattach-indestructible",
            "foundation/05-effects/attached-reattach-legality",
            "foundation/05-effects/attached-reattach-concurrent",
        ],
        3 => &[
            "sets/SCG/frozen-solid",
            "foundation/05-effects/last-counter-attached-destroy-damage",
        ],
        _ => panic!("unassigned card index"),
    };
    let sources = names
        .iter()
        .map(|name| std::fs::read_to_string(root.join(format!("{name}.mtg"))).unwrap())
        .collect::<Vec<_>>();
    let oracle = include_str!("../../../fixtures/cards/foundation/aura-event-packet.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = crate::CasePackCompiler::for_named_cards_with_sources(
        &[
            "Cryoshatter",
            "Orcish Mine",
            "Steam Vines",
            "Blossom Dryad",
            "Frozen Solid",
            "Grizzly Bears",
            "Prodigal Sorcerer",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ],
        &oracle,
    )
    .unwrap();
    for (name, source) in names.iter().zip(&sources) {
        let audited = source.replace("tags = [", "tags = [\"boundary:recipient-root-order\", ");
        let parsed = crate::parse_input(&audited, name).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let mut observations = Vec::new();
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
            let result = crate::execute_fixture_with_path(fixture, &input, path)
                .unwrap_or_else(|error| panic!("{name} {path:?}: {error:?}"));
            assert_eq!(
                result.report.category,
                CaseCategory::Legal,
                "{name} {path:?}: {:#?}",
                result.report
            );
            assert!(result.report.replay_checked);
            observations.push(
                crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap(),
            );
        }
        assert_eq!(observations[0], observations[1], "{name}");
        let check = std::fs::read_to_string(root.join(format!("{name}.check"))).unwrap();
        for fact in check.lines().filter(|fact| !fact.is_empty()) {
            assert!(
                observations[0].lines().any(|line| line == fact),
                "{name}: missing {fact}\n{}",
                observations[0]
            );
        }
    }
}
