//! The model's arithmetic and its weight file. Play strength is measured by
//! the arena, not asserted here.

use super::{FeatureArtifactPins, LinearModel, LinearModelError, WeightBuffer};
use crate::bot_search::features::TOKEN_SLOTS;
use vizier_core::Hash256;

#[test]
fn an_untrained_model_scores_every_position_at_zero() {
    let model = LinearModel::zeros();
    assert_eq!(model.raw(&[1, 2, 3, 4]), 0);
    assert_eq!(model.occupied(), 0);
}

#[test]
fn repeated_slots_count_repeatedly() {
    let mut weights = vec![0_i32; TOKEN_SLOTS];
    weights[7] = 5;
    let model = LinearModel::from_weights(weights).expect("table length");
    assert_eq!(model.raw(&[7]), 5);
    assert_eq!(
        model.raw(&[7, 7, 7]),
        15,
        "two identical Forests count twice"
    );
}

#[test]
fn weights_round_trip_through_text() {
    let mut weights = vec![0_i32; TOKEN_SLOTS];
    weights[0] = -13;
    weights[999] = 4_096;
    weights[TOKEN_SLOTS - 1] = i32::MIN;
    let model = LinearModel::from_weights(weights).expect("table length");
    let text = model.to_text();
    let parsed = LinearModel::from_text(&text).expect("round trip");
    assert_eq!(parsed.weight(0), -13);
    assert_eq!(parsed.weight(999), 4_096);
    assert_eq!(
        parsed.weight(u32::try_from(TOKEN_SLOTS - 1).expect("slot")),
        i32::MIN
    );
    assert_eq!(parsed.occupied(), 3);
}

#[test]
fn a_weight_file_for_another_schema_is_refused() {
    assert!(LinearModel::from_text("vizier-linear-v1 17 0\n").is_err());
    assert!(LinearModel::from_text("something-else 1 0\n").is_err());
    assert!(LinearModel::from_text("").is_err());
    let bad = format!("vizier-linear-v1 {TOKEN_SLOTS} 1\n{TOKEN_SLOTS} 1\n");
    assert!(
        LinearModel::from_text(&bad).is_err(),
        "slot outside the table"
    );
}

#[test]
fn pinned_weights_reject_a_different_feature_context() {
    let pins = FeatureArtifactPins::new(Hash256([1; 32]), Hash256([2; 32]), Hash256([3; 32]));
    let text = LinearModel::zeros().to_pinned_text(pins);
    assert!(LinearModel::from_pinned_text(&text, pins).is_ok());
    assert!(LinearModel::from_pinned_text(&LinearModel::zeros().to_text(), pins).is_err());
    for (different, field) in [
        (FeatureArtifactPins { schema: 1, ..pins }, "feature schema"),
        (
            FeatureArtifactPins {
                schema: pins.schema + 1,
                ..pins
            },
            "feature schema",
        ),
        (
            FeatureArtifactPins::new(Hash256([4; 32]), pins.format, pins.pool),
            "cardpack",
        ),
        (
            FeatureArtifactPins::new(pins.cardpack, Hash256([4; 32]), pins.pool),
            "format",
        ),
        (
            FeatureArtifactPins::new(pins.cardpack, pins.format, Hash256([4; 32])),
            "pool",
        ),
    ] {
        assert!(matches!(
            LinearModel::from_pinned_text(&text, different),
            Err(LinearModelError::Pins { field: found }) if found == field
        ));
    }
}

#[test]
fn a_gradient_step_moves_the_slots_it_touches() {
    let mut buffer = WeightBuffer::new();
    buffer.update(&[3, 9], 0.25, 1.0);
    assert!((buffer.value(3) - 0.25).abs() < 1e-6);
    assert!((buffer.value(9) - 0.25).abs() < 1e-6);
    assert!((buffer.value(4) - 0.0).abs() < 1e-6);
    assert!((buffer.logit(&[3, 9]) - 0.5).abs() < 1e-6);
}

#[test]
fn decay_shrinks_a_weight_toward_zero() {
    let mut buffer = WeightBuffer::new();
    buffer.update(&[1], 1.0, 1.0);
    let before = buffer.value(1);
    buffer.update(&[1], 0.0, 0.5);
    assert!(buffer.value(1) < before);
    assert!(buffer.value(1) > 0.0);
}

#[test]
fn quantization_keeps_the_fixed_point_scale() {
    let mut buffer = WeightBuffer::new();
    buffer.update(&[11], 1.0, 1.0);
    let model = buffer.quantize().expect("table length");
    assert_eq!(i64::from(model.weight(11)), super::WEIGHT_SCALE);
}
