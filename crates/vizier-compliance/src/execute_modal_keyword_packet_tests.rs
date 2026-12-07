//! Card compositions use existing typed owners. These twins check permitted
//! wire views, independent recipient roots and issued actions at every boundary.
//! Unified integration admission is unverified outside this source tree.
use crate::ExecutionPath;

const CASES: &[(&str, &str)] = &[
    (
        include_str!("../../../compliance/cases/sets/S99/goblin-settler.mtg"),
        include_str!("../../../compliance/cases/sets/S99/goblin-settler.check"),
    ),
    (
        include_str!("../../../compliance/cases/sets/PTK/ravaging-horde.mtg"),
        include_str!("../../../compliance/cases/sets/PTK/ravaging-horde.check"),
    ),
    (
        include_str!("../../../compliance/cases/sets/P02/ogre-arsonist.mtg"),
        include_str!("../../../compliance/cases/sets/P02/ogre-arsonist.check"),
    ),
    (
        include_str!("../../../compliance/cases/sets/TMT/karai-s-technique.mtg"),
        include_str!("../../../compliance/cases/sets/TMT/karai-s-technique.check"),
    ),
    (
        include_str!("../../../compliance/cases/sets/MSC/methods-of-the-mighty.mtg"),
        include_str!("../../../compliance/cases/sets/MSC/methods-of-the-mighty.check"),
    ),
    (
        include_str!("../../../compliance/cases/sets/DSK/the-wandering-rescuer.mtg"),
        include_str!("../../../compliance/cases/sets/DSK/the-wandering-rescuer.check"),
    ),
    (
        include_str!("../../../compliance/cases/sets/MAT/markov-baron.mtg"),
        include_str!("../../../compliance/cases/sets/MAT/markov-baron.check"),
    ),
    (
        include_str!("../../../compliance/cases/sets/TMT/bebop-warthog-warrior.mtg"),
        include_str!("../../../compliance/cases/sets/TMT/bebop-warthog-warrior.check"),
    ),
];

pub(super) fn verify_packet() {
    let mut oracle = include_str!("../../../fixtures/cards/reviewed-modal-keyword-packet.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<vizier_content_magic::CardSource>>();
    oracle.extend(
        include_str!("../../../fixtures/cards/supported-playtest.jsonl")
            .lines()
            .map(|line| serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap())
            .filter(|card| matches!(card.name.as_str(), "Rhox Bodyguard" | "Island" | "Swamp")),
    );
    let sources = CASES
        .iter()
        .map(|(source, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut session =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle).unwrap();
    for (source, expected) in CASES {
        verify(&mut session, source, expected, 0);
    }
    let (bebop, _) = CASES[7];
    for attacker in ["source", "rhino"] {
        let blocked = bebop.replace(
            "B block [];",
            &format!("B block [$blocker -> ${attacker}];"),
        );
        verify(&mut session, &blocked, "", 1);
    }
    let (karai, _) = CASES[3];
    let (body, _) = karai.rsplit_once('}').unwrap();
    let cleanup = format!(
        "{body}{}\n}}",
        "  A pass priority; B pass priority;\n".repeat(5)
    );
    verify(
        &mut session,
        &cleanup,
        "$plus.power = 2;\n$plus.toughness = 3;\n$minus.power = 4;\n$minus.toughness = 4;\nturn.number = 3;",
        0,
    );
}

fn verify(
    session: &mut impl FnMut(&[u8], &str, ExecutionPath) -> crate::adapter::AdapterResult,
    source: &str,
    expected: &str,
    code: u8,
) {
    let native = session(source.as_bytes(), "packet.mtg", ExecutionPath::Native);
    assert_eq!(
        native.code,
        code,
        "{}\n{source}",
        String::from_utf8_lossy(&native.output)
    );
    let recipient = session(source.as_bytes(), "packet.mtg", ExecutionPath::PlayerView);
    assert_eq!(
        recipient.code,
        code,
        "{}\n{source}",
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
