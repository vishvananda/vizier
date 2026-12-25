//! The operands of a library selection (CR 701.23): the chooser, the cards
//! and the number; then whether it is required, the order and the owner. A
//! search of several zones adds the library cards and whether to look through
//! them. A test of the whole answer adds its code, a number bound and one set
//! of cards for each group.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use crate::{Register, SelectionSetTest, ValueType, library_sight};

/// Whether the operands after the number form one of these shapes.
pub(crate) fn agree(inputs: &[Register], constants: &BTreeMap<u16, i64>) -> bool {
    let Some((_, tail)) = inputs.split_at_checked(3) else {
        return false;
    };
    if tail.is_empty() {
        return true;
    }
    let Some((fixed, mut test)) = tail.split_at_checked(3) else {
        return false;
    };
    if !typed(
        fixed,
        &[ValueType::Bool, ValueType::Bool, ValueType::Player],
    ) {
        return false;
    }
    if library_sight::searches_zones(inputs) {
        let Some((zones, after)) = test.split_at_checked(2) else {
            return false;
        };
        if !typed(zones, &[ValueType::ObjectSet, ValueType::Bool]) {
            return false;
        }
        test = after;
    }
    let [code, bound, groups @ ..] = test else {
        return test.is_empty();
    };
    let Some(stated) = constants
        .get(&code.index)
        .and_then(|code| SelectionSetTest::from_code(*code))
    else {
        return false;
    };
    typed(&[*code, *bound], &[ValueType::Int, ValueType::Int])
        && groups
            .iter()
            .all(|group| group.value_type == ValueType::ObjectSet)
        && (stated == SelectionSetTest::OneForEach) != groups.is_empty()
}

fn typed(inputs: &[Register], types: &[ValueType]) -> bool {
    inputs
        .iter()
        .map(|input| input.value_type)
        .eq(types.iter().copied())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registers(types: &[ValueType]) -> Vec<Register> {
        (0_u16..)
            .zip(types)
            .map(|(index, value_type)| Register {
                index,
                value_type: *value_type,
            })
            .collect()
    }

    #[test]
    fn a_wrong_test_of_an_answer_is_refused() {
        use ValueType::{Bool, Int, ObjectSet, Player};
        let plain = [Player, ObjectSet, Int, Bool, Bool, Player];
        let tested = |tail: &[ValueType], code: i64| {
            let types = [plain.as_slice(), tail].concat();
            agree(&registers(&types), &BTreeMap::from([(6, code), (8, code)]))
        };
        let names = SelectionSetTest::DifferentNames.code();
        let groups = SelectionSetTest::OneForEach.code();
        assert!(tested(&[], names));
        assert!(tested(&[Int, Int], names));
        assert!(tested(&[Int, Int, ObjectSet], groups));
        assert!(tested(&[ObjectSet, Bool], names));
        assert!(tested(&[ObjectSet, Bool, Int, Int], names));
        assert!(!tested(&[Int], names), "no bound");
        assert!(!tested(&[Int, Bool], names), "bound of another type");
        assert!(!tested(&[Int, Int], 99), "unknown code");
        assert!(!tested(&[Int, Int, ObjectSet], names), "groups without use");
        assert!(!tested(&[Int, Int], groups), "no group");
        assert!(!tested(&[Int, Int, Int], groups), "group that is no set");
        assert!(!tested(&[ObjectSet], names), "half of a search of zones");
        assert!(!agree(&registers(&plain[..5]), &BTreeMap::new()));
    }
}
