use crate::round_trip::{Comparison, Mismatch, RoundTripReport, TextUnit, compare, compare_exact};
fn unit(metadata: u8, text: &str) -> TextUnit<u8> {
    TextUnit {
        metadata,
        text: text.into(),
    }
}
#[test]
fn policies_preserve_exact_text_metadata_and_order() {
    let expected = [unit(1, "Draw a card."), unit(2, "Gain 2 influence.")];
    assert_eq!(compare_exact(&expected, &expected), Comparison::Exact);
    let actual = [unit(1, " Draw a card. "), unit(2, "Gain 2 influence.")];
    assert_eq!(
        compare_exact(&expected, &actual),
        Comparison::Different {
            unit: 0,
            reason: Mismatch::Text
        }
    );
    assert_eq!(
        compare(&expected, &actual, |s| Ok::<_, ()>(s.trim().to_owned())),
        Ok(Comparison::Equivalent)
    );
    let actual = [unit(1, "Draw a card."), unit(3, "Gain 2 influence.")];
    assert_eq!(
        compare_exact(&expected, &actual),
        Comparison::Different {
            unit: 1,
            reason: Mismatch::Metadata
        }
    );
    assert_eq!(
        compare_exact(&expected, &expected[..1]),
        Comparison::Different {
            unit: 0,
            reason: Mismatch::UnitCount
        }
    );
    assert!(!compare_exact(&expected, &[expected[1].clone(), expected[0].clone()]).matches());
}
#[test]
fn exact_strings_cannot_bypass_policy_errors_and_missing_work_never_passes() {
    let input = [unit(0, "broken")];
    assert_eq!(
        compare(&input, &input, |_| Err::<String, _>("invalid")),
        Err("invalid")
    );
    let mut report = RoundTripReport::default();
    for (id, comparison) in [
        Comparison::Exact,
        Comparison::Equivalent,
        Comparison::Incomplete,
        Comparison::MissingSource,
        Comparison::MissingOutput,
    ]
    .into_iter()
    .enumerate()
    {
        report.record(id, comparison);
    }
    assert_eq!(report.complete(), 2);
    assert_eq!(report.exact(), 1);
    assert_eq!(report.matched(), 2);
    assert!(!report.passes());
}
