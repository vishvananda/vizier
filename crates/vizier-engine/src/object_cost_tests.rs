use super::{ObjectCostRules, execute};
use std::cell::RefCell;

#[derive(Default)]
struct Rules {
    calls: RefCell<Vec<(&'static str, u8)>>,
    effects: Vec<u8>,
    ineligible: Option<u8>,
    payment_failure: Option<u8>,
}
impl ObjectCostRules for Rules {
    type Choice = (u8, u8);
    type Object = u8;
    type Paid = (u8, usize);
    type Error = &'static str;
    fn resolve(&self, choice: &(u8, u8)) -> Result<u8, &'static str> {
        self.calls.borrow_mut().push(("resolve", choice.0));
        (choice.0 != 0).then_some(choice.1).ok_or("reference")
    }
    fn eligible(&self, object: &u8) -> Result<(), &'static str> {
        self.calls.borrow_mut().push(("eligible", *object));
        (self.ineligible != Some(*object))
            .then_some(())
            .ok_or("eligibility")
    }
    fn repeated(&self) -> &'static str {
        "duplicate"
    }
    fn pay(&mut self, object: &u8) -> Result<(u8, usize), &'static str> {
        self.calls.borrow_mut().push(("pay", *object));
        // A game hook may have emitted a disposable prefix before failing.
        let historical = self.effects.len();
        self.effects.push(*object);
        if self.payment_failure == Some(*object) {
            return Err("payment");
        }
        Ok((*object, historical))
    }
}

#[test]
fn paid_references_follow_selection_order_without_sorting_identities() {
    let mut rules = Rules::default();
    assert_eq!(
        execute(&mut rules, &[(1, 9), (2, 3)]),
        Ok(vec![(9, 0), (3, 1)])
    );
    assert_eq!(rules.effects, [9, 3]);
    assert_eq!(
        rules.calls.into_inner(),
        [
            ("resolve", 1),
            ("eligible", 9),
            ("pay", 9),
            ("resolve", 2),
            ("eligible", 3),
            ("pay", 3)
        ]
    );
}

#[test]
fn different_choices_cannot_consume_the_same_resolved_identity_twice() {
    let mut rules = Rules::default();
    assert_eq!(
        execute(&mut rules, &[(1, 9), (2, 9), (3, 4)]),
        Err("duplicate")
    );
    assert_eq!(rules.effects, [9]);
    assert_eq!(
        rules.calls.into_inner(),
        [("resolve", 1), ("eligible", 9), ("pay", 9), ("resolve", 2)]
    );
}

#[test]
fn failed_groups_stop_at_the_first_error_and_return_no_partial_receipt() {
    for failure in ["reference", "eligibility", "payment"] {
        let mut rules = Rules {
            ineligible: (failure == "eligibility").then_some(2),
            payment_failure: (failure == "payment").then_some(2),
            ..Rules::default()
        };
        let second = if failure == "reference" { 0 } else { 2 };
        assert_eq!(
            execute(&mut rules, &[(1, 1), (second, 2), (3, 3)]),
            Err(failure)
        );
        assert_eq!(
            rules.effects,
            if failure == "payment" {
                vec![1, 2]
            } else {
                vec![1]
            }
        );
        assert!(rules.calls.borrow().iter().all(|(_, object)| *object != 3));
    }
}

#[test]
fn empty_object_groups_have_no_effects_or_paid_references() {
    let mut rules = Rules::default();
    assert_eq!(execute(&mut rules, &[]), Ok(vec![]));
    assert!(rules.effects.is_empty());
    assert!(rules.calls.into_inner().is_empty());
}
