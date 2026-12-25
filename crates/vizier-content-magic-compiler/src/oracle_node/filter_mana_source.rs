//! The tests that a source of spent mana answers as it last was (rule
//! 608.2h).
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::ObjectPredicate;

/// Whether every node of the test reads what a last-known record keeps.
pub(in crate::oracle_node) fn is_read(test: &ObjectPredicate) -> bool {
    let mut read = true;
    test.visit(&mut |node| {
        read &= matches!(
            node,
            ObjectPredicate::All(_)
                | ObjectPredicate::Any(_)
                | ObjectPredicate::Not(_)
                | ObjectPredicate::CardTypes(_)
                | ObjectPredicate::Supertype(_)
                | ObjectPredicate::Subtype(_)
                | ObjectPredicate::Token
                | ObjectPredicate::SameObject(_)
        );
    });
    read
}
