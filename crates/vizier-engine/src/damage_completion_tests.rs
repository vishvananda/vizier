use super::{
    Assignment, CompletionRules, DamageEvent, DamagePreventionResult, SourceAssignment, complete,
};
use std::cell::RefCell;
use vizier_core::CheckedI64;

type Packet = DamageEvent<SourceAssignment<u8, (u8, i64)>, DamagePreventionResult<u8>>;
#[derive(Default)]
struct Fixture {
    trace: RefCell<Vec<&'static str>>,
    applied: Vec<(u8, i64)>,
    reject_total: bool,
}
impl CompletionRules for Fixture {
    type Assignment = SourceAssignment<u8, (u8, i64)>;
    type Prevention = DamagePreventionResult<u8>;
    type Result = ();
    type Prepared = Vec<(u8, i64)>;
    type Binding = u8;
    type Output = usize;
    type Error = &'static str;

    fn begin(&self, event: &Packet) -> Result<Self::Prepared, Self::Error> {
        self.trace.borrow_mut().push("begin");
        if event.prevention.iter().any(|result| !result.is_valid()) {
            return Err("pool");
        }
        Ok(Vec::new())
    }
    fn bind(&self, assignment: &Self::Assignment) -> Result<u8, Self::Error> {
        self.trace.borrow_mut().push("bind");
        let source = *assignment.source();
        if source == 0 || assignment.recipients().is_empty() {
            return Err("source");
        }
        Ok(source)
    }
    fn collect(
        &self,
        prepared: &mut Self::Prepared,
        _: &Self::Assignment,
        source: &u8,
        recipient: &(u8, i64),
    ) -> Result<(), Self::Error> {
        self.trace.borrow_mut().push("recipient");
        if recipient.0 != *source || recipient.1 <= 0 {
            return Err("recipient");
        }
        prepared.push(*recipient);
        Ok(())
    }
    fn validate(&self, _: &mut Self::Prepared, _: &[()]) -> Result<(), Self::Error> {
        self.trace.borrow_mut().push("validate");
        if self.reject_total {
            return Err("total");
        }
        Ok(())
    }
    fn apply(&mut self, prepared: Self::Prepared) -> Result<usize, Self::Error> {
        self.trace.borrow_mut().push("apply");
        self.applied = prepared;
        Ok(self.applied.len())
    }
}
fn packet() -> Packet {
    Packet {
        assignments: vec![
            SourceAssignment {
                source: 7,
                recipients: vec![(7, 3), (7, 1)],
            },
            SourceAssignment {
                source: 2,
                recipients: vec![(2, 4)],
            },
        ],
        prevention: vec![],
        results: vec![],
    }
}
#[test]
fn completion_binds_every_source_and_preserves_recipients_before_one_application() {
    let mut rules = Fixture::default();
    assert_eq!(complete(&mut rules, &packet()), Ok(3));
    assert_eq!(rules.applied, [(7, 3), (7, 1), (2, 4)]);
    assert_eq!(
        *rules.trace.borrow(),
        [
            "begin",
            "bind",
            "recipient",
            "recipient",
            "bind",
            "recipient",
            "validate",
            "apply"
        ]
    );
}
#[test]
fn late_source_recipient_and_aggregate_refusals_never_apply_a_prefix() {
    for case in 0..4 {
        let mut event = packet();
        let mut rules = Fixture::default();
        let expected = match case {
            0 => {
                event.assignments[1].source = 0;
                "source"
            }
            1 => {
                event.assignments[1].recipients[0].0 = 7;
                "recipient"
            }
            2 => {
                event.assignments[1].recipients.clear();
                "source"
            }
            3 => {
                rules.reject_total = true;
                "total"
            }
            _ => unreachable!(),
        };
        assert_eq!(complete(&mut rules, &event), Err(expected));
        assert!(rules.applied.is_empty());
        assert!(!rules.trace.borrow().contains(&"apply"));
    }
}
#[test]
fn finite_pool_receipts_require_positive_exact_nonnegative_consumption() {
    for (before, after, prevented, valid) in [
        (4, 1, 3, true),
        (4, 0, 4, true),
        (4, 4, 0, false),
        (4, -1, 5, false),
        (4, 1, 2, false),
        (-1, 0, -1, false),
        (i64::MAX, i64::MIN, 1, false),
    ] {
        let receipt = DamagePreventionResult {
            effect: 1,
            prevented: CheckedI64::new(prevented),
            shield_before: CheckedI64::new(before),
            shield_after: CheckedI64::new(after),
        };
        assert_eq!(receipt.is_valid(), valid);
        let event = Packet {
            assignments: vec![],
            prevention: vec![receipt],
            results: vec![],
        };
        let mut rules = Fixture::default();
        assert_eq!(complete(&mut rules, &event).is_ok(), valid);
        assert_eq!(rules.trace.borrow().contains(&"apply"), valid);
    }
}
