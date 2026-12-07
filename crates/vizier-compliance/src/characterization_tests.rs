use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::ops::Range;
use std::path::Path;

use prost::Message;
use serde::{Deserialize, Serialize};
use vizier_core::{CanonicalHasher, Hash256};
use vizier_magic::{CommandOrigin, MagicCommand, MagicEngine};

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};

const REPOSITORY_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

const UPDATE_BASELINE_ENV: &str = "VIZIER_UPDATE_CARD_SCALE_BEHAVIOR";

#[derive(Debug, Deserialize, Serialize)]
struct Baseline {
    schema: u32,
    hash_domains: serde_json::Value,
    cases: Vec<CaseHash>,
}

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
struct CaseHash {
    cluster: String,
    card: String,
    case: String,
    command_trace_hash: String,
    event_chain_hash: String,
}

#[test]
fn specialized_path_baseline_covers_runtime_debt() {
    let root = Path::new(REPOSITORY_ROOT);
    let mut baseline = load_baseline(root);
    if std::env::var_os(UPDATE_BASELINE_ENV).is_some() {
        let compiler = CasePackCompiler::new().expect("case pack compiler");
        baseline.cases = baseline
            .cases
            .iter()
            .map(|expected| characterize(root, &compiler, expected))
            .collect();
        let mut source =
            serde_json::to_string_pretty(&baseline).expect("serialize behavior baseline");
        source.push('\n');
        std::fs::write(root.join("policy/card-scale-behavior.json"), source)
            .expect("write behavior baseline");
    }
    assert_eq!(baseline.schema, 1);
    assert_debt_coverage(root, &baseline.cases);
    assert!(baseline.cases.iter().all(|value| {
        !value.command_trace_hash.is_empty() && !value.event_chain_hash.is_empty()
    }));
}

macro_rules! hash_shard {
    ($name:ident, $range:expr) => {
        #[test]
        fn $name() {
            assert_hashes($range);
        }
    };
}

hash_shard!(specialized_paths_preserve_production_hashes_01, 0..2);
hash_shard!(specialized_paths_preserve_production_hashes_02, 2..4);
hash_shard!(specialized_paths_preserve_production_hashes_03, 4..6);
hash_shard!(specialized_paths_preserve_production_hashes_04, 6..8);
hash_shard!(specialized_paths_preserve_production_hashes_05, 8..10);
hash_shard!(specialized_paths_preserve_production_hashes_06, 10..12);
hash_shard!(specialized_paths_preserve_production_hashes_07, 12..14);
hash_shard!(specialized_paths_preserve_production_hashes_08, 14..16);
hash_shard!(specialized_paths_preserve_production_hashes_09, 16..18);
hash_shard!(specialized_paths_preserve_production_hashes_10, 18..20);
hash_shard!(specialized_paths_preserve_production_hashes_11, 20..22);
hash_shard!(specialized_paths_preserve_production_hashes_12, 22..24);

fn assert_hashes(range: Range<usize>) {
    let root = Path::new(REPOSITORY_ROOT);
    let baseline = load_baseline(root);
    let expected = &baseline.cases[range];
    let compiler = CasePackCompiler::new().expect("case pack compiler");
    let actual = expected
        .iter()
        .map(|expected| characterize(root, &compiler, expected))
        .collect::<Vec<_>>();
    assert_eq!(
        actual,
        expected,
        "current characterization:\n{}",
        serde_json::to_string_pretty(&actual).expect("serialize characterization")
    );
}

fn load_baseline(root: &Path) -> Baseline {
    let path = root.join("policy/card-scale-behavior.json");
    serde_json::from_slice(&std::fs::read(path).expect("read behavior baseline"))
        .expect("parse behavior baseline")
}

fn assert_debt_coverage(root: &Path, cases: &[CaseHash]) {
    let architecture: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("policy/card-scale-architecture.json"))
            .expect("read architecture baseline"),
    )
    .expect("parse architecture baseline");
    let debt = architecture["runtime_card_debt"]
        .as_array()
        .expect("runtime debt inventory")
        .iter()
        .map(|value| value["card"].as_str().expect("debt card").to_owned())
        .collect::<BTreeSet<_>>();
    let covered = cases
        .iter()
        .map(|value| value.card.clone())
        .collect::<BTreeSet<_>>();
    let missing = debt.difference(&covered).cloned().collect::<BTreeSet<_>>();
    assert!(missing.is_empty(), "missing debt coverage: {missing:?}");
}

fn characterize(root: &Path, compiler: &CasePackCompiler, expected: &CaseHash) -> CaseHash {
    let path = root.join(&expected.case);
    let source = std::fs::read_to_string(&path).expect("read compliance case");
    let parsed = parse_input(&source, &expected.case).expect("parse compliance case");
    let pack = compiler
        .compile_with_overlay_hash(&parsed.definitions, &parsed.overlay_hash)
        .expect("compile compliance card pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate compliance case");
    let fixture = build_fixture(&input, pack).expect("build production fixture");
    let executed = execute_fixture(fixture, &input).expect("execute production fixture");
    assert_eq!(executed.report.category, CaseCategory::Legal);
    let engine = &executed.fixture.engine;
    CaseHash {
        cluster: expected.cluster.clone(),
        card: expected.card.clone(),
        case: relative_case(root, &path),
        command_trace_hash: command_trace_hash(engine),
        event_chain_hash: hex(engine.state().event_chain_hash()),
    }
}

fn relative_case(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .expect("case is inside repository")
        .to_string_lossy()
        .into_owned()
}

fn command_trace_hash(engine: &MagicEngine) -> String {
    let record = engine.serialization_record();
    let mut hash = CanonicalHasher::new(b"vizier-card-scale-command-trace-v1");
    hash.u64(
        record
            .idempotency
            .len()
            .try_into()
            .expect("command count fits u64"),
    );
    for ((actor, command_id), stored) in &record.idempotency {
        hash.u64(actor.0);
        hash.u64(command_id.0);
        hash.u32(stored.meta.player.0);
        hash.u64(stored.meta.base_revision.0);
        hash_origin(&mut hash, stored.meta.origin);
        hash_command(&mut hash, &stored.command);
        hash.u64(
            stored
                .resumes
                .len()
                .try_into()
                .expect("resume count fits u64"),
        );
        for resume in &stored.resumes {
            hash_command(&mut hash, &resume.command);
        }
    }
    hex(hash.finish())
}

fn hash_origin(hash: &mut CanonicalHasher, origin: CommandOrigin) {
    match origin {
        CommandOrigin::Player => hash.tag(1),
        CommandOrigin::System => hash.tag(2),
        CommandOrigin::PriorityPolicy {
            profile_revision,
            yield_id,
        } => {
            hash.tag(3);
            hash.u64(profile_revision);
            hash.bool(yield_id.is_some());
            if let Some(value) = yield_id {
                hash.u64(value);
            }
        }
    }
}

fn hash_command(hash: &mut CanonicalHasher, command: &MagicCommand) {
    let bytes = vizier_magic_wire::encode_stored_command(command).encode_to_vec();
    hash.bytes(&bytes);
}

fn hex(value: Hash256) -> String {
    let mut output = String::with_capacity(64);
    for byte in value.0 {
        write!(&mut output, "{byte:02x}").expect("writing to String cannot fail");
    }
    output
}
