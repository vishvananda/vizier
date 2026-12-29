//! Binding roles for the canonical delayed captured-set programs.
use super::{ConditionalExileBinding, conditional_exile_binding};
use vizier_rules::{Register, ValueType};

#[test]
fn conditional_exile_binds_only_the_delayed_controller_and_original_source() {
    let set = Register::new(0, ValueType::ObjectSet);
    let controller = Register::new(1, ValueType::Player);
    let source = Register::new(6, ValueType::Object);
    let blessed = vizier_content_magic::captured_set_exile_unless_blessed_program();
    let ring = vizier_content_magic::captured_set_exile_unless_source_ring_bearer_program();
    for program in [&blessed, &ring] {
        assert_eq!(conditional_exile_binding(program, set), None);
        assert_eq!(
            conditional_exile_binding(program, controller),
            Some(ConditionalExileBinding::Controller)
        );
    }
    assert_eq!(conditional_exile_binding(&blessed, source), None);
    assert_eq!(
        conditional_exile_binding(&ring, source),
        Some(ConditionalExileBinding::Source)
    );
    assert_eq!(
        conditional_exile_binding(&ring, Register::new(6, ValueType::Player)),
        None
    );
}

#[test]
fn unrelated_or_changed_programs_do_not_acquire_conditional_bindings() {
    let controller = Register::new(1, ValueType::Player);
    let source = Register::new(6, ValueType::Object);
    let mut programs = vec![
        vizier_content_magic::captured_set_exile_program(),
        vizier_content_magic::captured_set_exile_unless_blessed_program(),
        vizier_content_magic::captured_set_exile_unless_source_ring_bearer_program(),
    ];
    // Neither a changed operation nor a changed signature is a canonical payload.
    assert_eq!(
        programs[1].operations.pop(),
        Some(vizier_rules::Operation::Return)
    );
    programs[2].parameters.swap(0, 2);
    for program in programs {
        assert_eq!(conditional_exile_binding(&program, controller), None);
        assert_eq!(conditional_exile_binding(&program, source), None);
    }
}
