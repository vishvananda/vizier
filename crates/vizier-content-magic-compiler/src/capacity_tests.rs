use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::process;
use std::time::Duration;

use serde_json::{Value, json};
use vizier_core::{CpuClock, CpuTimer, Hash256};

use crate::*;

const MAX_ARTIFACT_BYTES: usize = 16 * 1024 * 1024;
const POLICY: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../policy/cardpack-capacity.json"
));
#[derive(Debug)]
struct CapacityPolicy {
    definitions: usize,
    lookups: usize,
    artifact_bytes: usize,
    rss_kib: u64,
    stages: BTreeMap<String, Duration>,
}

#[test]
#[ignore = "10,000-definition release capacity gate"]
fn ten_thousand_definition_cardpack_stays_within_budget() {
    let policy = capacity_policy();
    let source = capacity_fixture::generated_source(policy.definitions, false);
    let reversed_source = capacity_fixture::generated_source(policy.definitions, true);
    assert_eq!(
        source, reversed_source,
        "source assembly must ignore input order"
    );
    assert!(source.len() <= MAX_ARTIFACT_BYTES);

    let rss_start = resident_kib();
    let base_ruleset = default_ruleset().expect("base ruleset");
    let (cards, compile) = measured(|| {
        source
            .lines()
            .map(|line| compile_json_line(line, &base_ruleset).expect("capacity definition"))
            .collect::<Vec<_>>()
    });
    assert_eq!(cards.len(), policy.definitions);

    let (evidence, evidence_time) = measured(|| draft_evidence(&cards).expect("capacity evidence"));
    let ((pack, catalog_hash), link) = measured(|| {
        let promoted = promote_cards(cards, &evidence).expect("promoted definitions");
        let ruleset = ruleset_for_cards(&base_ruleset, &promoted.cards).expect("linked ruleset");
        let catalog = build_catalog(promoted.cards, &ruleset).expect("linked definition catalog");
        let catalog_hash = catalog.canonical_hash();
        let pack = LoadedCardPack {
            manifest: CardPackManifest {
                source_hash: card_source_hash(source.as_bytes()),
                compiler_hash: compiler_hash(),
                evidence_hash: promoted.evidence_hash,
                ruleset_hash: ruleset.hash(),
                catalog_hash,
                registry_hash: catalog.registry_hash(),
                required_capabilities: catalog.required_capabilities(),
            },
            catalog,
            ruleset,
            coverage: promoted.coverage,
            artifact_hash: Hash256::ZERO,
        };
        (pack, catalog_hash)
    });
    assert_eq!(pack.catalog.cards.len(), policy.definitions);
    assert!(!pack.catalog.abilities.is_empty());
    assert!(!pack.catalog.tokens.is_empty());
    assert!(!pack.catalog.components.is_empty());
    assert!(pack.catalog.registries.card_names.entries().len() >= policy.definitions);
    let linked_references = pack
        .catalog
        .abilities
        .iter()
        .filter(|ability| {
            ability
                .link
                .is_some_and(|link| link.role == crate::AbilityLinkRole::LinkedReference)
        })
        .collect::<Vec<_>>();
    assert!(!linked_references.is_empty());
    for reference in linked_references {
        let pair = pack
            .catalog
            .linked_ability_pair(reference.id)
            .and_then(|id| pack.catalog.ability(id))
            .expect("indexed linked ability pair");
        assert_eq!(reference.owner, pair.owner);
        assert_eq!(
            reference.link.map(|link| link.group),
            pair.link.map(|link| link.group)
        );
    }

    let ((), validation) = measured(|| validate_cardpack(&pack).expect("capacity validation"));
    let (artifact, encode) = measured(|| encode_cardpack(&pack).expect("capacity encoding"));
    let (decoded, decode) = measured(|| load_cardpack(&artifact).expect("capacity decoding"));
    let ((), decoded_validation) =
        measured(|| validate_cardpack(&decoded).expect("decoded capacity validation"));
    assert_eq!(decoded.catalog.canonical_hash(), catalog_hash);
    assert_eq!(
        encode_cardpack(&decoded).expect("deterministic re-encoding"),
        artifact
    );

    let oracle_ids = [
        "f0000000-0000-4000-8000-000000000000".to_owned(),
        format!("f0000000-0000-4000-8000-{:012x}", policy.definitions / 2),
        format!("f0000000-0000-4000-8000-{:012x}", policy.definitions - 1),
    ];
    let ((), lookup) = measured(|| {
        for index in 0..policy.lookups {
            let oracle_id = &oracle_ids[index % oracle_ids.len()];
            let card = decoded
                .catalog
                .id_for_oracle(oracle_id)
                .and_then(|id| decoded.catalog.card(id))
                .expect("indexed definition");
            std::hint::black_box(card);
        }
    });

    println!(
        "CARDPACK_CAPACITY_REPORT {}",
        json!({
            "definitions": policy.definitions,
            "source_bytes": source.len(),
            "artifact_bytes": artifact.len(),
            "cards": decoded.catalog.cards.len(),
            "abilities": decoded.catalog.abilities.len(),
            "programs": decoded.catalog.programs.len(),
            "tokens": decoded.catalog.tokens.len(),
            "components": decoded.catalog.components.len(),
            "card_names": decoded.catalog.registries.card_names.entries().len(),
            "rss_start_kib": rss_start,
            "rss_end_kib": resident_kib(),
            "stage_ms": {
                "compile": millis(compile),
                "evidence": millis(evidence_time),
                "link": millis(link),
                "encode": millis(encode),
                "decode": millis(decode),
                "validation": millis(validation.max(decoded_validation)),
                "lookup": millis(lookup),
            },
            "catalog_hash": hash_hex(catalog_hash),
            "artifact_hash": hash_hex(artifact_hash(&artifact)),
        })
    );

    // Report all measured stages even when the first budget fails.
    assert!(artifact.len() <= policy.artifact_bytes);
    check_stage(&policy, "compile", compile);
    check_stage(&policy, "evidence", evidence_time);
    check_stage(&policy, "link", link);
    check_stage(&policy, "encode", encode);
    check_stage(&policy, "decode", decode);
    check_stage(&policy, "validation", validation.max(decoded_validation));
    check_stage(&policy, "lookup", lookup);
    if let Some(rss_kib) = resident_kib() {
        assert!(
            rss_kib <= policy.rss_kib,
            "capacity RSS {rss_kib} KiB exceeded {} KiB (start was {:?})",
            policy.rss_kib,
            rss_start
        );
    }
}

fn capacity_policy() -> CapacityPolicy {
    let value: Value = serde_json::from_str(POLICY).expect("capacity policy JSON");
    let integer = |path: &[&str]| {
        let mut current = &value;
        for key in path {
            current = &current[*key];
        }
        current.as_u64().expect("capacity policy integer")
    };
    let stages = value["max_stage_ms"]
        .as_object()
        .expect("stage budgets")
        .iter()
        .map(|(name, milliseconds)| {
            (
                name.clone(),
                Duration::from_millis(milliseconds.as_u64().expect("millisecond budget")),
            )
        })
        .collect();
    assert_eq!(integer(&["schema"]), 1);
    CapacityPolicy {
        definitions: integer(&["definition_count"])
            .try_into()
            .expect("definition count"),
        lookups: integer(&["lookup_iterations"])
            .try_into()
            .expect("lookup count"),
        artifact_bytes: integer(&["max_artifact_bytes"])
            .try_into()
            .expect("artifact bytes"),
        rss_kib: integer(&["max_rss_mib"]) * 1024,
        stages,
    }
}

/// Stage budgets read this thread's CPU clock, not the wall clock: the gate
/// host is shared, and load must not fail a stage whose work did not grow.
/// Every stage here runs on this thread alone, so the thread clock is the
/// whole cost and stays clear of other tests running in the same process.
fn measured<T>(operation: impl FnOnce() -> T) -> (T, Duration) {
    let start = CpuTimer::start(CpuClock::Thread);
    let output = operation();
    (output, start.elapsed())
}

fn check_stage(policy: &CapacityPolicy, name: &str, elapsed: Duration) {
    let maximum = policy.stages.get(name).expect("stage budget");
    assert!(
        elapsed <= *maximum,
        "{name} took {elapsed:?} of thread CPU time, exceeding {maximum:?}"
    );
}

fn millis(duration: Duration) -> u128 {
    duration.as_millis()
}

fn hash_hex(hash: Hash256) -> String {
    let mut output = String::with_capacity(64);
    for byte in hash.0 {
        write!(&mut output, "{byte:02x}").expect("writing to a String cannot fail");
    }
    output
}

fn resident_kib() -> Option<u64> {
    let output = process::Command::new("ps")
        .args(["-o", "rss=", "-p", &process::id().to_string()])
        .output()
        .ok()?;
    output.status.success().then_some(())?;
    String::from_utf8(output.stdout).ok()?.trim().parse().ok()
}
