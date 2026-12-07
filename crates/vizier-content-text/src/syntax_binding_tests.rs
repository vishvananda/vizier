use super::syntax_binding::{BindingError, bind_registered};
use crate::syntax::{Registered, SyntaxForm, SyntaxFormRegistry};
fn source(subject: u8, definition: u8) -> Registered<(u8, u8)> {
    let registry = SyntaxFormRegistry::new(vec![SyntaxForm {
        id: "test.rule",
        mechanic: "test",
        recognizer: (),
        fixtures: &["syntax_binding_tests.rs"],
    }])
    .unwrap();
    registry
        .recognize(|()| Some((subject, definition)))
        .unwrap()
        .into_registered()
}
#[test]
fn syntax_binding_retains_order_values_and_accepting_registration() {
    let bound = bind_registered([source(2, 7), source(1, 8)], |subject| match subject {
        2 => Some(7),
        1 => Some(8),
        _ => None,
    })
    .unwrap();
    assert_eq!(
        bound
            .iter()
            .map(|item| (item.subject, item.definition))
            .collect::<Vec<_>>(),
        [(2, 7), (1, 8)]
    );
    assert!(bound.iter().all(|item| item.syntax.id == "test.rule"));
}
#[test]
fn syntax_binding_refuses_missing_or_changed_definitions_after_a_valid_prefix() {
    assert_eq!(
        bind_registered([source(0, 1), source(1, 2)], |subject| (*subject == 0)
            .then_some(1)),
        Err(BindingError::Missing(1))
    );
    assert_eq!(
        bind_registered([source(0, 1), source(1, 2)], |_| Some(1)),
        Err(BindingError::Mismatch(1))
    );
    assert!(
        bind_registered::<u8, u8>([], |_| unreachable!())
            .unwrap()
            .is_empty()
    );
}
