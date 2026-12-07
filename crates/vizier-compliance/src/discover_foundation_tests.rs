//! Execute the generic discover proofs through the production compliance adapter.
use crate::ExecutionPath;

macro_rules! case {
    ($slug:literal) => {
        (
            concat!(
                "compliance/cases/foundation/02-casting/discover-",
                $slug,
                ".mtg"
            ),
            include_bytes!(concat!(
                "../../../compliance/cases/foundation/02-casting/discover-",
                $slug,
                ".mtg"
            ))
            .as_slice(),
            include_str!(concat!(
                "../../../compliance/cases/foundation/02-casting/discover-",
                $slug,
                ".check"
            )),
        )
    };
}

pub(crate) fn generic_discover_proofs_execute_and_match_their_observations() {
    let cases = [
        case!("activated-declines-to-hand"),
        case!("return-rejects-nonpermanent"),
        case!("counter-rejects-instant"),
        case!("additional-cost-unpaid"),
        case!("free-x-zero"),
        case!("chained-spell"),
        case!("zero"),
        case!("counter-chosen-x"),
        case!("counter-uncounterable"),
        case!("counter-saved-value"),
        case!("return-target"),
        case!("return-no-target"),
        case!("cast-entry-guard"),
        case!("noncast-entry-guard"),
        case!("casts-equal-nonland"),
        case!("declines-to-hand"),
        case!("uncastable-hit"),
        case!("no-ability-near-miss"),
        case!("no-hit"),
        case!("empty-library"),
        case!("spell-casts-equal-nonland"),
        case!("spell-declines-to-hand"),
        case!("chosen-x"),
        case!("source-dies"),
    ];
    let sources = cases
        .iter()
        .map(|(_, source, _)| *source)
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, source, check) in cases {
        vizier_magic::fault_capture::arm();
        let result = execute(source, name, ExecutionPath::Native);
        let notes = vizier_magic::fault_capture::notes();
        vizier_magic::fault_capture::disarm();
        let output = String::from_utf8(result.output).unwrap();
        let code = u8::from(check.starts_with("illegal;"));
        assert_eq!(result.code, code, "{name}: {output}; {notes:?}");
        for expected in check
            .lines()
            .filter(|line| !line.is_empty() && *line != "illegal;")
        {
            assert!(
                output.lines().any(|line| line == expected),
                "{name}: missing {expected}\n{output}"
            );
        }
    }
}

pub(crate) fn discover_proofs_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        (
            "foundation/02-casting/discover-activated-declines-to-hand",
            0,
        ),
        (
            "foundation/02-casting/discover-return-rejects-nonpermanent",
            1,
        ),
        ("foundation/02-casting/discover-counter-rejects-instant", 1),
        ("foundation/02-casting/discover-additional-cost-unpaid", 0),
        ("foundation/02-casting/discover-free-x-zero", 0),
        ("foundation/02-casting/discover-chained-spell", 0),
        ("foundation/02-casting/discover-zero", 0),
        ("foundation/02-casting/discover-counter-chosen-x", 0),
        ("foundation/02-casting/discover-counter-uncounterable", 0),
        ("foundation/02-casting/discover-counter-saved-value", 0),
        ("foundation/02-casting/discover-return-target", 0),
        ("foundation/02-casting/discover-return-no-target", 0),
        ("foundation/02-casting/discover-cast-entry-guard", 0),
        ("foundation/02-casting/discover-noncast-entry-guard", 0),
        ("foundation/02-casting/discover-casts-equal-nonland", 0),
        ("foundation/02-casting/discover-declines-to-hand", 0),
        ("foundation/02-casting/discover-uncastable-hit", 0),
        ("foundation/02-casting/discover-no-ability-near-miss", 0),
        ("foundation/02-casting/discover-no-hit", 0),
        ("foundation/02-casting/discover-empty-library", 0),
        (
            "foundation/02-casting/discover-spell-casts-equal-nonland",
            0,
        ),
        ("foundation/02-casting/discover-spell-declines-to-hand", 0),
        ("foundation/02-casting/discover-chosen-x", 0),
        ("foundation/02-casting/discover-source-dies", 0),
    ]);
}
