use crate::default_ruleset;

pub(crate) fn celebration_query_checks_its_operand_type() {
    assert_eq!(vizier_rules::QueryKind::PlayerCelebration.tag(), 83);
    let ruleset = default_ruleset().unwrap();
    let mut program = super::condition_program();
    assert!(ruleset.verify(&program).is_ok());
    program.parameters[0].value_type = vizier_rules::ValueType::Int;
    assert!(
        ruleset.verify(&program).is_err(),
        "entry history requires a player operand"
    );
}
