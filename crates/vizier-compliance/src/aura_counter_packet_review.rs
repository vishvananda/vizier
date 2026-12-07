//! Recipient impact: `TriggerSubject::AttachedObjectCombatDamage` and
//! `QueryKind::ResolvingSourceCounterCount` extend the typed trigger/query owners;
//! the static attack requirement composes the existing restriction. Paired native
//! and `PlayerView` cases exercise initial export, issued choices, zone departure
//! and resolution. The roots below retain source counters and death subjects for
//! both recipients across the view wire round trip. This worker's focused proof
//! does not substitute for unified integration checkout admission certification.
use super::fixture;
use crate::player_view_retained_cost_tests::{compare_cases, roots::truth};
use vizier_core::{MatchId, PlayerId};
use vizier_magic::MagicEngine;
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

const INCENDIARY: &str = include_str!("testdata/aura-incendiary-typed-contract.mtg");
const WOUND: &str = include_str!("testdata/aura-festering-wound-typed-contract.mtg");
const DOOM: &str = include_str!("testdata/aura-impending-doom-typed-contract.mtg");

fn actions(source: &str) -> &str {
    source
        .split_once("actions {")
        .unwrap()
        .1
        .rsplit_once('}')
        .unwrap()
        .0
}

pub(super) fn assert_contract() {
    compare_cases(&[
        ("foundation/05-effects/aura-incendiary-typed-contract", 0),
        (
            "foundation/05-effects/aura-festering-wound-typed-contract",
            0,
        ),
        (
            "foundation/05-effects/aura-one-with-nature-typed-contract",
            0,
        ),
        ("foundation/05-effects/attached-combat-search-declined", 0),
        (
            "foundation/05-effects/attached-combat-search-finds-nothing",
            0,
        ),
        (
            "foundation/05-effects/attached-combat-search-rejects-other-damage",
            0,
        ),
        (
            "foundation/05-effects/aura-impending-doom-typed-contract",
            0,
        ),
        (
            "foundation/05-effects/aura-pump-attack-requirement-rejects-omission",
            1,
        ),
        (
            "foundation/05-effects/aura-pump-attack-requirement-allows-unable",
            0,
        ),
    ]);
    let incendiary = actions(INCENDIARY)
        .rsplit_once("  A pass priority; B pass priority;")
        .unwrap()
        .0;
    let wound = actions(WOUND)
        .split_once("  A choose for $aura choice 0 = [];")
        .unwrap()
        .1;
    let wound_prefix = actions(WOUND).strip_suffix(wound).unwrap();
    let wound = format!(
        "{wound_prefix} A attack [] at B; A pass priority; B pass priority; A pass priority; B pass priority;"
    );
    let doom = format!(
        "{} A cast @destroy as $destroy targeting $enchanted hold; A pass priority; B pass priority;",
        actions(DOOM).split_once("  A cast @destroy").unwrap().0
    );
    for (index, engine) in [
        fixture(INCENDIARY, incendiary),
        fixture(WOUND, &wound),
        fixture(DOOM, &doom),
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(
            engine.project(PlayerId(1)).stack.len(),
            1,
            "boundary {index}"
        );
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = engine.semantic_reference_graph(viewer).expect("export");
            let graph = decode_reference_graph(
                &encode_reference_graph(&graph).unwrap(),
                engine.card_pack(),
            )
            .unwrap();
            let mut root = MagicEngine::from_semantic_graph(
                MatchId([209; 16]),
                [209; 32],
                engine.card_pack().clone(),
                &graph,
                &truth(engine, &graph),
            )
            .unwrap_or_else(|error| panic!("boundary {index}, {viewer:?}: {error:?}"));
            assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
            let mut native = engine.clone();
            super::settle(&mut root, false);
            super::settle(&mut native, false);
            assert_eq!(
                root.semantic_reference_graph(viewer).unwrap(),
                native.semantic_reference_graph(viewer).unwrap(),
                "boundary {index}, {viewer:?}"
            );
        }
    }
}
