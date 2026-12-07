//! Mutate printed scenarios to exercise choices outside the adapter's offer.

use super::{ExecutionPath, execute_source_with_path};

#[test]
fn public_object_selection_refuses_an_ineligible_object_or_short_answer() {
    let cases = [
        (
            include_str!(
                "../../../compliance/cases/foundation/library-movement/observed-double-faced-card.mtg"
            ),
            "[$modal];",
            "[$split];",
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/library-movement/observed-mana-cost-contains-x.mtg"
            ),
            "[$ballista];",
            "[$thopter];",
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/library-movement/observed-alternative-conjunction.mtg"
            ),
            "[$mount];",
            "[$bears];",
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/library-movement/observed-alternative-conjunction.mtg"
            ),
            "[$mount];",
            "[$forest];",
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/library-movement/observed-filter-maximum-power.mtg"
            ),
            "[$lions];",
            "[$giant];",
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/library-movement/observed-filter-minimum-power.mtg"
            ),
            "[$dragon];",
            "[$giant];",
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/library-movement/observed-any-number-chosen.mtg"
            ),
            "[$lions, $bears];",
            "[$outside, $bears];",
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/library-movement/observed-entry-mixed-eligibility.mtg"
            ),
            "[$bears];",
            "[$arbor];",
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/library-movement/observed-filter-mana-value.mtg"
            ),
            "[$lions, $bears];",
            "[$giant, $bears];",
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/library-movement/observed-filter-excluded-types.mtg"
            ),
            "[$ring];",
            "[$thopter];",
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/library-movement/observed-filter-excluded-types.mtg"
            ),
            "[$ring];",
            "[$forest];",
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/public-object-selection/entry-excludes-land.mtg"
            ),
            "[$other];",
            "[$land];",
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/public-object-selection/entry-returns-three.mtg"
            ),
            "[$first, $second, $third];",
            "[$first, $second];",
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/bounded-public-choices/choose-across-controllers.mtg"
            ),
            "[$opponent, $stunned];",
            "[$opponent, $already_untapped];",
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/bounded-public-choices/untap-one-of-three.mtg"
            ),
            "[$second];",
            "[$first, $second, $third];",
        ),
    ];
    for (source, accepted, rejected) in cases {
        assert_eq!(source.matches(accepted).count(), 1);
        let mutated = source.replace(accepted, rejected);
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result =
                execute_source_with_path(mutated.as_bytes(), "public-object-selection", path);
            assert_eq!(result.code, 2, "{path:?}");
            assert!(
                String::from_utf8_lossy(&result.output)
                    .contains("object-group answer is outside the pending choice"),
                "{path:?}"
            );
        }
    }
}
