//! What the record of an event keeps for a later question, and the near
//! misses that stay refused.
use super::event_readers_tests::{admitted, refused};

/// Rules 608.2i and 700.9: an arrival keeps the keywords of the permanent, and
/// a departure also whether it was modified.
#[test]
fn a_move_keeps_the_keywords_and_whether_the_permanent_was_modified() {
    for text in [
        "If another creature with flying entered the battlefield under your control this turn, \
         creatures you control have haste.",
        "At the beginning of each end step, if a modified creature died under your control this \
         turn, draw a card.",
        "At the beginning of each end step, if a creature with flying died this turn, draw a \
         card.",
        "At the beginning of each end step, if you sacrificed a creature with flying this turn, \
         draw a card.",
    ] {
        admitted("Enchantment", text);
    }
    for kind in ["an enchanted", "a tapped"] {
        refused(
            &format!(
                "At the beginning of each end step, if {kind} creature died under your control \
                 this turn, draw a card."
            ),
            "characteristic that a move does not record",
        );
    }
}
