//! Paired native/recipient evidence, with an independent root at every command.
pub(super) fn linked_exiler_origins_agree() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let paths = [
        "compliance/cases/foundation/05-effects/imprint-own-graveyard.mtg",
        "compliance/cases/foundation/05-effects/imprint-opponent-graveyard.mtg",
        "compliance/cases/foundation/05-effects/imprint-unlinked-near-miss.mtg",
        "compliance/cases/foundation/05-effects/imprint-other-source-near-miss.mtg",
        "compliance/cases/foundation/05-effects/imprint-copied-exiler.mtg",
        "compliance/cases/foundation/05-effects/imprint-copied-origin-near-miss.mtg",
        "compliance/cases/foundation/05-effects/imprint-all-activated-abilities.mtg",
        "compliance/cases/foundation/05-effects/imprint-rejects-nonartifact.mtg",
        "compliance/cases/sets/MBS/myr-welder.mtg",
    ];
    let sources = paths
        .iter()
        .map(|path| std::fs::read(root.join(path)).expect("imprint case"))
        .collect::<Vec<_>>();
    let references = sources.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources(&references).expect("imprint compiler");
    for (path, source) in paths.iter().zip(&sources) {
        let native_source = String::from_utf8(source.clone())
            .expect("UTF-8")
            .replace(", \"boundary:recipient-root-order\"", "");
        let native = run(native_source.as_bytes(), path, crate::ExecutionPath::Native);
        let expected = u8::from(path.contains("near-miss") || path.contains("rejects-nonartifact"));
        assert_eq!(
            native.code,
            expected,
            "native {path}: {}",
            String::from_utf8_lossy(&native.output)
        );
        let recipient = run(source, path, crate::ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            expected,
            "PlayerView {path}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        if expected == 0 {
            assert_eq!(
                recipient.output, native.output,
                "paired imprint observation {path}"
            );
        }
    }
}

#[test]
fn imprint_repeated_activations_and_source_reentry_preserve_exact_links() {
    crate::linked_target_exile_foundation_tests::separate_sources_and_reentry_agree_through_both_recipients();
    let original = include_str!("testdata/imprint-repeat-no-cost-original.mtg");
    let header = original.split_once("actions {").unwrap().0
        .replace("definitions {", r#"definitions {
  card @bounce { name = "Generic Linked Source Return"; types = [instant]; oracle_text = "Return target permanent to its owner's hand."; }
"#)
        .replace("card @gain as $donor", "card @subject as $other { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }\n  card @gain as $donor");
    let exile = "A activate $host ability printed 1 targeting $donor hold; A pass priority; B pass priority;";
    let gain = "A activate $host ability printed 3 hold; A pass priority; B pass priority;";
    let bounce =
        "A cast @bounce as $return targeting $host hold; A pass priority; B pass priority;";
    let recast = "A cast $host hold; A pass priority; B pass priority;";
    let scenarios = [
        (format!("{exile} {gain} {gain}"), "A.life = 26;", 3),
        (
            format!("{exile} {gain} {bounce} {recast}"),
            "A.life = 23;",
            2,
        ),
        (
            format!(
                "A activate $host ability printed 1 targeting $donor hold; {bounce} A pass priority; B pass priority; {recast}"
            ),
            "A.life = 20;",
            2,
        ),
    ];
    let sources = scenarios
        .iter()
        .map(|(actions, _, _)| format!("{header}actions {{ {actions} }}").into_bytes())
        .collect::<Vec<_>>();
    let references = sources.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources(&references).expect("lifecycle compiler");
    let compiler = crate::CasePackCompiler::for_named_cards(&[]).unwrap();
    for (source, (_, life, abilities)) in sources.iter().zip(&scenarios) {
        let native_source = String::from_utf8(source.clone())
            .unwrap()
            .replace(", \"boundary:recipient-root-order\"", "");
        let native = run(
            native_source.as_bytes(),
            "imprint-lifecycle.mtg",
            crate::ExecutionPath::Native,
        );
        let recipient = run(
            source,
            "imprint-lifecycle.mtg",
            crate::ExecutionPath::PlayerView,
        );
        for result in [&native, &recipient] {
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, 0, "{output}\n{native_source}");
            assert!(output.lines().any(|line| line == *life), "{output}");
            assert!(
                output.lines().any(|line| line == "$donor.zone = exile;"),
                "{output}"
            );
        }
        assert_eq!(native.output, recipient.output);
        let parsed = crate::parse_input(&native_source, "imprint-lifecycle.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let executed =
            crate::execute_fixture(crate::build_fixture(&input, pack).unwrap(), &input).unwrap();
        assert!(executed.report.replay_checked);
        let aliases = crate::observe::live_aliases(&executed.fixture.engine, &executed.lineages);
        for (name, expected) in [("host", *abilities), ("other", 2)] {
            assert_eq!(
                executed
                    .fixture
                    .engine
                    .current_characteristics(aliases[name])
                    .unwrap()
                    .abilities
                    .len(),
                expected
            );
        }
    }
}
