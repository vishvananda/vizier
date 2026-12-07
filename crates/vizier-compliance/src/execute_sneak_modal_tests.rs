//! Recipient impact: existing face, cost, modal, target and payment shapes.
//! These twins exercise wire views, independent roots and issued continuations.
//! Unified integration admission remains unverified outside this source tree.
use crate::ExecutionPath;

pub(super) fn verify_modal_cost_elections() {
    let fixtures = [
        (
            include_str!("testdata/sneak-modal-alternative-original.mtg"),
            include_str!("testdata/sneak-modal-alternative-original.check"),
        ),
        (
            include_str!("testdata/sneak-modal-printed-original.mtg"),
            include_str!("testdata/sneak-modal-printed-original.check"),
        ),
    ];
    for (source, expected) in fixtures {
        verify(source, expected, 0);
        // A choose-one spell has exactly the same cardinality and ordinals as
        // the cost election, so cardinality cannot distinguish the decisions.
        let single = source
            .replace("Choose one or both", "Choose one")
            .replace(
                "mode_group 2 = [mode 1, mode 2];",
                "mode_group 2 = [mode 1];",
            )
            .replace("target_group 2 = [$minus];", "");
        verify(&single, &expected.replace("= 1;", "= 4;"), 0);
        let wrong_first = source
            .replace(
                "mode_group 1 = [mode 2];",
                "mode_group 1 = [mode 1, mode 2];",
            )
            .replace(
                "mode_group 1 = [mode 1];",
                "mode_group 1 = [mode 1, mode 2];",
            );
        verify(&wrong_first, "illegal;", 1);
    }
}

fn verify(source: &str, expected: &str, code: u8) {
    let sources = [source.as_bytes()];
    let mut session = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    let native = session(source.as_bytes(), "modal.mtg", ExecutionPath::Native);
    assert_eq!(
        native.code,
        code,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    let recipient = session(source.as_bytes(), "modal.mtg", ExecutionPath::PlayerView);
    assert_eq!(
        recipient.code,
        code,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    if code == 0 {
        assert_eq!(native.output, recipient.output);
        let output = String::from_utf8_lossy(&native.output);
        for line in expected
            .lines()
            .filter(|line| *line != "legal;" && !line.is_empty())
        {
            assert!(output.contains(line), "missing {line}\n{output}");
        }
    }
}
