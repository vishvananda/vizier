use super::{Lowering, Operation, ir, player_static, resolved};
use vizier_content_magic::{StaticRestriction, decode_static_restriction};

#[test]
fn devotion_bonus_requires_positive_constant_controller_and_battlefield() {
    let you = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    let bonus = |n| ir::PlayerRule::DevotionBonus(ir::Expr::Constant(n));
    let mut program = player_static(&mut Lowering::default(), &you, &bonus(2)).unwrap();
    assert_eq!(
        decode_static_restriction(&program).unwrap(),
        StaticRestriction::ControllerDevotionBonus { amount: 2 }
    );
    for amount in [0, -1, i64::from(u32::MAX) + 1] {
        assert!(player_static(&mut Lowering::default(), &you, &bonus(amount)).is_err());
        let Operation::ConstInt { value, .. } = &mut program.operations[0] else {
            panic!("expected fixed amount");
        };
        *value = amount;
        assert!(decode_static_restriction(&program).is_err());
    }
    assert!(player_static(&mut Lowering::default(), &ir::PlayerSet::All, &bonus(1)).is_err());
    assert!(resolved(&mut Lowering::default(), &you, &bonus(1), true).is_err());
    let mut lowering = Lowering::default();
    lowering.zones = Some(vec![crate::AbilityZone::Graveyard]);
    assert!(player_static(&mut lowering, &you, &bonus(1)).is_err());
}
