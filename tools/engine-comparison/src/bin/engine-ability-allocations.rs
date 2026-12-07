//! Warmed query allocations across intrinsic ability counts; no timing claims.
#[path = "../allocation.rs"]
mod allocation;

use std::hint::black_box;

use serde_json::{Value, json};
use vizier_content_magic_compiler::{OracleGrammarCompiler, default_ruleset, draft_evidence};
use vizier_core::{MatchId, PlayerId};
use vizier_magic::state::ZoneKind;
use vizier_magic::{CardPack, ExecutionMode, MagicEngine, PuzzleCard, PuzzleSetup};

#[global_allocator]
static ALLOCATOR: allocation::Allocator = allocation::Allocator;

fn fixture(grammar: &OracleGrammarCompiler, abilities: usize) -> MagicEngine {
    let oracle = vec!["{T}: Add {C}."; abilities].join("\n");
    let source = json!({
        "oracle_id": "00000000-0000-4000-8000-000000008020",
        "name": "Ability Query Fixture", "layout": "normal",
        "type_line": "Artifact Creature — Construct", "oracle_text": oracle,
        "power": "1", "toughness": "1",
    });
    let source = source.to_string();
    let ruleset = default_ruleset().expect("fixture ruleset");
    let card = grammar
        .compile_json_line(&source, &ruleset)
        .expect("ability allocation fixture");
    let evidence = draft_evidence(&[card]).expect("fixture evidence");
    let artifact = grammar
        .compile_cardpack_artifact(&source, &evidence)
        .expect("fixture artifact");
    let pack = CardPack::from_artifact(&artifact).expect("fixture cardpack");
    let definition = pack.id_for_name("Ability Query Fixture").unwrap();
    let face = pack.get(definition).unwrap().default_face;
    assert_eq!(
        pack.catalog().face(face).unwrap().abilities.len(),
        abilities
    );
    let mut engine = MagicEngine::new_puzzle(
        MatchId([20; 16]),
        [21; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![PuzzleCard {
                definition,
                owner: PlayerId(1),
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .unwrap();
    engine.set_execution_mode(ExecutionMode::Search);
    engine
}

fn measure<T>(operation: &str, repetitions: u32, mut query: impl FnMut() -> T) -> Value {
    drop(black_box(query()));
    allocation::begin();
    for _ in 0..repetitions {
        drop(black_box(query()));
    }
    let (calls, bytes, peak) = allocation::end();
    json!({
        "operation": operation, "repetitions": repetitions,
        "allocation_calls_per_query": calls as f64 / f64::from(repetitions),
        "allocated_bytes_per_query": bytes as f64 / f64::from(repetitions),
        "peak_extra_live_bytes_for_batch": peak,
    })
}

fn main() {
    let grammar = OracleGrammarCompiler::load().expect("Oracle Grammar");
    let mut cases = Vec::new();
    for count in [0, 1, 4, 8, 12, 24] {
        let engine = fixture(&grammar, count);
        let mut objects = engine.state().active_objects();
        let (object, _) = objects.next().unwrap();
        assert!(objects.next().is_none());
        for ordinal in 0..u32::try_from(count).unwrap() {
            assert_eq!(
                engine
                    .effective_mana_ability_definition(object, ordinal)
                    .unwrap()
                    .ordinal,
                ordinal
            );
        }
        let last = u32::try_from(count.saturating_sub(1)).unwrap();
        let missing = u32::try_from(count + 1).unwrap();
        assert!(
            engine
                .effective_mana_ability_definition(object, missing)
                .is_none()
        );
        let before = engine.state().canonical_hash();
        let rows = vec![
            measure("lookup_last", 100, || {
                engine.effective_mana_ability_definition(object, last)
            }),
            measure("lookup_missing", 100, || {
                engine.effective_mana_ability_definition(object, missing)
            }),
            measure("search_projection", 10, || {
                engine.project_for_search(PlayerId(1))
            }),
        ];
        assert_eq!(engine.state().canonical_hash(), before);
        cases.push(json!({"intrinsic_abilities": count, "measurements": rows}));
    }
    println!("{}", serde_json::to_string_pretty(&json!({
        "note": "Allocation counts for warmed public mana lookups and Search projection, not throughput. Each printed ordinal is checked; queries preserve the canonical state hash. Cases above eight exercise the general assignment path. Granted/colliding identities remain covered by engine tests.",
        "cases": cases,
    })).unwrap());
}
