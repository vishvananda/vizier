#[path = "meld_mana_tests.rs"]
mod mana_tests;
// Execute the printed generic meld proof through the production command API.
#[path = "meld_entry_cases.rs"]
mod entry_cases;
#[test]
fn meld_native_and_recipient_entry_and_departure_contracts() {
    crate::meld_metalcraft_packet_tests::canonical_cards_match_in_both_execution_paths();
    let cases = [
        (
            "attacking-tokens",
            include_bytes!("../../../compliance/cases/foundation/meld/attacking-tokens.mtg")
                .as_slice(),
            include_str!("../../../compliance/cases/foundation/meld/attacking-tokens.check"),
        ),
        (
            "cast-return-human",
            include_bytes!("../../../compliance/cases/foundation/meld/cast-return-human.mtg")
                .as_slice(),
            include_str!("../../../compliance/cases/foundation/meld/cast-return-human.check"),
        ),
        (
            "cast-return-angel",
            include_bytes!("../../../compliance/cases/foundation/meld/cast-return-angel.mtg")
                .as_slice(),
            include_str!("../../../compliance/cases/foundation/meld/cast-return-angel.check"),
        ),
        (
            "cast-return-wizard",
            include_bytes!("../../../compliance/cases/foundation/meld/cast-return-wizard.mtg")
                .as_slice(),
            include_str!("../../../compliance/cases/foundation/meld/cast-return-wizard.check"),
        ),
        (
            "bounded-spell-refused",
            include_bytes!("../../../compliance/cases/foundation/meld/bounded-spell-refused.mtg")
                .as_slice(),
            include_str!("../../../compliance/cases/foundation/meld/bounded-spell-refused.check"),
        ),
        (
            "bounded-spell-above-bound",
            include_bytes!(
                "../../../compliance/cases/foundation/meld/bounded-spell-above-bound.mtg"
            )
            .as_slice(),
            include_str!(
                "../../../compliance/cases/foundation/meld/bounded-spell-above-bound.check"
            ),
        ),
        (
            "hanweir-battlements",
            include_bytes!("../../../compliance/cases/sets/EMN/hanweir-battlements.mtg").as_slice(),
            include_str!("../../../compliance/cases/sets/EMN/hanweir-battlements.check"),
        ),
        (
            "gisela",
            include_bytes!("../../../compliance/cases/sets/EMN/gisela-the-broken-blade.mtg")
                .as_slice(),
            include_str!("../../../compliance/cases/sets/EMN/gisela-the-broken-blade.check"),
        ),
        (
            "partner-entry-return-inclusive",
            include_bytes!(
                "../../../compliance/cases/foundation/meld/partner-entry-return-inclusive.mtg"
            )
            .as_slice(),
            include_str!(
                "../../../compliance/cases/foundation/meld/partner-entry-return-inclusive.check"
            ),
        ),
        (
            "partner-entry-return-noncreature",
            include_bytes!(
                "../../../compliance/cases/foundation/meld/partner-entry-return-noncreature.mtg"
            )
            .as_slice(),
            include_str!(
                "../../../compliance/cases/foundation/meld/partner-entry-return-noncreature.check"
            ),
        ),
        (
            "partner-entry-return-too_large",
            include_bytes!(
                "../../../compliance/cases/foundation/meld/partner-entry-return-too-large.mtg"
            )
            .as_slice(),
            include_str!(
                "../../../compliance/cases/foundation/meld/partner-entry-return-too-large.check"
            ),
        ),
        (
            "meld-entry-restriction",
            include_bytes!("testdata/meld-original/entry-restriction.mtg").as_slice(),
            include_str!("testdata/meld-original/entry-restriction.check"),
        ),
        (
            "meld-entry-restriction-near-miss",
            include_bytes!(
                "../../../compliance/cases/foundation/meld/entry-restriction-near-miss.mtg"
            )
            .as_slice(),
            include_str!(
                "../../../compliance/cases/foundation/meld/entry-restriction-near-miss.check"
            ),
        ),
        (
            "meld-entry-trigger",
            include_bytes!("../../../compliance/cases/foundation/meld/entry-trigger.mtg")
                .as_slice(),
            include_str!("../../../compliance/cases/foundation/meld/entry-trigger.check"),
        ),
        (
            "graf-rats",
            include_bytes!("../../../compliance/cases/sets/EMN/graf-rats.mtg").as_slice(),
            include_str!("../../../compliance/cases/sets/EMN/graf-rats.check"),
        ),
        (
            "beginning-combat",
            include_bytes!("../../../compliance/cases/foundation/meld/beginning-combat.mtg")
                .as_slice(),
            include_str!("../../../compliance/cases/foundation/meld/beginning-combat.check"),
        ),
        (
            "end-step",
            include_bytes!("../../../compliance/cases/foundation/meld/end-step.mtg").as_slice(),
            include_str!("../../../compliance/cases/foundation/meld/end-step.check"),
        ),
        (
            "attacking-life-drain",
            include_bytes!("../../../compliance/cases/foundation/meld/attacking-life-drain.mtg")
                .as_slice(),
            include_str!("../../../compliance/cases/foundation/meld/attacking-life-drain.check"),
        ),
        (
            "meld-activated",
            include_bytes!("../../../compliance/cases/foundation/meld/activated-physical-pair.mtg")
                .as_slice(),
            include_str!("../../../compliance/cases/foundation/meld/activated-physical-pair.check"),
        ),
        (
            "meld-not-owned",
            include_bytes!("../../../compliance/cases/foundation/meld/partner-not-owned.mtg")
                .as_slice(),
            include_str!("../../../compliance/cases/foundation/meld/partner-not-owned.check"),
        ),
    ];
    let cases = entry_cases::cases()
        .into_iter()
        .chain(cases)
        .collect::<Vec<_>>();
    let sources = cases
        .iter()
        .map(|(_, source, _)| *source)
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, source, check) in cases {
        vizier_magic::fault_capture::arm();
        let result = execute(source, name, crate::ExecutionPath::Native);
        let notes = vizier_magic::fault_capture::notes();
        vizier_magic::fault_capture::disarm();
        let output = String::from_utf8(result.output).unwrap();
        assert_eq!(
            result.code,
            u8::from(check.starts_with("illegal;")),
            "{name}: {output}; {notes:?}"
        );
        let recipient = execute(source, name, crate::ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            u8::from(check.starts_with("illegal;")),
            "PlayerView {name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(recipient.output, output.as_bytes(), "paired {name}");
        if check.starts_with("illegal;") {
            assert!(
                output.contains("InvalidAction")
                    || output.contains("illegal_blocker")
                    || output.contains("chosen target is not eligible")
                    || output.contains("illegal_target_decision")
                    || (output.contains("CastTimingRestriction")
                        || output.contains("cast_timing_restriction")),
                "{name}: {output}"
            );
            continue;
        }
        for expected in check.lines().filter(|line| !line.is_empty()) {
            assert!(
                output.contains(expected),
                "{name}: missing {expected}: {output}"
            );
        }
    }
}
