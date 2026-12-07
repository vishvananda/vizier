use super::*;
use vizier_rules::{
    CONTINUATION_VERSION, ContributionKind, IR_VERSION, Operation, ProgramKind, ValueType,
};

#[test]
fn contribution_programs_round_trip() {
    for kind in [
        ContributionKind::AnimateNoncreatureArtifactManaValue,
        ContributionKind::RemoveAllAbilities,
    ] {
        let continues = Register::new(0, ValueType::Bool);
        let mana_value = Register::new(1, ValueType::Int);
        let inputs = if kind == ContributionKind::AnimateNoncreatureArtifactManaValue {
            vec![mana_value, continues]
        } else {
            vec![continues]
        };
        let mut operations = Vec::new();
        if kind == ContributionKind::AnimateNoncreatureArtifactManaValue {
            operations.push(Operation::ConstInt {
                out: mana_value,
                value: 4,
            });
        }
        operations.extend([
            Operation::ConstBool {
                out: continues,
                value: true,
            },
            Operation::EmitContribution { kind, inputs },
            Operation::Return,
        ]);
        let program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::ContinuousContribution,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: BTreeSet::new(),
            operations,
        };
        let mut encoder = Encoder::default();
        encode_program(&mut encoder, &program).expect("encoded contribution program");
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).expect("contribution program decoder");
        assert_eq!(
            decode_program(&mut decoder).expect("decoded contribution program"),
            program
        );
        decoder.finish().expect("complete contribution program");
    }
}
