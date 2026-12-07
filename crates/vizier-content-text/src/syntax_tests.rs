use crate::syntax::{RegistryError, SyntaxForm, SyntaxFormRegistry};
fn form(id: &'static str, value: u8) -> SyntaxForm<u8> {
    SyntaxForm {
        id,
        mechanic: "test.syntax",
        recognizer: value,
        fixtures: &["ordered-dispatch"],
    }
}
#[test]
fn ordered_registration_preserves_precedence_and_committed_failures() {
    let registry =
        SyntaxFormRegistry::new(vec![form("first", 1), form("second", 2), form("third", 3)])
            .unwrap();
    let mut attempted = vec![];
    let recognized = registry
        .recognize(|&value| {
            attempted.push(value);
            (value >= 2).then_some(value)
        })
        .unwrap();
    assert_eq!(attempted, [1, 2]);
    assert_eq!(recognized.form.id, "second");
    assert_eq!(recognized.value, 2);
    let mut attempted = vec![];
    let recognized = registry
        .recognize(|&value| {
            attempted.push(value);
            Some(Err::<(), _>(value))
        })
        .unwrap();
    assert_eq!(recognized.value, Err(1));
    assert_eq!(attempted, [1]);
    assert!(registry.recognize(|_| None::<()>).is_none());
}
#[test]
fn registration_refuses_ambiguous_or_unowned_forms_before_recognition() {
    assert!(matches!(
        SyntaxFormRegistry::new(vec![form("same", 1), form("same", 2)]),
        Err(RegistryError::DuplicateIdentity("same"))
    ));
    assert!(matches!(
        SyntaxFormRegistry::new(vec![form("", 1)]),
        Err(RegistryError::EmptyIdentity)
    ));
    let mut invalid = form("unowned", 1);
    invalid.fixtures = &[];
    assert!(matches!(
        SyntaxFormRegistry::new(vec![invalid]),
        Err(RegistryError::MissingFixtures("unowned"))
    ));
}

#[test]
fn splitting_composite_recognition_preserves_order_and_origin() {
    let registry = SyntaxFormRegistry::new(vec![form("composite", 1)]).unwrap();
    let recognized = registry
        .recognize(|_| Some(vec![3, 1, 3]))
        .unwrap()
        .into_registered();
    let origin = recognized.identity();
    let items: Vec<_> = recognized.into_items().collect();
    assert_eq!(
        items.iter().map(|item| *item.value()).collect::<Vec<_>>(),
        [3, 1, 3]
    );
    assert!(items.iter().all(|item| item.identity() == origin));
    let empty = registry
        .recognize(|_| Some(Vec::<u8>::new()))
        .unwrap()
        .into_registered();
    assert_eq!(empty.into_items().count(), 0);
}
