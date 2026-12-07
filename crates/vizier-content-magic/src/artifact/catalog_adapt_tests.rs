use super::*;

pub(super) fn assertions() {
    crate::adapt_program::tests::decoder_requires_the_zero_counter_guard_and_exact_proposal();
    for amount in [0, 1, 2, 4, 12] {
        let program = crate::adapt_program::program(amount).unwrap();
        let mut encoder = Encoder::default();
        encode_program(&mut encoder, &program).expect("encode adapt guard and proposal");
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).expect("adapt program decoder");
        let restored = decode_program(&mut decoder).expect("decode adapt guard and proposal");
        assert_eq!(restored, program);
        assert_eq!(crate::adapt_program::decode(&restored), Some(amount));
        decoder.finish().expect("complete adapt program");
    }
}
