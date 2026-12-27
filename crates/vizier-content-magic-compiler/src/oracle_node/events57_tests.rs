//! Damaged players that the watch compares, and numbers of counters.

use crate::gather::Gather as _;

use super::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

#[test]
fn a_damaged_player_is_compared_with_the_owner_or_by_lands() {
    for text in [
        "Whenever a creature deals combat damage to its owner, draw a card.",
        "Flying\nWhenever this creature deals combat damage to a player who controls more lands \
         than you, draw a card.",
    ] {
        assert_eq!(
            refusals("Creature — Bird", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
    // More creatures are another relation, which the watch does not compare.
    let fewer = refusals(
        "Creature — Bird",
        "Whenever this creature deals combat damage to a player who controls more creatures than \
         you, draw a card.",
    );
    assert!(
        fewer
            .iter()
            .any(|refusal| refusal.contains("this damaged player relation")),
        "{fewer:?}"
    );
}

#[test]
fn the_number_of_counters_that_were_put_or_moved_is_read() {
    for text in [
        "Put two +1/+1 counters on target creature. You gain that much life.",
        "Move all +1/+1 counters from target creature you control onto another target creature. \
         If one or more +1/+1 counters are moved this way, you gain that much life.",
    ] {
        assert_eq!(refusals("Sorcery", text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn a_permanent_and_a_spell_are_watched_by_one_ability() {
    let text = "Flying\nHaste (This creature can attack and {T} as soon as it comes under your \
                control.)\nWhenever an opponent is dealt damage by a red instant or sorcery spell \
                you control or by a red planeswalker you control, return this card from your \
                graveyard to your hand.";
    assert_eq!(refusals("Creature — Phoenix", text), Vec::<String>::new());
}

#[test]
fn a_card_sees_its_own_arrival_from_the_library() {
    let text = "When this card is put into your graveyard from your library, you gain 1 life.";
    assert_eq!(refusals("Sorcery", text), Vec::<String>::new());
    // A card in the hand is not watched for that move.
    let hand = refusals(
        "Sorcery",
        "When this card is put into your graveyard from your hand, you gain 1 life.",
    );
    assert!(!hand.is_empty(), "{hand:?}");
}

#[test]
fn a_step_narrowed_to_your_turn_is_your_step() {
    let text = "At end of combat on your turn, if you attacked this turn, you gain 1 life.";
    assert_eq!(refusals("Creature", text), Vec::<String>::new());
}

#[test]
fn your_activation_is_observed_beside_another_event() {
    let text = "Whenever a creature you control enters and whenever you activate a power-up ability, you gain 1 life.";
    assert_eq!(refusals("Creature", text), Vec::<String>::new());
}

#[test]
fn an_attached_permanent_sacrifices_itself_or_its_host_controller_chooses() {
    let knife = "Equipped creature gets +2/+0.\nWhenever equipped creature attacks, you may \
                 sacrifice this Equipment. If you do, this Equipment deals 2 damage to any \
                 target.\nEquip {2} ({2}: Attach to target creature you control. Equip only as a \
                 sorcery.)";
    assert_eq!(
        refusals("Artifact — Equipment", knife),
        Vec::<String>::new()
    );
    let march = "Enchant creature\nWhen enchanted creature leaves the battlefield, its \
                 controller sacrifices a creature of their choice.";
    assert_eq!(refusals("Enchantment — Aura", march), Vec::<String>::new());
    // The controller of a host that stays is read by another frame.
    let attacks = refusals(
        "Enchantment — Aura",
        "Enchant creature\nWhenever enchanted creature attacks, its controller sacrifices a \
         creature of their choice.",
    );
    assert!(
        attacks
            .iter()
            .any(|refusal| refusal.contains("resolution sacrifice in this trigger")),
        "{attacks:?}"
    );
}

#[test]
fn a_blocker_with_a_quality_is_read_from_the_source_side() {
    let shield = "Equipped creature gets +0/+2 and has hexproof and \"Whenever a creature with \
                  deathtouch blocks or becomes blocked by this creature, destroy that \
                  creature.\"\nEquip {2} ({2}: Attach to target creature you control. Equip only \
                  as a sorcery.)";
    assert_eq!(
        refusals("Artifact — Equipment", shield),
        Vec::<String>::new()
    );
}

#[test]
fn a_sacrificed_permanent_is_measured_beside_a_target() {
    for text in [
        "Whenever you sacrifice another creature, target player gains life equal to its mana \
         value.",
        "Flying, trample\nWhenever you sacrifice another creature, exile cards equal to its mana \
         value from the top of target player's library. Until your next end step, you may play \
         those cards, and mana of any type can be spent to cast those spells.",
    ] {
        assert_eq!(
            refusals("Creature — Demon", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
}

#[test]
fn a_declaration_of_an_exact_number_of_attackers_is_read() {
    for text in [
        "When you attack with exactly two creatures, draw a card.",
        "When you attack with exactly three creatures, draw a card.",
    ] {
        assert_eq!(refusals("Creature", text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn a_state_is_read_as_a_spell_is_cast() {
    for text in [
        "Whenever you cast a spell while you control a creature, you gain 1 life.",
        "Whenever you cast an instant or sorcery spell while this creature is attacking, copy that \
         spell. You may choose new targets for the copy.",
    ] {
        assert_eq!(refusals("Creature", text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn a_player_who_was_attacked_by_a_described_permanent_is_read() {
    let text = "Deathtouch\nOther Assassins you control get +1/+1.\nWhenever a player loses the \
                game, if they were attacked this turn by an Assassin you controlled, you win the \
                game.";
    assert_eq!(
        refusals("Legendary Creature — Human Assassin", text),
        Vec::<String>::new()
    );
}

#[test]
fn a_lone_attack_of_a_creature_on_a_player_is_observed() {
    let text = "Whenever a creature you control attacks a player alone, it gains double strike \
                until end of turn.";
    assert_eq!(refusals("Creature", text), Vec::<String>::new());
}

#[test]
fn a_mode_of_an_attack_or_block_trigger_reads_no_value_of_the_event() {
    let text = "Whenever you attack, choose one \u{2014}\n\u{2022} Create a 1/1 white Vampire \
                creature token.\n\u{2022} You gain 2 life.";
    assert_eq!(refusals("Creature", text), Vec::<String>::new());
}
