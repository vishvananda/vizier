//! Recipient impact: Crystal adds a counter identity to existing typed converge
//! entry and counter-payment programs, reusing `vizier-engine::counter`. Paired
//! foundation and canonical cases exercise setup, casting/payment, entry, paid
//! activation before resolution, refused commands and private scry decisions.
//! Both recipients round-trip their views and reconstruct independent roots.
//! Local recipient proof does not certify the unified integration checkout.
#[test]
fn crystal_foundations_and_exemplar_agree_through_recipients() {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    let paths = [
        "foundation/converge-crystal/colorless",
        "foundation/converge-crystal/cost-before-resolution",
        "foundation/converge-crystal/distinct",
        "foundation/converge-crystal/five-colors",
        "foundation/converge-crystal/missing-crystal",
        "foundation/converge-crystal/noncreature-target",
        "foundation/converge-crystal/repeated",
        "foundation/converge-crystal/spend",
        "foundation/converge-crystal/uncast",
        "sets/BFZ/prism-array",
    ];
    let sources =
        paths.map(|path| std::fs::read_to_string(root.join(format!("{path}.mtg"))).unwrap());
    let oracle = serde_json::from_value(serde_json::json!({
        "oracle_id":"8856d849-dad8-41b8-8212-bb839f2b359c", "name":"Prism Array",
        "layout":"normal", "mana_cost":"{4}{U}", "type_line":"Enchantment",
        "oracle_text":"Converge — This enchantment enters with a crystal counter on it for each color of mana spent to cast it.\nRemove a crystal counter from this enchantment: Tap target creature.\n{W}{U}{B}{R}{G}: Scry 3.",
        "keywords":["Converge", "Scry"], "colors":["U"], "color_identity":["W","U","B","R","G"]
    })).unwrap();
    // Public fixtures identify these cards by Oracle ID; expose their names to
    // the focused compiler when selecting its source records.
    let named_sources = sources
        .iter()
        .map(|source| {
            source
                .replace(
                    "card oracle \"917f2b4b-79ec-4ded-b4c8-cbcf363cb23b\"",
                    "card \"Eureka\"",
                )
                .replace(
                    "card oracle \"06fc3eb1-7a48-42a0-8a5c-d61bd5aacfff\"",
                    "card \"Maelstrom Colossus\"",
                )
        })
        .collect::<Vec<_>>();
    let borrowed = sources
        .iter()
        .chain(&named_sources)
        .map(String::as_bytes)
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&borrowed, &[oracle]).unwrap();
    for (name, source) in paths.iter().zip(&sources) {
        let check = std::fs::read_to_string(root.join(format!("{name}.check"))).unwrap();
        let expected_code = u8::from(check.starts_with("illegal;"));
        let mut observations = Vec::new();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = run(source.as_bytes(), name, path);
            let output = String::from_utf8(result.output).unwrap();
            assert_eq!(result.code, expected_code, "{name} {path:?}: {output}");
            if expected_code == 0 {
                for expected in check.lines().filter(|line| !line.is_empty()) {
                    if let Some(fact) = expected.strip_suffix(" = absent;") {
                        assert!(
                            !output
                                .lines()
                                .any(|line| line.starts_with(&format!("{fact} = "))),
                            "{name} {path:?}: unexpected {fact}\n{output}"
                        );
                    } else {
                        assert!(
                            output.lines().any(|line| line == expected),
                            "{name} {path:?}: missing {expected}\n{output}"
                        );
                    }
                }
                observations.push(output);
            } else {
                // Setup and issued priority actions must work before rejecting the activation.
                let prefix = format!(
                    "{}actions {{ A pass priority; }}\n",
                    source.split_once("actions {").unwrap().0
                );
                let allowed = run(prefix.as_bytes(), name, path);
                assert_eq!(
                    allowed.code,
                    0,
                    "{name} {path:?} prefix: {}",
                    String::from_utf8_lossy(&allowed.output)
                );
            }
        }
        if expected_code == 0 {
            assert_eq!(observations[0], observations[1], "{name}");
        }
    }
}

#[test]
fn colorless_paid_crystals_agree_through_both_roots() {
    let source = include_str!("testdata/converge-crystal-colorless-paid-original.mtg");
    let expected = include_str!("testdata/converge-crystal-colorless-paid-original.check");
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_bytes()]).unwrap();
    let native = run(
        source.as_bytes(),
        "colorless-paid",
        crate::ExecutionPath::Native,
    );
    let recipient = run(
        source.as_bytes(),
        "colorless-paid",
        crate::ExecutionPath::PlayerView,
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
    let observed = String::from_utf8(native.output).unwrap();
    for fact in expected.lines().filter(|line| !line.is_empty()) {
        if let Some(prefix) = fact.strip_suffix(" = absent;") {
            assert!(
                !observed
                    .lines()
                    .any(|line| line.starts_with(&format!("{prefix} = ")))
            );
        } else {
            assert!(
                observed.lines().any(|line| line == fact),
                "missing {fact}:\n{observed}"
            );
        }
    }
}

#[test]
fn colorless_paid_converge_consumers_agree_through_both_roots() {
    let cases = [
        (
            "discard-zero",
            include_str!("testdata/converge-paid-discard-zero.mtg"),
            include_str!("testdata/converge-paid-discard-zero.check"),
        ),
        (
            "tokens-colorless",
            include_str!("testdata/converge-paid-tokens-colorless.mtg"),
            include_str!("testdata/converge-paid-tokens-colorless.check"),
        ),
        (
            "draw-discard-zero",
            include_str!("testdata/converge-paid-draw-discard-zero.mtg"),
            include_str!("testdata/converge-paid-draw-discard-zero.check"),
        ),
    ];
    let sources = cases
        .iter()
        .map(|(_, source, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, source, expected) in cases {
        let native = run(source.as_bytes(), name, crate::ExecutionPath::Native);
        let recipient = run(source.as_bytes(), name, crate::ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(native.output, recipient.output, "{name}");
        let observed = String::from_utf8(native.output).unwrap();
        for fact in expected.lines().filter(|line| !line.is_empty()) {
            assert!(
                observed.lines().any(|line| line == fact),
                "{name}: missing {fact}:\n{observed}"
            );
        }
    }
}

#[test]
fn unprinted_colorless_only_converge_effects_agree_through_both_views() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "converge-colorless-only-damage",
            include_bytes!("testdata/converge-consumers-damage-colorless-original.mtg"),
            include_str!("testdata/converge-consumers-damage-colorless-original.check"),
        ),
        (
            "converge-colorless-only-draw",
            include_bytes!("testdata/converge-consumers-draw-colorless-original.mtg"),
            include_str!("testdata/converge-consumers-draw-colorless-original.check"),
        ),
        (
            "converge-colorless-only-counters",
            include_bytes!("testdata/converge-consumers-counters-zero-original.mtg"),
            include_str!("testdata/converge-consumers-counters-zero-original.check"),
        ),
    ]);
}
