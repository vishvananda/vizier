use super::*;

#[test]
fn games_choose_the_slot_count_and_repeated_tokens_keep_their_weight() {
    let small = LinearModel::<3>::from_weights(vec![-2, 5, 7]).unwrap();
    assert_eq!(small.raw(&[0, 1, 1, 2]), 15);
    assert_eq!(small.to_text(), "vizier-linear-v1 3 3\n0 -2\n1 5\n2 7\n");
    assert_eq!(
        LinearModel::<3>::from_text(&small.to_text())
            .unwrap()
            .raw(&[0, 1, 1, 2]),
        15
    );
    assert!(LinearModel::<11>::from_text(&small.to_text()).is_err());
    assert!(LinearModel::<3>::from_weights(vec![1, 2]).is_err());
}

#[test]
fn training_quantizes_and_pinned_artifacts_preserve_their_context() {
    let mut weights = WeightBuffer::<11>::new();
    weights.update(&[1, 1, 10], 0.25, 1.0);
    let model = weights.quantize().unwrap();
    assert_eq!(model.weight(1), 2048);
    assert_eq!(model.weight(10), 1024);
    let pins = FeatureArtifactPins {
        schema: 37,
        cardpack: Hash256([1; 32]),
        format: Hash256([2; 32]),
        pool: Hash256([3; 32]),
    };
    let artifact = model.to_pinned_text(pins);
    assert_eq!(
        LinearModel::<11>::from_pinned_text(&artifact, pins)
            .unwrap()
            .weight(10),
        1024
    );
    assert!(
        LinearModel::<11>::from_pinned_text(&artifact, FeatureArtifactPins { schema: 38, ..pins })
            .is_err()
    );
}
