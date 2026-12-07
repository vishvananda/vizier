//! Recipient impact: a new static assignment permission, owned by Magic's
//! combat resolver, composes the existing combat-damage command and continuation.
//! Paired fixtures prove acceptance, decline, absent permission, illegal splits,
//! multiple/departed blockers, trample, double strike and planeswalker damage.
//! The engine's `damage_as_unblocked_view_tests` cover both recipients' wire views,
//! independent roots and issued choices at initial, blocked, pending and resolved
//! boundaries. No wire representation or payment continuation is added.
#[test]
fn printed_assignment_permissions_agree_through_both_boundaries() {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    let mut paths = std::fs::read_dir(root.join("foundation/assign-as-unblocked"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "mtg"))
        .collect::<Vec<_>>();
    paths.extend(
        [
            "P02/deathcoil-wurm",
            "P02/lone-wolf",
            "PTK/wolf-pack",
            "UDS/thorn-elemental",
        ]
        .map(|name| root.join(format!("sets/{name}.mtg"))),
    );
    paths.sort();
    let sources = paths
        .iter()
        .map(|path| std::fs::read(path).unwrap())
        .collect::<Vec<_>>();
    let refs = sources.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let oracle = include_str!("../../../fixtures/cards/assign-as-unblocked-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<vizier_content_magic::CardSource>>();
    let mut run = crate::adapter::fixture_session_for_sources_with_oracle(&refs, &oracle).unwrap();
    for (path, source) in paths.iter().zip(&sources) {
        let check = std::fs::read_to_string(path.with_extension("check")).unwrap();
        let check = vizier_compliance_core::template::expand_check(
            &check,
            std::str::from_utf8(source).unwrap(),
            None,
        )
        .expect("bound combat checks");
        let expected = u8::from(check.starts_with("illegal;"));
        let name = path.to_str().unwrap();
        let native = run(source, name, crate::ExecutionPath::Native);
        let recipient = run(source, name, crate::ExecutionPath::PlayerView);
        for (boundary, result) in [("native", &native), ("PlayerView", &recipient)] {
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, expected, "{name} {boundary}: {output}");
            if expected == 0 {
                for fact in check.lines().filter(|line| !line.is_empty()) {
                    assert!(
                        output.lines().any(|line| line == fact),
                        "{name} {boundary}: missing {fact}\n{output}"
                    );
                }
            }
        }
        if expected == 0 {
            assert_eq!(native.output, recipient.output, "{name}");
        }
    }
}
