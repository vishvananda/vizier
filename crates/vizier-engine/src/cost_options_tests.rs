use super::{CombinationRules, ExpansionRules, combine, expand};
use std::cell::RefCell;

#[derive(Default)]
struct Rules {
    visits: RefCell<Vec<(Vec<i8>, i8)>>,
    terms: RefCell<usize>,
}
impl CombinationRules for Rules {
    type Cost = Vec<i8>;
    type Choice = i8;
    type Error = &'static str;
    fn combine(&self, base: &Vec<i8>, choice: &i8) -> Result<Option<Vec<i8>>, &'static str> {
        self.visits.borrow_mut().push((base.clone(), *choice));
        match choice {
            -1 => Ok(None),
            -2 => Err("combination"),
            _ => {
                let mut result = base.clone();
                result.push(*choice);
                Ok(Some(result))
            }
        }
    }
}
impl ExpansionRules for Rules {
    type Term = Option<Vec<i8>>;
    fn choices(&self, term: &Self::Term) -> Result<Vec<i8>, &'static str> {
        *self.terms.borrow_mut() += 1;
        term.clone().ok_or("term")
    }
}

#[test]
fn expansion_keeps_term_base_and_choice_order_including_equal_options() {
    let rules = Rules::default();
    let expanded = expand(&rules, vec![9], &[Some(vec![2, 1]), Some(vec![4, 4, 3])]).unwrap();
    assert_eq!(
        expanded,
        [
            vec![9, 2, 4],
            vec![9, 2, 4],
            vec![9, 2, 3],
            vec![9, 1, 4],
            vec![9, 1, 4],
            vec![9, 1, 3],
        ]
    );
    assert_eq!(*rules.terms.borrow(), 2);
    assert_eq!(rules.visits.borrow().len(), 8);
}

#[test]
fn omitted_combinations_do_not_remove_other_bases_or_reorder_survivors() {
    let rules = Rules::default();
    assert_eq!(
        combine(&rules, vec![vec![7], vec![2]], &[3, -1, 1]),
        Ok(vec![vec![7, 3], vec![7, 1], vec![2, 3], vec![2, 1]])
    );
    assert_eq!(rules.visits.borrow().len(), 6);
}

#[test]
fn fatal_errors_stop_without_returning_partial_options_or_visiting_later_terms() {
    let rules = Rules::default();
    assert_eq!(
        expand(&rules, vec![], &[Some(vec![1, -2, 3]), Some(vec![4])]),
        Err("combination")
    );
    assert_eq!(*rules.terms.borrow(), 1);
    assert_eq!(*rules.visits.borrow(), [(vec![], 1), (vec![], -2)]);
    let rules = Rules::default();
    assert_eq!(
        expand(&rules, vec![], &[Some(vec![1]), None, Some(vec![2])]),
        Err("term")
    );
    assert_eq!(*rules.terms.borrow(), 2);
    assert_eq!(*rules.visits.borrow(), [(vec![], 1)]);
}

#[test]
fn empty_declarations_keep_the_seed_and_empty_products_still_validate_terms() {
    let rules = Rules::default();
    assert_eq!(expand(&rules, vec![9], &[]), Ok(vec![vec![9]]));
    assert_eq!(combine(&rules, vec![], &[1]), Ok(vec![]));
    assert_eq!(combine(&rules, vec![vec![9]], &[]), Ok(vec![]));
    assert!(rules.visits.borrow().is_empty());
    assert_eq!(expand(&rules, vec![9], &[Some(vec![]), None]), Err("term"));
    assert_eq!(*rules.terms.borrow(), 2);
    assert!(rules.visits.borrow().is_empty());
}
