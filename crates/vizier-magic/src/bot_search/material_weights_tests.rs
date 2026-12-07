//! The weight vector's invariants and its file. What the numbers are worth
//! is the evaluator's claim, tested beside the evaluator.

use super::{MATERIAL_SCALE, MaterialTerm, MaterialWeights, MaterialWeightsError};

#[test]
fn term_indexes_and_labels_are_unique_and_dense() {
    let mut indexes: Vec<usize> = MaterialTerm::ALL.iter().map(|term| term.index()).collect();
    indexes.sort_unstable();
    assert_eq!(indexes, (0..MaterialTerm::COUNT).collect::<Vec<_>>());
    let mut labels: Vec<&str> = MaterialTerm::ALL.iter().map(|term| term.label()).collect();
    labels.sort_unstable();
    labels.dedup();
    assert_eq!(labels.len(), MaterialTerm::COUNT);
}

#[test]
fn every_term_round_trips_through_its_label() {
    for term in MaterialTerm::ALL {
        assert_eq!(MaterialTerm::from_label(term.label()), Some(term));
    }
    assert_eq!(MaterialTerm::from_label("not-a-term"), None);
}

/// The defaults are whole points, which is what makes the refactor exact:
/// a contribution never truncates at these weights.
#[test]
fn the_defaults_are_whole_points_and_never_truncate() {
    for term in MaterialTerm::ALL {
        let weight = MaterialWeights::DEFAULT.fixed(term);
        assert_eq!(weight, term.asserted() * MATERIAL_SCALE, "{}", term.label());
        for count in [-7_i64, -1, 0, 1, 3, 97] {
            assert_eq!(
                MaterialWeights::DEFAULT.contribution(term, count),
                term.asserted() * count,
                "{} at {count}",
                term.label()
            );
        }
    }
}

#[test]
fn a_fitted_weight_may_sit_between_two_points() {
    let mut weights = MaterialWeights::DEFAULT;
    weights.set_fixed(MaterialTerm::Life, MATERIAL_SCALE * 7 / 2);
    assert_eq!(weights.contribution(MaterialTerm::Life, 4), 14);
    assert!((weights.points(MaterialTerm::Life) - 3.5).abs() < 1e-9);
}

#[test]
fn weights_round_trip_through_text() {
    let mut weights = MaterialWeights::DEFAULT;
    weights.set_fixed(MaterialTerm::Indestructible, -1);
    weights.set_fixed(MaterialTerm::Life, 123_456);
    let parsed = MaterialWeights::from_text(&weights.to_text()).expect("round trip");
    assert_eq!(parsed, weights);
}

/// A hand-written file may name only what it changes, which is how a weight
/// experiment stays readable in review.
#[test]
fn an_omitted_term_keeps_its_default() {
    let parsed = MaterialWeights::from_text("vizier-material-v1 28\nlife 4096\n").expect("parse");
    assert_eq!(parsed.fixed(MaterialTerm::Life), MATERIAL_SCALE);
    assert_eq!(
        parsed.fixed(MaterialTerm::Indestructible),
        MaterialWeights::DEFAULT.fixed(MaterialTerm::Indestructible)
    );
}

#[test]
fn a_bad_file_is_refused_by_line() {
    assert_eq!(
        MaterialWeights::from_text(""),
        Err(MaterialWeightsError::Header)
    );
    assert_eq!(
        MaterialWeights::from_text("something-else\n"),
        Err(MaterialWeightsError::Header)
    );
    assert_eq!(
        MaterialWeights::from_text("vizier-material-v1 28\nlife\n"),
        Err(MaterialWeightsError::Entry { line: 2 })
    );
    assert_eq!(
        MaterialWeights::from_text("vizier-material-v1 28\nlife x\n"),
        Err(MaterialWeightsError::Entry { line: 2 })
    );
    assert_eq!(
        MaterialWeights::from_text("vizier-material-v1 28\n\nwings 1\n"),
        Err(MaterialWeightsError::UnknownTerm {
            line: 3,
            label: "wings".to_owned()
        })
    );
}
