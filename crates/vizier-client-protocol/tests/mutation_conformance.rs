use vizier_client_protocol::{decode_client_frame, decode_server_frame};

const CONFORMANCE_SEED: u64 = 0x7669_7a69_6572_0002;

#[test]
fn bounded_decoders_reject_deterministic_mutation_corpus_without_panicking() {
    eprintln!("conformance seed: {CONFORMANCE_SEED:#018x}");
    let mut generator = CONFORMANCE_SEED;
    for case in 0_usize..4_096 {
        let length = case % 513;
        let mut bytes = vec![0_u8; length];
        for value in &mut bytes {
            generator ^= generator << 13;
            generator ^= generator >> 7;
            generator ^= generator << 17;
            *value = generator.to_le_bytes()[0];
        }
        let _ = decode_client_frame(&bytes);
        let _ = decode_server_frame(&bytes);
    }
}
