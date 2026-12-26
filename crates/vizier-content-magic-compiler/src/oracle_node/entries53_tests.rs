//! Accepted readings and near misses of entry and damage replacements.
use super::{CompilePath, tests::probe_source};

fn compiles(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, text);
    let (path, result) = grammar.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|refusal| format!("{refusal:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

#[test]
fn a_filter_reads_base_power_and_toughness() {
    for text in [
        "Whenever another creature you control with base power 1 enters, it gains \
         haste until end of turn.",
        "When this creature enters, draw a card for each creature you control with \
         base power and toughness 2/2.",
    ] {
        compiles("Creature — Otter", text).unwrap();
    }
    // A selector of a static ability reads inside the layers, where no base
    // number is kept.
    let anthem = "Creatures you control with base power 1 get +1/+1.";
    assert!(compiles("Enchantment", anthem).is_err());
}

/// A recorded move keeps no base numbers (rule 208.4b), so a count of the
/// turn's events refuses them.
#[test]
fn a_history_count_refuses_base_power() {
    let count = |creatures: &str| {
        compiles(
            "Sorcery",
            &format!("Draw a card for each {creatures} that died this turn."),
        )
    };
    count("creature with power 1").unwrap();
    let refusal = count("creature with base power 1").unwrap_err();
    assert!(
        refusal.contains("characteristic that a move does not record"),
        "{refusal}"
    );
}

/// Described sources can keep the color or the player that their predicate
/// reads (rule 608.2h). Described recipients cannot.
#[test]
fn a_damage_effect_keeps_the_value_that_its_sources_read() {
    for text in [
        "Prevent all damage that sources of the color of your choice would deal this turn.",
        "Prevent all combat damage that would be dealt this turn by creatures target \
         opponent controls.",
    ] {
        compiles("Instant", text).unwrap();
    }
    let recipients = "Prevent all damage that would be dealt this turn to creatures target \
                      opponent controls.";
    assert!(compiles("Instant", recipients).is_err());
}

/// The body of a prevention on a chosen source reads the color of that source
/// (rule 615.5). A reflexive trigger there tests that color as the damage is
/// prevented and reads that source's controller (rule 603.12). A static
/// prevention creates one too, which can ask for a target.
#[test]
fn a_rider_reads_the_color_of_the_prevented_source() {
    for text in [
        "The next time a source of your choice would deal damage to any target this turn, \
         prevent that damage. If damage from a red source is prevented this way, Node Probe deals \
         that much damage to the source's controller.",
        "The next time a source of your choice would deal damage to you and/or creatures you \
         control this turn, prevent that damage. If damage from a black source is prevented \
         this way, you gain that much life.",
    ] {
        compiles("Instant", text).unwrap();
    }
    let reflexive = "Prevent all damage that would be dealt to you this turn by a source of \
                     your choice. Whenever damage from a black or red source is prevented this \
                     way this turn, you gain that much life.";
    compiles("Instant", reflexive).unwrap();
    let back = "The next time a source of your choice would deal damage to you this turn, \
                prevent that damage. When damage is prevented this way, Node Probe deals that \
                much damage to that source's controller and you draw that many cards.";
    compiles("Instant", back).unwrap();
    let of_a_creature = "If damage would be dealt to this creature, prevent that damage. When \
                         damage is prevented this way, this creature deals that much damage to \
                         any other target.";
    compiles("Creature \u{2014} Horror", of_a_creature).unwrap();
}

/// An operation that asks nothing runs before the permanent enters (rule
/// 614.12). One that needs a choice stays refused.
#[test]
fn an_entry_runs_an_operation_that_asks_nothing() {
    for (type_line, text) in [
        (
            "Enchantment",
            "As this enchantment enters, discard your hand.",
        ),
        (
            "Enchantment",
            "As this enchantment enters, sacrifice all lands you control.",
        ),
        (
            "Creature — Illusion",
            "As this creature enters, turn all other nontoken creatures face down.",
        ),
    ] {
        compiles(type_line, text).unwrap();
    }
    for (type_line, text) in [
        ("Enchantment", "As this enchantment enters, discard a card."),
        (
            "Enchantment",
            "As this enchantment enters, sacrifice a land you control.",
        ),
    ] {
        assert!(compiles(type_line, text).is_err(), "{text}");
    }
}

/// A permanent's own rule that regenerates it (rule 701.19c). Another object's
/// destruction stays refused.
#[test]
fn a_static_rule_regenerates_its_source() {
    compiles(
        "Creature — Troll",
        "If this creature would be destroyed, regenerate it.",
    )
    .unwrap();
    let other = "If enchanted creature would be destroyed, regenerate it.";
    assert!(compiles("Enchantment — Aura", other).is_err());
}

/// A factor or an added number of milled cards (rule 701.17a). A draw in
/// place of a scry stays refused.
#[test]
fn a_rule_changes_the_number_of_milled_cards() {
    for text in [
        "If an opponent would mill one or more cards, they mill twice that \
         many cards instead.",
        "If an opponent would mill one or more cards, they mill that many \
         cards plus four instead.",
    ] {
        compiles("Artifact", text).unwrap();
    }
    let other = "If you would scry a number of cards, draw that many cards \
                 instead.";
    assert!(compiles("Artifact", other).is_err());
}

/// The number that an entry operation gives counts the counters of the entry
/// (rules 614.1c and 614.12). A removal from some permanents, a fixed number
/// of dice and another kind of counter stay refused.
#[test]
fn an_entry_counts_the_number_of_its_operation() {
    let thief = |from: &str, counter: &str| {
        format!(
            "As this creature enters, remove all counters from all {from}. This \
             creature enters with a {counter} counter on it for each counter \
             removed this way."
        )
    };
    let hydra = |dice: &str| {
        format!(
            "As this creature enters, roll {dice} d6. It enters with a number of \
             +1/+1 counters on it equal to the total of those results."
        )
    };
    for text in [thief("permanents", "+1/+1"), hydra("X")] {
        compiles("Creature — Vampire", &text).unwrap();
    }
    for text in [
        thief("creatures", "+1/+1"),
        thief("permanents", "charge"),
        hydra("two"),
    ] {
        assert!(compiles("Creature — Vampire", &text).is_err(), "{text}");
    }
}

/// The instruction that takes something and the part that reads it are read
/// each by itself (rules 614.1c and 607.2a).
#[test]
fn an_entry_reads_what_it_took() {
    let forests = |kind: &str| {
        format!(
            "As this creature enters, sacrifice any number of untapped {kind}.\n\
             Node Probe's power and toughness are each equal to the number of \
             {kind} sacrificed as it entered."
        )
    };
    let total = "As this creature enters, sacrifice any number of creatures. This \
                 creature's power becomes the total power of those creatures and \
                 its toughness becomes their total toughness.";
    let exiled = "As this creature enters, exile up to X creature cards from your \
                  graveyard. It enters with three +1/+1 counters on it for each \
                  creature card exiled this way.";
    for text in [forests("Forests"), total.to_owned(), exiled.to_owned()] {
        compiles("Creature — Elemental", &text).unwrap();
    }
    let lands = exiled.replace("creature card", "land card");
    for text in [forests("Islands"), lands] {
        assert!(compiles("Creature — Elemental", &text).is_err(), "{text}");
    }
}

/// Each player or each opponent skips extra turns; a rule about the extra
/// turns of the controller alone has no program.
#[test]
fn a_rule_skips_the_extra_turns_of_the_named_players() {
    for players in ["a player", "an opponent"] {
        let text =
            format!("If {players} would begin an extra turn, that player skips that turn instead.");
        assert!(compiles("Enchantment", &text).is_ok(), "{players}");
    }
    let yours = "If you would begin an extra turn, skip that turn instead.";
    assert!(compiles("Enchantment", yours).is_err());
}

/// An effect rolls the planar die and a trigger observes the roll or a blank
/// roll; a replacement of the roll has no program.
#[test]
fn the_planar_die_is_rolled_and_observed() {
    for text in [
        "{T}: Roll the planar die.",
        "Whenever you roll the planar die, draw a card.",
        "Whenever you roll a blank on the planar die, draw a card.",
    ] {
        compiles("Artifact", text).unwrap();
    }
    let replaced = "If you would roll one or more planar dice, instead roll that \
                    many planar dice plus one and ignore one.";
    assert!(compiles("Artifact", replaced).is_err());
}

/// The offer to destroy one target can be taken only while that permanent can
/// be destroyed; up to two targets have no such test.
#[test]
fn a_payment_destroys_one_target() {
    let one = "When this creature enters, you may destroy target artifact. If \
               you do, draw a card.";
    compiles("Creature — Elemental", one).unwrap();
    let two = one.replace("target artifact", "up to two target artifacts");
    assert!(compiles("Creature — Elemental", &two).is_err());
}

/// A Vehicle card is no Aura, so a payment can put it from the hand; a card of
/// any type can be an Aura, which needs a host.
#[test]
fn a_payment_puts_a_vehicle_from_hand() {
    let vehicle = "{T}: You may put a creature or Vehicle card from your hand \
                   onto the battlefield. If you put an artifact onto the \
                   battlefield this way, put two +1/+1 counters on it.";
    compiles("Creature — Elemental", vehicle).unwrap();
    let permanent = vehicle.replace("creature or Vehicle card", "permanent card");
    assert!(compiles("Creature — Elemental", &permanent).is_err());
}

/// The targets of a group move as one payment; a later instruction counts the
/// cards that left.
#[test]
fn a_payment_moves_a_group_of_targets() {
    compiles(
        "Creature — Badger",
        "Whenever this creature attacks and isn't blocked, you may exile up to \
         two target creature cards from defending player's graveyard. If you \
         do, you gain 1 life for each card exiled this way and this creature \
         assigns no combat damage this turn.",
    )
    .unwrap();
}

/// A player who is not the controller can pay with a card of their own hand,
/// because the number of cards there is public.
#[test]
fn another_player_pays_with_a_card_from_hand() {
    compiles(
        "Creature — Specter",
        "{T}: Target player discards a card unless they put a card from their \
         hand on top of their library. If that player discards a card this \
         way, this creature deals 1 damage to each creature and each player.",
    )
    .unwrap();
}

/// The offer to attach an Equipment can be taken while the source is one.
#[test]
fn a_payment_attaches_its_source() {
    compiles(
        "Artifact — Equipment",
        "When this Equipment enters, you may attach it to target creature you \
         control. If you do, draw a card.\nEquip {2}",
    )
    .unwrap();
}

/// Only a draw rule that leaves out the first draw of a draw step reads the
/// record of the first draw of a turn.
#[test]
fn a_rule_watches_the_first_draw_of_a_turn() {
    let first = "Reach\nYou have no maximum hand size.\nThe first time you would \
                 draw a card each turn except the first card you draw during each \
                 of your draw steps, you draw four cards instead.";
    compiles("Legendary Creature — Human Scientist Hero", first).unwrap();
    let every = first.replace(
        " except the first card you draw during each of your draw steps",
        "",
    );
    assert!(compiles("Legendary Creature — Human Scientist Hero", &every).is_err());
}

/// A graveyard card is asked for a granted dredge as its owner would draw.
#[test]
fn graveyard_cards_are_granted_dredge() {
    compiles(
        "Legendary Creature — Plant",
        "Land cards in your graveyard have dredge 2. (You may return a land card \
         from your graveyard to your hand and mill two cards instead of drawing \
         a card.)",
    )
    .unwrap();
}

/// A permanent gives another one that enters added types, with or without
/// counters. Other characteristics of such a rule are not read.
#[test]
fn an_entering_permanent_becomes_something_in_addition() {
    compiles(
        "Creature — Elf Wizard",
        "Each other creature you control enters with a number of additional \
         +1/+1 counters on it equal to this creature's power and as a Mutant in \
         addition to its other types.",
    )
    .unwrap();
    compiles(
        "Creature — Dinosaur",
        "As a historic permanent you control enters, it becomes a 7/7 Dinosaur \
         creature in addition to its other types.",
    )
    .unwrap();
}

/// A permanent multiplies the life that opponents lose in its controller's
/// turn.
#[test]
fn a_loss_of_life_is_doubled() {
    compiles(
        "Creature — Vampire",
        "Flying\nIf an opponent would lose life during your turn, they lose \
         twice that much life instead. (Damage causes loss of life.)",
    )
    .unwrap();
}

/// A gain that a player's own spell or ability causes is lost instead. A
/// rule that only stops such a gain is not run.
#[test]
fn an_own_effect_gain_is_lost_instead() {
    compiles(
        "Enchantment",
        "If a spell or ability would cause its controller to gain life, that \
         player loses that much life instead.",
    )
    .unwrap();
}

/// A spell sets the amount of each damage for the turn.
#[test]
fn each_damage_of_the_turn_becomes_two() {
    compiles(
        "Instant",
        "If any source would deal 1 or more damage to a permanent or player this \
         turn, it deals 2 damage to that permanent or player instead.\nDraw a card.",
    )
    .unwrap();
}

/// A shield of one damage for each creature and each player.
#[test]
fn each_creature_and_player_gets_a_shield() {
    compiles(
        "Creature — Fox Cleric",
        "{T}: Prevent the next 1 damage that would be dealt to each creature and \
         each player this turn.",
    )
    .unwrap();
}

/// An Aura can leave the hand only onto a permanent that the effect names.
#[test]
fn an_aura_payment_names_its_host() {
    let ability = |entry: &str| {
        compiles(
            "Creature — Elemental Spirit",
            &format!(
                "{{X}}{{W/B}}{{W/B}}: Return this card from your graveyard to the \
                 battlefield. You may put an Aura card with mana value X or less from \
                 your hand onto the battlefield{entry}. If you don't, exile this \
                 creature."
            ),
        )
    };
    ability(" attached to it").unwrap();
    // A free choice of a host is not asked for.
    assert!(ability("").is_err());
}

/// A granted prevention of all damage to the holder is read from the holder.
#[test]
fn a_granted_self_prevention_is_read() {
    let equipment = |prevented: &str| {
        compiles(
            "Legendary Artifact — Equipment",
            &format!("Equipped creature has \"Prevent all {prevented}.\"\nEquip {{W}}{{W}}"),
        )
    };
    equipment("damage that would be dealt to this creature").unwrap();
    assert!(equipment("combat damage that would be dealt to you").is_err());
}

/// A granted look at the library top is read from the holder.
#[test]
fn a_granted_top_card_look_is_read() {
    compiles(
        "Artifact — Equipment",
        "Equipped creature has \"You may look at the top card of your library any time\" \
         and \"Whenever this creature attacks, it explores.\" (Reveal the top card of \
         your library. Put that card into your hand if it's a land. Otherwise, put a +1/+1 \
         counter on that creature, then put the card back or put it into your graveyard.)\n\
         Equip {2}",
    )
    .unwrap();
}

/// A granted trigger of two events, one of them a draw ordinal, is read.
#[test]
fn a_granted_trigger_on_the_third_draw_is_read() {
    compiles(
        "Artifact — Equipment",
        "Equipped creature is a Wizard in addition to its other types and has \"Whenever \
         you cast a noncreature spell and whenever you draw your third card each turn, put \
         a +1/+1 counter on this creature.\"\n\
         Equip {2}",
    )
    .unwrap();
}

/// Counters and a reflexive trigger of an escaped entry.
#[test]
fn an_escape_with_a_reflexive_trigger_is_read() {
    compiles(
        "Creature — Gorgon",
        "Escape—{5}{B}, Exile three other cards from your graveyard.\n\
         This creature escapes with two +1/+1 counters on it. When it enters this way, \
         each opponent sacrifices a non-Gorgon creature of their choice.",
    )
    .unwrap();
}

/// The kinds of counters on the source are read at each entry.
#[test]
fn counters_of_each_kind_on_the_source_are_read() {
    let text = "For each kind of counter on Node Probe, each other Dinosaur you control \
                enters with a counter of that kind on it.";
    compiles("Creature — Dinosaur", text).unwrap();
}

/// A cancellation that destroys the one damaged creature.
#[test]
fn a_next_damage_that_destroys_instead_is_read() {
    let text = "{B}, Sacrifice this creature: The next time damage would be dealt to \
                target creature this turn, destroy that creature instead.";
    compiles("Creature — Goblin Berserker", text).unwrap();
}

/// A cancelled life gain of a player that a damage spell names, for the turn.
#[test]
fn a_life_gain_that_becomes_nothing_this_turn_is_read() {
    let text = "Node Probe deals 4 damage to target player or planeswalker. The damage \
                can't be prevented. If that player or that planeswalker's controller \
                would gain life this turn, that player gains no life instead.";
    compiles("Sorcery", text).unwrap();
}

/// "That many cards plus one" is read. A scry of another player is not.
#[test]
fn an_added_scry_card_is_read() {
    let text = "If you would scry a number of cards, scry that many cards plus one instead.";
    compiles("Creature — Merfolk Cleric", text).unwrap();
}

/// The two halves of one rule about creatures that reach a graveyard.
#[test]
fn a_dying_creature_or_a_card_from_elsewhere_is_exiled() {
    let text = "If a nontoken creature an opponent owns would die or a creature card not on \
                the battlefield would be put into an opponent's graveyard, exile that card \
                instead.";
    compiles("Legendary Creature — Orc Soldier", text).unwrap();
}

/// The two rules of the planar die that a phenomenon states for a time.
#[test]
fn a_phenomenon_changes_the_planar_die() {
    let walk = "When you encounter Node Probe, until your next turn, if a player would \
                planeswalk as a result of rolling the planar die, chaos ensues instead. \
                (Then planeswalk away from this phenomenon.)";
    compiles("Phenomenon", walk).unwrap();
    let blank = "When you encounter Node Probe, each blank roll of the planar die is a \
                 {CHAOS} roll until a player planeswalks away from a plane. (Then \
                 planeswalk away from this phenomenon.)";
    compiles("Phenomenon", blank).unwrap();
    let other = "When you encounter Node Probe, until end of turn, if a player would \
                 planeswalk as a result of rolling the planar die, chaos ensues instead.";
    compiles("Phenomenon", other).unwrap_err();
}
