use super::*;
use vizier_rules::{CapturedRuleKind, CombatMembershipKind};

#[test]
fn rule_operands_round_trip_and_reject_unknown_domains() {
    super::speed_number_tests::speed_number_preserves_tags_and_rejects_unbound_costs();
    let operands = [
        Operation::ConstCapturedRule {
            out: Register::new(7, ValueType::CapturedRule),
            value: CapturedRuleKind::AssignsNoCombatDamage,
        },
        Operation::ConstCapturedRule {
            out: Register::new(0, ValueType::CapturedRule),
            value: CapturedRuleKind::AttackIfAble,
        },
        Operation::ConstCapturedRule {
            out: Register::new(1, ValueType::CapturedRule),
            value: CapturedRuleKind::CantBlock,
        },
        Operation::ConstCapturedRule {
            out: Register::new(6, ValueType::CapturedRule),
            value: CapturedRuleKind::ControlBlockers,
        },
        Operation::ConstCombatMembership {
            out: Register::new(2, ValueType::CombatMembership),
            value: CombatMembershipKind::Remove,
        },
        Operation::ConstCombatMembership {
            out: Register::new(3, ValueType::CombatMembership),
            value: CombatMembershipKind::BecomeUnblocked,
        },
        Operation::AsObjectSet {
            out: Register::new(5, ValueType::ObjectSet),
            input: Register::new(4, ValueType::Object),
        },
    ];
    for operation in operands {
        let mut encoder = Encoder::default();
        encode_operation(&mut encoder, &operation, 0).unwrap();
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode_operation(&mut decoder, 0).unwrap(), operation);
        decoder.finish().unwrap();
        if !matches!(operation, Operation::AsObjectSet { .. }) {
            // 0 and 255 are unassigned in every operand domain here; the tags
            // between them now name real values, including control-blockers.
            for tag in [0, 255] {
                let mut invalid = bytes.clone();
                *invalid.last_mut().unwrap() = tag;
                assert!(decode_operation(&mut Decoder::new(&invalid).unwrap(), 0).is_err());
            }
        }
    }
}
