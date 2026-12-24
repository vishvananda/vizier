//! Execute generic and catalog attack-copy proofs through both command boundaries.
use crate::ExecutionPath;

#[test]
pub(crate) fn generic_myriad_proofs_agree_through_player_view_and_checkpoints() {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/myriad"
    ));
    let mut cases = std::fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "mtg"))
        .collect::<Vec<_>>();
    let corpus = root.parent().unwrap().parent().unwrap();
    cases.extend([
        corpus.join("sets/C15/warchief-giant.mtg"),
        corpus.join("sets/CLB/tabaxi-toucaneers.mtg"),
        corpus.join("sets/CLB/tiamat-s-fanatics.mtg"),
        corpus.join("sets/CLB/wyrm-s-crossing-patrol.mtg"),
    ]);
    cases.sort();
    let sources = cases
        .iter()
        .map(|path| std::fs::read(path).unwrap())
        .collect::<Vec<_>>();
    let borrowed = sources.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&borrowed).unwrap();
    let mut failures = Vec::new();
    for (path, source) in cases.iter().zip(&sources) {
        let native = run(source, path.to_str().unwrap(), ExecutionPath::Native);
        let recipient = run(source, path.to_str().unwrap(), ExecutionPath::PlayerView);
        let output = String::from_utf8_lossy(&native.output);
        if native.code != 0 || recipient.code != 0 || native.output != recipient.output {
            failures.push(format!(
                "{}: native={} {}; PlayerView={} {}",
                path.display(),
                native.code,
                output
                    .lines()
                    .filter(|line| line.starts_with("B.life")
                        || line.starts_with("C.life")
                        || line.starts_with("battlefield.objects")
                        || line.starts_with("turn.phase"))
                    .collect::<Vec<_>>()
                    .join(" "),
                recipient.code,
                String::from_utf8_lossy(&recipient.output)
            ));
            continue;
        }
        for expected in std::fs::read_to_string(path.with_extension("check"))
            .unwrap()
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            if !output.lines().any(|line| line == expected) {
                failures.push(format!("{}: missing {expected}\n{output}", path.display()));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn concurrent_myriad_instances_expire_together() {
    let source = include_str!("testdata/printed-repeated-actions-original/myriad.mtg");
    let source = source.strip_suffix("}\n").unwrap().to_owned()
        + "  checkpoint;\n  B block [];\n  A pass priority; B pass priority; C pass priority;\n  A pass priority; B pass priority; C pass priority;\n  A choose for $subject choice 0 = ordered [1, 2];\n  A pass priority; B pass priority; C pass priority;\n  A pass priority; B pass priority; C pass priority;\n}\n";
    assert_myriad_lifecycle(
        &source,
        &[
            "B.life = 18;",
            "C.life = 16;",
            "battlefield.objects = [$subject];",
            "stack.objects = [];",
        ],
    );
}

#[test]
fn departed_myriad_source_does_not_bind_its_returned_incarnation() {
    // The source returns in a later step, so three Swamps pay the recast.
    let swamps = crate::script_permanents::identified(
        "A",
        "oracle \"56719f6a-1a6c-4c0a-8d21-18f7d7350b68\"",
        "a_swamp",
        1..=3,
    );
    let source = include_str!("../../../compliance/cases/foundation/myriad/source-leaves.mtg")
        .replace("state {", &format!("state {{{swamps}"))
        .replace("  B block [];", "  B block [];\n  A pass priority; B pass priority; C pass priority;\n  A pass priority; B pass priority; C pass priority;\n  A pass priority; B pass priority; C pass priority;\n  A pass priority; B pass priority; C pass priority;\n  A cast $subject as $returned;");
    assert!(source.contains("$a_swamp_3") && source.contains("A cast $subject as $returned;"));
    assert_myriad_lifecycle(
        &source,
        &[
            "B.life = 20;",
            "C.life = 17;",
            "$subject.zone = battlefield;",
            "$subject.tapped = false;",
            "battlefield.objects = [$a_island_1, $a_swamp_1, $a_swamp_2, $a_swamp_3, $subject];",
        ],
    );
}

fn assert_myriad_lifecycle(source: &str, facts: &[&str]) {
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_bytes()]).unwrap();
    let native = run(
        source.as_bytes(),
        "myriad-lifecycle.mtg",
        ExecutionPath::Native,
    );
    let recipient = run(
        source.as_bytes(),
        "myriad-lifecycle.mtg",
        ExecutionPath::PlayerView,
    );
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(native.output, recipient.output);
    let output = String::from_utf8(native.output).unwrap();
    for fact in facts {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

#[test]
fn myriad_self_trigger_originals_preserve_attack_and_entry_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "myriad-self-attack-trigger",
            include_bytes!("testdata/myriad-copies-do-not-trigger-attacks-original.mtg"),
            include_str!("testdata/myriad-copies-do-not-trigger-attacks-original.check"),
        ),
        (
            "myriad-self-entry-trigger",
            include_bytes!("testdata/myriad-copies-trigger-entry-original.mtg"),
            include_str!("testdata/myriad-copies-trigger-entry-original.check"),
        ),
    ]);
}
