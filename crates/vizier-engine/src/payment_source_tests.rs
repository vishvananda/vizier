use super::{SourceRules, execute};
use std::cell::RefCell;

#[derive(Clone)]
struct Selection {
    source: u8,
    input: Option<u8>,
    output: Vec<u8>,
    available: bool,
    fails: bool,
}
impl Selection {
    fn new(source: u8, input: Option<u8>, output: &[u8]) -> Self {
        Self {
            source,
            input,
            output: output.to_vec(),
            available: true,
            fails: false,
        }
    }
}
#[derive(Default)]
struct Rules {
    calls: RefCell<Vec<(u8, &'static str)>>,
}
impl Rules {
    fn called(&self, source: u8, stage: &'static str) {
        self.calls.borrow_mut().push((source, stage));
    }
}
impl SourceRules for Rules {
    type Source = u8;
    type Selection = Selection;
    type Unit = u8;
    type Error = &'static str;
    fn source(&self, selection: &Selection) -> u8 {
        selection.source
    }
    fn duplicate(&self) -> &'static str {
        "duplicate"
    }
    fn validate(&self, selection: &Selection) -> Result<(), &'static str> {
        self.called(selection.source, "validate");
        selection.available.then_some(()).ok_or("unavailable")
    }
    fn pay_activation(&self, selection: &Selection, pool: &[u8]) -> Result<Vec<u8>, &'static str> {
        self.called(selection.source, "pay");
        let mut remaining = pool.to_vec();
        if let Some(input) = selection.input {
            let index = remaining
                .iter()
                .position(|unit| *unit == input)
                .ok_or("cost")?;
            remaining.remove(index);
        }
        Ok(remaining)
    }
    fn produce(&mut self, selection: &Selection) -> Result<Vec<u8>, &'static str> {
        self.called(selection.source, "produce");
        if selection.fails {
            return Err("production");
        }
        Ok(selection.output.clone())
    }
}

#[test]
fn earlier_output_funds_later_activation_and_preserves_unit_order() {
    let chain = [
        Selection::new(1, Some(7), &[2, 3]),
        Selection::new(2, Some(2), &[4, 5]),
    ];
    let mut pool = vec![7, 8];
    let mut rules = Rules::default();
    execute(&mut rules, &chain, &mut pool).unwrap();
    assert_eq!(pool, [8, 3, 4, 5]);
    assert_eq!(
        *rules.calls.borrow(),
        [
            (1, "validate"),
            (1, "pay"),
            (1, "produce"),
            (2, "validate"),
            (2, "pay"),
            (2, "produce")
        ]
    );
    let mut reversed = chain.to_vec();
    reversed.reverse();
    let mut rules = Rules::default();
    let mut pool = vec![7, 8];
    assert_eq!(execute(&mut rules, &reversed, &mut pool), Err("cost"));
    assert_eq!(pool, [7, 8]);
    assert_eq!(*rules.calls.borrow(), [(2, "validate"), (2, "pay")]);
}

#[test]
fn repeated_identity_is_refused_before_validating_another_variant() {
    let selections = [
        Selection::new(1, None, &[2]),
        Selection::new(1, Some(2), &[3]),
    ];
    let mut rules = Rules::default();
    let mut pool = vec![];
    assert_eq!(
        execute(&mut rules, &selections, &mut pool),
        Err("duplicate")
    );
    assert_eq!(pool, [2]);
    assert_eq!(
        *rules.calls.borrow(),
        [(1, "validate"), (1, "pay"), (1, "produce")]
    );
}

#[test]
fn failures_leave_only_the_executed_prefix_and_never_visit_later_sources() {
    for stage in ["unavailable", "cost", "production"] {
        let mut middle = Selection::new(2, Some(2), &[3]);
        match stage {
            "unavailable" => middle.available = false,
            "cost" => middle.input = Some(9),
            "production" => middle.fails = true,
            _ => unreachable!(),
        }
        let selections = [
            Selection::new(1, None, &[2]),
            middle,
            Selection::new(3, None, &[4]),
        ];
        let mut rules = Rules::default();
        let mut pool = vec![8];
        assert_eq!(execute(&mut rules, &selections, &mut pool), Err(stage));
        assert_eq!(
            pool,
            if stage == "production" {
                vec![8]
            } else {
                vec![8, 2]
            }
        );
        let calls = rules.calls.into_inner();
        assert!(calls.iter().all(|(source, _)| *source < 3));
        assert_eq!(
            calls.last(),
            Some(&(
                2,
                match stage {
                    "unavailable" => "validate",
                    "cost" => "pay",
                    _ => "produce",
                }
            ))
        );
    }
}

#[test]
fn empty_selection_preserves_the_existing_pool() {
    let mut rules = Rules::default();
    let mut pool = vec![3, 1];
    execute(&mut rules, &[], &mut pool).unwrap();
    assert_eq!(pool, [3, 1]);
    assert!(rules.calls.into_inner().is_empty());
}
