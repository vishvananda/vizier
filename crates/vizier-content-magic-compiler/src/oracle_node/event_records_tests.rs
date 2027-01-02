//! What the record of an event keeps for a later question, and the near
//! misses that stay refused.
use super::event_readers_tests::{admitted, catalogued, refused, triggers};
use crate::{PlayerAction, TriggerEventKind};
use vizier_content_magic::REFLEXIVE_LINK_ROLE;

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

/// Rules 603.12 and 605.3b: no instruction of the mana ability creates the
/// second ability, which is linked with it instead.
#[test]
fn the_activation_of_a_mana_ability_is_the_event_of_its_reflexive_trigger() {
    for text in [
        "{T}: Add {C}. When you do, mill two cards.",
        "{T}, Exile a card from your graveyard: Add {R}. When you do, this artifact deals 1 \
         damage to each opponent.",
    ] {
        let (_, catalog) = catalogued("Artifact", text);
        let mana = catalog
            .abilities
            .iter()
            .find(|ability| {
                ability
                    .activation
                    .as_ref()
                    .is_some_and(|activation| activation.is_mana_ability)
            })
            .expect("a mana ability");
        let linked = catalog
            .linked_ability_with_role(mana.id, REFLEXIVE_LINK_ROLE)
            .and_then(|id| catalog.ability(id))
            .expect("the second ability");
        let trigger = linked.trigger.as_ref().expect("a trigger");
        assert_eq!(trigger.event, TriggerEventKind::Reflexive);
    }
}

/// The observer keeps the permanent that a player turned face up, and tests
/// the token that a player created.
#[test]
fn an_act_of_a_player_names_its_permanent() {
    let card = admitted(
        "Enchantment",
        "Whenever you turn a permanent face up, put a +1/+1 counter on it.",
    );
    assert_eq!(
        triggers(&card)[0].event,
        TriggerEventKind::PlayerAction(PlayerAction::TurnFaceUp)
    );
    let body = &card.abilities[0].program;
    let objects = body
        .parameters
        .iter()
        .filter(|parameter| parameter.value_type == vizier_rules::ValueType::Object);
    assert_eq!(objects.count(), 1);
    let card = admitted(
        "Enchantment",
        "Whenever you create a Blood token, draw a card.",
    );
    assert!(triggers(&card)[0].object_filter.is_some());
}
