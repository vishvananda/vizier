use super::NodeCapability;
use super::tests::audit;
use vizier_rules::{ActionKind, Operation, SelectorKind};

fn lowers(type_line: &str, text: &str) {
    let rows = audit(type_line, text);
    assert!(
        rows.iter().all(|row| row.lowered.is_some()),
        "{text}: {rows:?}"
    );
}

fn refuses(type_line: &str, text: &str, capability: NodeCapability) {
    let rows = audit(type_line, text);
    assert!(
        rows.iter()
            .flat_map(|row| &row.refusals)
            .any(|refusal| refusal.capability == capability),
        "{text}: {rows:?}"
    );
}

#[test]
fn every_card_of_a_named_zone_is_one_group() {
    for text in [
        "Return all creature cards from your graveyard to the battlefield.",
        "Return all land cards from your graveyard to the battlefield tapped.",
        "Return all enchantment cards from your graveyard to your hand.",
        "Target player shuffles their graveyard into their library.",
        "Return to your hand all creature cards in your graveyard that were put there from the battlefield this turn.",
    ] {
        lowers("Sorcery", text);
    }
}

/// The engine asks for the object that each Aura of the group enchants
/// (rule 303.4f).
#[test]
fn a_group_entry_that_can_hold_an_aura_lowers() {
    for text in [
        "Return all enchantment cards from your graveyard to the battlefield.",
        "Return all permanent cards from your graveyard to the battlefield.",
    ] {
        lowers("Sorcery", text);
    }
}

/// An object that resolves counts the cards as it states the number (rule
/// 608.2h). A static value is computed again in each view, which does not hold
/// the hidden cards (rule 402.3).
#[test]
fn a_count_does_not_enumerate_a_hand() {
    let text = "Destroy target creature with mana value 4 or less. You gain 1 life for each creature card in its controller's hand.";
    let rows = audit("Sorcery", text);
    let [row] = rows.as_slice() else {
        panic!("{rows:?}");
    };
    let Some(super::frame::NodeAbility::Spell(body)) = &row.lowered else {
        panic!("{rows:?}");
    };
    let operations = &body.program.operations;
    let hand = operations
        .iter()
        .find_map(|operation| {
            if let Operation::ResolveRegion {
                out,
                kind: vizier_rules::RegionKind::Hand,
                owner: Some(_),
            } = operation
            {
                Some(*out)
            } else {
                None
            }
        })
        .expect("the hand of one player");
    let cards = operations
        .iter()
        .find_map(|operation| {
            if let Operation::Select {
                out,
                selector: SelectorKind::ObjectsInRegion,
                inputs,
                ..
            } = operation
                && inputs.as_slice() == [hand]
            {
                Some(*out)
            } else {
                None
            }
        })
        .expect("the cards of that hand");
    assert!(
        operations.iter().any(|operation| matches!(
            operation,
            Operation::SelectMatching { objects, predicate, .. }
                if *objects == cards
                    && *predicate == vizier_rules::ObjectPredicate::CardTypes(
                        vizier_content_magic::PermanentType::Creature.runtime_bit()
                    )
        )),
        "{:?}",
        body.program
    );
    refuses(
        "Enchantment",
        "Creatures you control get +1/+1 for each creature card in your hand.",
        NodeCapability::Engine("count of the hidden cards that a filter describes"),
    );
}

#[test]
fn the_shuffle_moves_the_cards_before_it_shuffles() {
    let text = "Target player shuffles their graveyard into their library.";
    let rows = audit("Sorcery", text);
    let Some(crate::oracle_node::NodeAbility::Spell(body)) = &rows[0].lowered else {
        panic!("{text}: {:?}", rows[0].refusals)
    };
    let operations = body.program.operations.as_slice();
    let moved = operations
        .iter()
        .position(|operation| matches!(operation, Operation::Simultaneous { .. }));
    let shuffled = operations.iter().position(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                ..
            }
        )
    });
    assert!(moved.is_some() && moved < shuffled, "{operations:?}");
    assert!(operations.iter().any(|operation| matches!(
        operation,
        Operation::Select {
            selector: SelectorKind::ObjectsInRegion,
            ..
        }
    )));
}
