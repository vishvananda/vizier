//! Alliance reuses ordinary entry triggers with an unused event object.
//! Execute the full actions through both boundaries, including target choices,
//! and audit independent roots for both wire-round-tripped recipients.
use crate::ExecutionPath;

pub(super) fn foundation_and_exemplars_agree_through_player_view() {
    let cases = [
        ("foundation/05-effects/alliance-each-opponent", 0),
        ("foundation/05-effects/alliance-near-misses", 0),
        ("foundation/05-effects/alliance-rejects-controller", 1),
        ("foundation/05-effects/alliance-source-counter", 0),
        ("foundation/05-effects/alliance-target-opponent", 0),
        ("foundation/05-effects/alliance-unlabelled", 0),
        ("sets/SNC/celebrity-fencer", 0),
        ("sets/SNC/witty-roastmaster", 0),
        ("sets/TMT/epf-point-squad", 0),
        ("sets/TMT/raphael-tough-turtle", 0),
    ];
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = cases
        .into_iter()
        .map(|(case, expected)| {
            let relative = format!("compliance/cases/{case}.mtg");
            let source =
                std::fs::read_to_string(root.join(&relative)).expect("canonical Alliance fixture");
            // Only recipient execution adds diagnostic metadata. The original
            // native path remains the reference; actions and Oracle text agree.
            let audited = source.replace(
                "\"entry-trigger\"",
                "\"entry-trigger\", \"boundary:recipient-root-order\"",
            );
            assert_ne!(audited, source, "root audit must be enabled: {case}");
            (relative, source, audited, expected)
        })
        .collect::<Vec<_>>();
    let sources = cases
        .iter()
        .map(|(_, source, _, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources)
        .expect("focused Alliance Oracle compiler");
    for (relative, source, audited, expected) in cases {
        let native = run(source.as_bytes(), &relative, ExecutionPath::Native);
        let recipient = run(audited.as_bytes(), &relative, ExecutionPath::PlayerView);
        for (path, result) in [("Native", &native), ("PlayerView roots", &recipient)] {
            assert_eq!(
                result.code,
                expected,
                "{relative}: {path}: {}",
                String::from_utf8_lossy(&result.output)
            );
        }
        if expected == 0 {
            assert_eq!(native.output, recipient.output, "{relative}");
        }
    }

    // The printed Celebrity Fencer proof covers ordinary Alliance entries.
    // Keep the exact older wording and two +2/+2 counter amount privately.
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "foundation.effects.alliance_historic_plural-original",
        include_bytes!("testdata/alliance-historic-plural-original.mtg").as_slice(),
        include_str!("testdata/alliance-historic-plural-original.check"),
    )]);
}

#[test]
fn concurrent_alliance_observers_keep_counters_on_current_incarnations() {
    crate::ki_counter_foundation_tests::subtype_casts_and_optional_counter_choices_agree_through_recipient_views();
    let source = r#"
compliance = 3;
id = "foundation.effects.alliance_incarnation_regression";
case = "Independent Alliance observers reset on reentry";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["entry-trigger", "boundary:recipient-root-order"];
definitions {
  card @observer { name = "Generic Alliance Observer"; types = [creature]; power = 1; toughness = 4; oracle_text = "Alliance — Whenever another creature you control enters, put a +1/+1 counter on this creature."; }
  card @entry { name = "Generic Alliance Entrant"; types = [creature]; power = 1; toughness = 2; }
  card @bounce { name = "Generic Alliance Bounce"; types = [instant]; oracle_text = "Return target creature to its owner's hand."; }
}
state {
  card @observer as $source { owner = A; zone = battlefield; }
  card @observer as $other { owner = A; zone = battlefield; }
}
actions {
  A cast @entry as $first;
  A choose for $source choice 0 = ordered [1, 2];
  A pass priority;
  B pass priority;
  A pass priority;
  B pass priority;
  A cast @bounce as $bounce targeting $source;
  A cast $source;
  A cast @entry as $second;
  A choose for $source choice 0 = ordered [1, 2];
  A pass priority;
  B pass priority;
  A pass priority;
  B pass priority;
  checkpoint;
}
"#;
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_bytes()]).unwrap();
    let native = run(
        source.as_bytes(),
        "alliance-incarnation.mtg",
        ExecutionPath::Native,
    );
    let recipient = run(
        source.as_bytes(),
        "alliance-incarnation.mtg",
        ExecutionPath::PlayerView,
    );
    for result in [&native, &recipient] {
        assert_eq!(
            result.code,
            0,
            "{}",
            String::from_utf8_lossy(&result.output)
        );
        let output = String::from_utf8_lossy(&result.output);
        assert!(output.contains("$source.power = 2;"), "{output}");
        assert!(output.contains("$other.power = 4;"), "{output}");
        assert!(output.contains("stack.objects = [];"), "{output}");
    }
    assert_eq!(native.output, recipient.output);
}
