//! Whole-ability grants, and trigger bodies that use an event object beside
//! another captured value.
use super::CompilePath;

/// Lower every ability of one printed text and validate its catalog.
fn admitted(type_line: &str, text: &str) {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let card = super::tests::probe_source(type_line, text);
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let compiled = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

fn refused(type_line: &str, text: &str) {
    let audit = super::tests::audit(type_line, text);
    assert!(audit.iter().any(|ability| !ability.admitted()), "{text}");
}

/// Rule 608.2c: a value that an earlier instruction made sits beside the
/// permanent of the event.
#[test]
fn a_captured_value_sits_beside_the_permanent_of_the_event() {
    for (type_line, text) in [
        (
            "Artifact",
            "Whenever a nonartifact permanent you control enters, you may return another permanent you control that shares a permanent type with it to its owner's hand.",
        ),
        (
            "Enchantment",
            "Whenever an enchantment you control enters, create a 2/2 white Cat creature token. If that enchantment is an Aura, you may attach it to the token.",
        ),
        (
            "Enchantment",
            "Whenever a creature enters, its controller sacrifices a creature or land of their choice.",
        ),
    ] {
        admitted(type_line, text);
    }
}

/// Rule 603.7c: the later program reads what its creator captured, and no
/// input of the event.
#[test]
fn a_schedule_sits_beside_the_permanent_of_the_event() {
    admitted(
        "Enchantment",
        "Whenever a nontoken creature you control enters, create a token that's a copy of that creature. That token gains haste. Exile it at the beginning of the next end step.",
    );
}

/// The collector stores how many of the event's cards match (rule 603.2c).
#[test]
fn a_grouped_zone_change_supplies_its_count() {
    admitted(
        "Creature — Fish",
        "Whenever you discard one or more cards, put that many +1/+1 counters on this creature.",
    );
}

/// Rules 603.2 and 603.2h: an event that its condition refuses spends no use.
#[test]
fn a_turn_condition_sits_beside_a_use_limit() {
    admitted(
        "Creature — Bird",
        "Whenever a card leaves your graveyard during your turn, draw a card. This ability triggers only once each turn.",
    );
}

/// Rule 608.2h: a sacrifice gives no permanent to another player, so "its
/// controller" from before it is that player.
#[test]
fn a_controller_is_kept_across_a_sacrifice() {
    admitted(
        "Instant",
        "Return target nonland permanent to its owner's hand. Then that permanent's controller may sacrifice a land of their choice. If the player does, they may copy this spell and may choose a new target for that copy.",
    );
}

/// Rule 603.4: an intervening "if" reads the object that the observer keeps.
#[test]
fn a_condition_reads_the_described_permanent_of_an_event() {
    admitted(
        "Enchantment",
        "Whenever a permanent you control is turned face up, if it's a creature, it gets +2/+2 until end of turn.",
    );
}

/// A hit whose condition keeps the dealer keeps no damaged player.
#[test]
fn a_hit_keeps_one_of_its_dealer_and_its_player() {
    refused(
        "Creature — Human",
        "Whenever a creature you control deals combat damage to a player, if that creature entered this turn, that player discards a card.",
    );
}

/// Rule 604.3a: a granted definition of power and toughness is an ordinary
/// static ability of the permanent that receives it.
#[test]
fn a_granted_static_ability_states_a_value_or_a_rule_of_combat() {
    for (type_line, text) in [
        (
            "Artifact",
            "{1}: Until end of turn, this artifact becomes a Construct artifact creature with \"This creature's power and toughness are each equal to the number of charge counters on it.\"",
        ),
        (
            "Land",
            "{3}{B}{G}: Until end of turn, this land becomes a black and green Plant Zombie creature with \"This creature's power and toughness are each equal to the number of creature cards in your graveyard.\" It's still a land.",
        ),
        (
            "Instant",
            "Each creature your opponents control gains \"This creature can't block Giants or Warriors.\" until end of turn.",
        ),
        (
            "Creature — Human",
            "{1}: Until end of turn, this creature gains \"This creature's power is equal to the number of cards in your hand.\"",
        ),
    ] {
        admitted(type_line, text);
    }
}

/// Rule 613.1: the color, the size and the granted ability of the source
/// apply each in its own layer.
#[test]
fn a_permanent_changes_its_color_beside_its_other_changes() {
    admitted(
        "Creature — Bird Horror",
        "Threshold — As long as there are seven or more cards in your graveyard, this creature gets +1/+1, is black, and has \"{2}{B}, {T}: Destroy target blue creature.\"",
    );
}

/// Rule 611.2c: the permanents that an instruction put onto the battlefield
/// are a fixed set, also when the move states no receipt.
#[test]
fn a_grant_reads_the_permanent_that_entered() {
    admitted(
        "Creature — Vampire",
        "Whenever this creature attacks, return target creature card from your graveyard to the battlefield tapped and attacking. It gains \"When this creature dies, draw a card.\"",
    );
}

/// Rules 603.2h and 707.10: the use of a limit stands beside its copy.
#[test]
fn a_copy_sits_beside_the_record_of_a_use() {
    admitted(
        "Enchantment",
        "Whenever you cast a noncreature spell, you may copy it. You may choose new targets for the copy.",
    );
    // Engine gap: the decision to copy continues only the program of the
    // copy alone, and a once-each-turn copy records its use in it.
    let text = "Whenever you cast a noncreature spell, you may copy it. You may choose new \
                targets for the copy. Do this only once each turn.";
    let audit = super::tests::audit("Enchantment", text);
    assert!(
        audit
            .iter()
            .flat_map(|ability| &ability.refusals)
            .any(|refusal| format!("{refusal:?}").contains("nested decision")),
        "{text}"
    );
}

/// Another effect beside a copy still has no engine path.
#[test]
fn a_copy_refuses_another_effect() {
    refused(
        "Creature — Human",
        "Whenever you cast an instant or sorcery spell, draw a card, then copy that spell. You may choose new targets for the copy.",
    );
}

/// Rule 608.2h: the controller of a creature that gained an ability is read
/// after the effect, so the pause after it keeps that player.
#[test]
fn a_controller_is_read_after_a_grant() {
    admitted(
        "Artifact",
        "{T}: Until end of turn, target creature gains \"Whenever this creature is dealt damage, you draw that many cards and lose that much life.\" That creature's controller may have this artifact deal 1 damage to it. Activate only as a sorcery.",
    );
}

/// Rules 603.4 and 603.2c: a creature's hit on a player keeps its dealer for
/// the condition that names it.
#[test]
fn a_condition_reads_the_dealer_of_a_hit() {
    admitted(
        "Creature — Human",
        "Whenever a creature you control deals combat damage to a player, if that creature entered this turn, draw a card.",
    );
}

/// Rule 603.7: a granted trigger and the delayed ability that it schedules are
/// a linked group, also when a resolution grants them.
#[test]
fn a_resolution_grants_a_trigger_with_a_delayed_ability() {
    admitted(
        "Creature — Basilisk",
        "{1}{G}: Until end of turn, target creature gains \"Whenever this creature deals combat damage to a creature, destroy that creature at end of combat.\"",
    );
}
