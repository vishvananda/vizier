use vizier_core::{DeterministicRng, MatchId};

const CONFORMANCE_SEED: u64 = 0x7669_7a69_6572_0001;

#[test]
fn rng_restore_and_domain_properties_hold_across_seed_sweep() {
    eprintln!("conformance seed: {CONFORMANCE_SEED:#018x}");
    for case in 0_u64..128 {
        let seed = private_seed(CONFORMANCE_SEED ^ case);
        let match_id = MatchId(
            (CONFORMANCE_SEED ^ case)
                .to_le_bytes()
                .repeat(2)
                .try_into()
                .unwrap(),
        );
        let mut original = DeterministicRng::new(match_id, seed, case);
        let mut twin = DeterministicRng::new(match_id, seed, case);
        for upper in 1_u64..=128 {
            let left = original.uniform_index(upper).expect("nonempty domain");
            let right = twin.uniform_index(upper).expect("nonempty domain");
            assert_eq!(left, right);
            assert!(left.result < upper);
            assert!(left.after_word > left.before_word);
        }
        let mut restored = DeterministicRng::from_snapshot(original.snapshot());
        assert_eq!(
            original.uniform_index(257).expect("draw"),
            restored.uniform_index(257).expect("restored draw")
        );
    }
}

fn private_seed(mut value: u64) -> [u8; 32] {
    let mut result = [0_u8; 32];
    for chunk in result.as_chunks_mut::<8>().0 {
        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;
        chunk.copy_from_slice(&value.to_le_bytes());
    }
    result
}
