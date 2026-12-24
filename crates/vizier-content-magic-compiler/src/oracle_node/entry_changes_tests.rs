//! The entry changes of a resolving move (rules 611.2e and 614.12).
use super::NodeAbility;
use super::tests::audit;
use crate::gather::Gather as _;
use vizier_rules::{ActionKind, Operation};

fn lowers(type_line: &str, text: &str) {
    let rows = audit(type_line, text);
    assert!(
        !rows.is_empty() && rows.iter().all(|row| row.lowered.is_some()),
        "{text}: {rows:?}"
    );
}

fn refuses(type_line: &str, text: &str) {
    let rows = audit(type_line, text);
    assert!(
        rows.iter().any(|row| row.lowered.is_none()),
        "{text}: {rows:?}"
    );
}

/// The changes are one continuous effect of the moved object, whatever they
/// change. The move keeps its counters and its controller.
#[test]
fn a_returned_object_takes_its_entry_changes() {
    for text in [
        "Return target creature card from your graveyard to the battlefield. It's a black Zombie in addition to its other colors and types.",
        "Return target creature card with mana value 6 or less from your graveyard to the battlefield. It's an artifact. (It's no longer a creature.)",
        "Return target creature card from your graveyard to the battlefield. It's a Skeleton in addition to its other types and has no abilities.",
        "Return all creature cards from your graveyard to the battlefield. Each of them is a 1/1 Spirit with flying in addition to its other types.",
    ] {
        lowers("Sorcery", text);
    }
    // One returned object with a counter and new base values.
    lowers(
        "Creature \u{2014} Spirit",
        "Whenever this creature attacks, return up to one target artifact, creature, or non-Aura enchantment card with mana value 3 or less from your graveyard to the battlefield with a finality counter on it. It's a 1/1 Spirit creature with flying in addition to its other types.",
    );
}

/// A perpetual change is a change of the card (a digital rule), so it is an
/// instruction of its own after the move and no change of the entry.
#[test]
fn a_perpetual_change_acts_on_the_returned_card_after_the_move() {
    let text = "Return target creature card from your graveyard to the battlefield. It perpetually gains flying.";
    let rows = audit("Sorcery", text);
    let Some(NodeAbility::Spell(body)) = &rows[0].lowered else {
        panic!("{text}: {rows:?}")
    };
    let actions: Vec<ActionKind> = body
        .program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ApplyAction { kind, .. } = operation {
                Some(*kind)
            } else {
                None
            }
        })
        .gather();
    assert_eq!(
        actions
            .iter()
            .filter(|kind| **kind == ActionKind::PerpetualKeyword)
            .count(),
        1,
        "{actions:?}"
    );
    assert!(
        !actions.contains(&ActionKind::CreateContinuousEffect),
        "{actions:?}"
    );
    // A card record names no one lost ability.
    refuses(
        "Sorcery",
        "Return target creature card from your graveyard to the battlefield. It perpetually loses flying.",
    );
}

/// The copy effect keeps its condition, which the entry asks (rule 614.12).
#[test]
fn an_optional_entry_copy_keeps_its_condition() {
    lowers(
        "Creature \u{2014} Shapeshifter",
        "Raid \u{2014} If you attacked this turn, you may have this creature enter as a copy of any creature on the battlefield.",
    );
    // Exceptions under a condition are two offers, and a token that embalm
    // makes has no object for the condition to read.
    refuses(
        "Creature \u{2014} Shapeshifter",
        "You may have this creature enter as a copy of any creature on the battlefield, except if this creature was embalmed, the token has no mana cost, it's white, and it's a Zombie in addition to its other types.",
    );
    // The keyword of one paid kicker cost is no offer: the creature enters
    // with it when that cost was paid (rule 702.33e).
    lowers(
        "Creature \u{2014} Volver",
        "Kicker {1}{R} and/or {G}\nIf this creature was kicked with its {1}{R} kicker, it enters with two +1/+1 counters on it and with first strike.\nIf this creature was kicked with its {G} kicker, it enters with a +1/+1 counter on it and with trample.",
    );
}

/// The rule of the entries for a turn is the restriction a permanent states.
#[test]
fn an_entry_tapped_rule_of_a_spell_lasts_for_the_turn() {
    lowers("Instant", "Permanents enter tapped this turn.");
    // No restriction names the permanents of the effect's controller.
    refuses("Sorcery", "Lands you control enter tapped this turn.");
}
