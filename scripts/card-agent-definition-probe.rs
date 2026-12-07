// Trusted diagnostic suffix for the unchanged characterization_tests.rs module, appended by
// scripts/card_agent_definition_proof.py in an exactly pinned diagnostic tree (design/migration-lane.md,
// "Definitions"). It runs the cases a definition migration's consumers touch, natively and through
// PlayerView, and records each run's complete normalized state, so the base tree and the candidate tree can
// be compared case by case. It never updates the production baseline or grants validation credit by itself.

#[test]
fn card_agent_definition_probe() {
    use std::io::Write as _;

    let output = std::env::var_os("VIZIER_CARD_DEFINITION_PROBE_OUTPUT")
        .expect("diagnostic output path must be supplied");
    let listed = std::env::var_os("VIZIER_CARD_DEFINITION_PROBE_CASES")
        .expect("diagnostic case list must be supplied");
    assert!(
        std::env::var_os(UPDATE_BASELINE_ENV).is_none(),
        "diagnostics must not update the production baseline"
    );
    let root = Path::new(REPOSITORY_ROOT);
    let cases: Vec<String> =
        serde_json::from_slice(&std::fs::read(listed).expect("read diagnostic case list"))
            .expect("parse diagnostic case list");
    let compiler = CasePackCompiler::new().expect("case pack compiler");
    let mut records = Vec::with_capacity(cases.len() * 2);
    for case in &cases {
        for (boundary, path) in [
            ("native", crate::ExecutionPath::Native),
            ("player-view", crate::ExecutionPath::PlayerView),
        ] {
            records.push(card_agent_definition_probe_case(root, &compiler, case, boundary, path));
        }
    }
    let report = serde_json::json!({
        "schema": 1,
        "normalization": "match_header.cardpack_hash=zero256",
        "cases": records,
    });
    let mut encoded = serde_json::to_vec_pretty(&report).expect("serialize diagnostic report");
    encoded.push(b'\n');
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .expect("create new diagnostic report");
    file.write_all(&encoded).expect("write diagnostic report");
    file.sync_all().expect("sync diagnostic report");
}

fn card_agent_definition_probe_case(
    root: &Path,
    compiler: &CasePackCompiler,
    case: &str,
    boundary: &str,
    path: crate::ExecutionPath,
) -> serde_json::Value {
    use sha2::Digest as _;

    let location = root.join(case);
    let outcome = (|| -> Result<serde_json::Value, String> {
        let source = std::fs::read_to_string(&location).map_err(|error| format!("read: {error}"))?;
        let parsed = parse_input(&source, case).map_err(|error| format!("parse: {error:?}"))?;
        let pack = compiler
            .compile_with_overlay_hash(&parsed.definitions, &parsed.overlay_hash)
            .map_err(|error| format!("compile: {error:?}"))?;
        let input = elaborate_input(parsed, &pack).map_err(|error| format!("elaborate: {error:?}"))?;
        let fixture = build_fixture(&input, pack).map_err(|error| format!("fixture: {error:?}"))?;
        let executed = match crate::execute_fixture_with_path(fixture, &input, path) {
            Ok(executed) => executed,
            // The recipient refusing an illegal action is PlayerView's outcome for a case the native path
            // reports as illegal, not a failure of the probe: record it and compare it as an outcome.
            Err(error) if matches!(error.kind(), crate::ComplianceErrorKind::RecipientRejected) => {
                return Ok(serde_json::json!({
                    "category": "RecipientRejected",
                    "rejection": format!("{error:?}"),
                }));
            }
            Err(error) => return Err(format!("execute: {error:?}")),
        };
        let engine = &executed.fixture.engine;
        let state = engine.state();
        let mut record = state.serialization_record();
        // The sole normalization: the pack hash names the case's overlay. Every other header field and all
        // other authoritative state sections must compare exactly across the two trees.
        record.header.cardpack_hash = Hash256([0; 32]);
        let normalized = vizier_magic::MagicState::from_serialization_record(record);
        let wire = vizier_magic_wire::encode_snapshot_bytes(&normalized);
        let wire_digest = sha2::Sha256::digest(&wire);
        let mut digest = String::with_capacity(64);
        for byte in wire_digest {
            use std::fmt::Write as _;
            write!(&mut digest, "{byte:02x}").expect("writing to String cannot fail");
        }
        Ok(serde_json::json!({
            "category": format!("{:?}", executed.report.category),
            "command_trace_hash": command_trace_hash(engine),
            "event_chain_hash": hex(state.event_chain_hash()),
            "normalized_state_hash": hex(normalized.canonical_hash()),
            "normalized_wire_state_sha256": digest,
        }))
    })();
    match outcome {
        Ok(mut value) => {
            let object = value.as_object_mut().expect("probe record is an object");
            object.insert("case".to_owned(), serde_json::Value::String(case.to_owned()));
            object.insert("boundary".to_owned(), serde_json::Value::String(boundary.to_owned()));
            object.insert("ok".to_owned(), serde_json::Value::Bool(true));
            value
        }
        Err(error) => serde_json::json!({
            "case": case,
            "boundary": boundary,
            "ok": false,
            "error": error,
        }),
    }
}
