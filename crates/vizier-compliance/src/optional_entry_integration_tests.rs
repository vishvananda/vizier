//! Integration coverage for the canonical optional discard program on entry.
use crate::ExecutionPath;

#[test]
fn optional_entry_instances_keep_choices_separate_and_skip_empty_hands() {
    crate::trample_lord_packet_review_tests::mutt_entry_and_unearth_keep_instance_choices_and_departures_separate();
    let empty = include_str!("../../../compliance/cases/foundation/entry-discard-draw/empty.mtg");
    let repeated = include_str!("../../../compliance/cases/foundation/entry-discard-draw/accept.mtg")
        .replace("card oracle \"a6584af7-583d-4d89-9b46-d61be8236413\" as $subject {", "card oracle \"a6584af7-583d-4d89-9b46-d61be8236413\" as $second { owner = A; zone = hand; }\n  card oracle \"a6584af7-583d-4d89-9b46-d61be8236413\" as $subject {")
        .replace("mana A = { colorless: 1, red: 1 };", "mana A = { colorless: 2, red: 2 };")
        .replace("A cast $subject;", "A cast $second;\n  A choose for $second choice 0 = false;\n  checkpoint;\n  A cast $subject;");
    let audited = [empty.to_owned(), repeated].map(|source| {
        source.replacen("tags = [", "tags = [\"boundary:recipient-root-order\", ", 1)
    });
    let sources = audited.iter().map(String::as_bytes).collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (index, source) in audited.iter().enumerate() {
        let native = run(
            source.as_bytes(),
            "optional-entry-integration.mtg",
            ExecutionPath::Native,
        );
        let recipient = run(
            source.as_bytes(),
            "optional-entry-integration.mtg",
            ExecutionPath::PlayerView,
        );
        for result in [&native, &recipient] {
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, 0, "{output}");
            assert!(
                output
                    .lines()
                    .any(|line| line == format!("A.cards_drawn = {index};")),
                "{output}"
            );
            assert!(
                output.lines().any(|line| line == "stack.objects = [];"),
                "{output}"
            );
            if index == 1 {
                for fact in [
                    "$second.zone = battlefield;",
                    "$subject.zone = battlefield;",
                    "$discard.zone = A.graveyard;",
                    "$kept.zone = A.hand;",
                ] {
                    assert!(
                        output.lines().any(|line| line == fact),
                        "missing {fact}: {output}"
                    );
                }
            }
        }
        assert_eq!(native.output, recipient.output);
    }
}

#[test]
fn legacy_creature_entry_discard_draw_two_still_compiles_and_resolves() {
    let source = include_str!("testdata/optional-entry-legacy-creature.mtg");
    let result = crate::execute_source(source.as_bytes(), "optional-entry-legacy-creature.mtg");
    let output = String::from_utf8_lossy(&result.output);
    assert_eq!(result.code, 0, "{output}");
    for fact in [
        "$subject.zone = battlefield;",
        "$discard.zone = A.graveyard;",
        "$draw.zone = A.hand;",
        "$draw2.zone = A.hand;",
        "A.cards_drawn = 2;",
        "stack.objects = [];",
    ] {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}: {output}"
        );
    }
}
