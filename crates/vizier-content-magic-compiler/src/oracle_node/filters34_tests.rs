//! Object rules read over one shared predicate, on printed text.
use crate::gather::Gather as _;
use crate::oracle_node::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

/// Rule 605.1a: a land with a nonmana activated ability is one test.
#[test]
fn a_nonmana_ability_test_of_two_members_is_read() {
    assert_eq!(
        refusals(
            "Artifact",
            "Each land with an activated ability that isn't a mana ability doesn't untap during its controller's untap step.",
        ),
        Vec::<String>::new(),
    );
}

/// Rule 613.1f: the rule that bans a keyword holds the loss beside it.
#[test]
fn a_banned_keyword_holds_its_loss() {
    for (type_line, text) in [
        (
            "Enchantment Creature — Human Wizard",
            "Creatures you control have flying.\nCreatures your opponents control lose flying and can't have or gain flying.",
        ),
        ("Creature — Construct", "This creature can't be equipped."),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

/// Rules 614.1c and 614.12: an entry rule adds counters to the permanents
/// that it describes, a fixed or a computed number. A number that reads the
/// entering permanent stays refused.
#[test]
fn an_entry_rule_adds_counters_to_described_permanents() {
    for text in [
        "Each other creature you control enters with an additional +1/+1 counter on it.",
        "Each other non-Human creature you control enters with an additional +1/+1 counter on it.",
        "Each other creature you control enters with a number of additional +1/+1 counters on it equal to this creature's toughness.",
        "Each other creature you control enters with an additional +1/+1 counter on it for each opponent who lost life this turn.",
        "Each other Angel you control enters with an additional +1/+1 counter on it for each Angel you already control.",
    ] {
        assert_eq!(
            refusals("Creature — Elf", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
    let entering = "Other creatures you control enter with an additional +1/+1 counter on them for each mana from a Treasure spent to cast them.";
    assert!(!refusals("Creature — Elf", entering).is_empty());
}

/// Rule 603.2: a cast trigger reads a bound from its source.
#[test]
fn a_cast_trigger_reads_a_counted_bound() {
    let text = "Whenever a player casts a spell with mana value equal to the number of charge counters on this artifact, counter that spell.";
    assert_eq!(refusals("Artifact", text), Vec::<String>::new());
}

/// Rule 201.2: a trigger's subject can state a name.
#[test]
fn a_trigger_subject_names_a_card() {
    let text = "Whenever another creature you control named Node Probe enters, draw a card.";
    assert_eq!(refusals("Creature — Elf", text), Vec::<String>::new());
}

/// Rule 201.5: a counter rule can compare its recipient with its source.
#[test]
fn a_counter_rule_reads_its_source() {
    for text in [
        "If one or more +1/+1 counters would be put on another creature you control, that many plus one +1/+1 counters are put on it instead.",
        "If one or more +1/+1 counters would be put on this creature, that many plus one +1/+1 counters are put on it instead.",
    ] {
        assert_eq!(
            refusals("Creature — Hydra", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
}

/// Rule 708.8: any permanent can be the one that turns face up.
#[test]
fn a_trigger_observes_every_permanent() {
    let text = "Whenever a permanent is turned face up, put a +1/+1 counter on this creature.";
    assert_eq!(refusals("Creature — Bird", text), Vec::<String>::new());
}

/// Rules 509.1 and 608.2i: the history keeps each block and crew payment with
/// what the two objects were.
#[test]
fn an_act_of_this_turn_tests_its_partner() {
    for (type_line, text) in [
        (
            "Instant",
            "Exile target creature that blocked or was blocked by a Zombie this turn.",
        ),
        (
            "Legendary Artifact — Vehicle",
            "Whenever this Vehicle attacks, if an Assassin crewed it this turn, draw a card.\nCrew 1",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
    // The record of an act keeps no keyword.
    assert!(
        !refusals(
            "Instant",
            "Exile target creature that blocked or was blocked by a creature with flying this turn.",
        )
        .is_empty()
    );
}

/// Rules 201.2a and 607.2a: a rule of a permanent compares a spell with the
/// cards on its own exile record, which it reads as the spell is cast.
#[test]
fn a_rule_compares_a_spell_with_the_exiled_card() {
    for (type_line, text) in [
        (
            "Enchantment",
            "Flash\nWhen this enchantment enters, exile target spell.\nYour opponents can't cast spells with the same name as the exiled card.\nWhen this enchantment leaves the battlefield, return the exiled card to its owner's hand.",
        ),
        (
            "Artifact",
            "Imprint — When this artifact enters, you may exile a nonland card from your hand.\nSpells you cast that share a card type with the exiled card cost {2} less to cast.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
    // A protection has no source input for the set.
    assert!(
        !refusals(
            "Creature — Golem",
            "Imprint — When this creature enters, you may exile target card from a graveyard.\nThis creature has protection from each of the exiled card's card types.",
        )
        .is_empty()
    );
}

/// Rules 205.2a and 608.2c: a pair of the discarded cards shares a card type
/// when one of them shares a type with another one.
#[test]
fn a_condition_finds_a_pair_that_shares_a_quality() {
    assert_eq!(
        refusals(
            "Creature — Giant",
            "When this creature enters, draw three cards, then discard two cards at random. If two cards that share a card type are discarded this way, put two +1/+1 counters on this creature.",
        ),
        Vec::<String>::new()
    );
}

/// Rules 702.177a and 702.193: an observer of an activation reads which
/// keyword ability was activated.
#[test]
fn an_observer_names_exhaust_and_power_up_abilities() {
    for text in [
        "Whenever you activate an exhaust ability, draw a card.",
        "Whenever you activate a power-up ability, draw a card.",
    ] {
        assert_eq!(
            refusals("Creature — Human", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
    // No record says that an ability is a boast ability.
    assert!(
        !refusals(
            "Creature — Human",
            "Whenever you activate a boast ability, draw a card."
        )
        .is_empty()
    );
}

/// Rules 201.5 and 509.1b: the blockers that a number of the holder
/// describes are tested with each pair.
#[test]
fn blockers_can_be_described_by_the_holders_power() {
    assert_eq!(
        refusals(
            "Creature — Human",
            "This creature can't be blocked by creatures with greater power."
        ),
        Vec::<String>::new()
    );
}

/// Rule 400.7d: "entered from your graveyard or you cast it from your
/// graveyard" is one fact of the entry.
#[test]
fn an_arrival_from_a_graveyard_counts_both_ways_in() {
    let text = "When this creature enters, if it entered from your graveyard or you cast it from your graveyard, exile it. If you do, create a 5/5 black Demon creature token with flying.";
    assert_eq!(
        refusals("Creature — Human Cleric", text),
        Vec::<String>::new()
    );
}

/// Rule 601.3e: an offer during a resolution reads the subtype, the color and
/// the exact mana value of the face that is cast.
#[test]
fn an_offer_tests_the_face_that_is_cast() {
    for text in [
        "You may cast a Hero spell from your hand without paying its mana cost.",
        "You may cast a noncreature spell from your hand without paying its mana cost.",
        "You may cast a red instant spell from your hand without paying its mana cost.",
    ] {
        assert_eq!(refusals("Sorcery", text), Vec::<String>::new(), "{text}");
    }
    assert_eq!(
        refusals(
            "Sorcery",
            "Exile the top eight cards of your library. You may cast an Aura spell from among \
             them without paying its mana cost. Then put the rest on the bottom of your library \
             in a random order."
        ),
        Vec::<String>::new()
    );
}

/// Rules 120.3 and 608.2c: a condition about the tested object reads the
/// damage record, also a total of the damage that it dealt to one player.
#[test]
fn a_condition_about_one_object_reads_its_damage() {
    for text in [
        "This creature has hexproof as long as it hasn't dealt damage yet.",
        "When this creature dies, if 4 or more damage was dealt to it this turn, draw three cards.",
        "Whenever this creature deals damage to a player, if it has dealt 10 or more damage to that player this turn, they lose the game.",
    ] {
        assert_eq!(
            refusals("Creature — Spirit", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
}

/// Rules 509.3a and 509.3d: the other creature of a block pair is tested by
/// the shared predicate. A test of the block itself stays refused.
#[test]
fn a_block_trigger_describes_the_other_creature() {
    for text in [
        "Whenever this creature becomes blocked by an artifact creature, this creature gets +3/+3 until end of turn.",
        "Whenever this creature blocks a creature without flying, this creature gets +1/+0 until end of turn.",
    ] {
        assert_eq!(
            refusals("Creature — Wolf", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
    let blocking = "Whenever this creature blocks a blocked creature, draw a card.";
    assert!(!refusals("Creature — Wolf", blocking).is_empty());
}

/// Rule 702.14: plainswalk can be granted and set aside like the other walks
/// of basic land types.
#[test]
fn plainswalk_is_a_granted_keyword() {
    for text in [
        "White creatures have plainswalk.",
        "Creatures with plainswalk can be blocked as though they didn't have plainswalk.",
    ] {
        assert_eq!(
            refusals("Enchantment", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
}

/// Rule 208.3: only a creature has a power, so an aggregate of power over
/// permanents of a subtype is over the creatures among them.
#[test]
fn a_power_aggregate_reads_the_creatures_of_a_set() {
    let text = "When this creature enters, draw cards equal to the greatest power among Dinosaurs you control.";
    assert_eq!(refusals("Creature — Elf", text), Vec::<String>::new());
}

/// Rule 508.5a: an attacker that left combat keeps its defending player, so
/// the trigger can negate a count of their permanents and read their facts.
#[test]
fn an_attack_trigger_reads_its_defending_player() {
    for text in [
        "Whenever this creature attacks, if defending player controls no Walls, draw a card.",
        "Whenever this creature attacks, if defending player is poisoned, draw a card.",
    ] {
        assert_eq!(
            refusals("Creature — Elf", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
}

/// Rule 400.7d: the card that enters still holds the record of its cast, so
/// an entry condition can ask for its X and whether it escaped.
#[test]
fn an_entry_condition_reads_the_cast_of_the_entering_card() {
    for text in [
        "Node Probe enters with X +1/+1 counters on it. If X is 5 or more, it enters with an additional X +1/+1 counters on it.",
        "Node Probe enters with six +1/+1 counters on it. It escapes with twelve +1/+1 counters on it instead.",
    ] {
        assert_eq!(
            refusals("Creature — Elf", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
}

/// Rule 608.2h: an attack and a damage event ask what is attached to the
/// creature that acts.
#[test]
fn an_attack_trigger_asks_what_is_attached_to_the_attacker() {
    for text in [
        "Whenever one or more creatures that are enchanted by an Aura you control attack, draw a card.",
        "Whenever a creature you control with a legendary Equipment attached to it deals combat damage to a player, draw a card.",
    ] {
        assert_eq!(
            refusals("Creature — Elf", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
}

/// Rule 115.1: one target slot can hold several kinds of object, each with
/// its own predicate.
#[test]
fn one_target_holds_several_kinds_of_object() {
    for (type_line, text) in [
        (
            "Instant",
            "Choose one —\n• Destroy target artifact.\n• Remove two time counters from target permanent or suspended card.",
        ),
        (
            "Planeswalker",
            "−6: Choose target artifact card in a graveyard or artifact on the battlefield. Create three tokens that are copies of it.",
        ),
        (
            "Instant",
            "The owner of target spell, nonland permanent, or card in a graveyard puts it on their choice of the top or bottom of their library.",
        ),
        (
            "Sorcery",
            "Return target exiled card with flashback you own to your hand.",
        ),
        (
            "Instant",
            "Put target face-up exiled card into its owner's graveyard.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

/// Rule 406.3: a face-down card in exile has no characteristics. A target
/// in exile is read only when no such card can satisfy its predicate.
#[test]
fn an_exiled_target_needs_a_characteristic() {
    use super::targets::face_down_card_fails as fails;
    use vizier_rules::{ObjectPredicate as P, ObjectStateFact as S};
    let creature = P::CardTypes(crate::PermanentType::Creature.runtime_bit());
    assert!(fails(&creature));
    assert!(fails(&P::State(S::Suspended)));
    assert!(fails(&P::Not(Box::new(P::State(S::FaceDown)))));
    assert!(fails(&P::All(vec![P::OwnedBy(0), creature.clone()])));
    // Ownership alone also accepts a face-down card.
    assert!(!fails(&P::OwnedBy(0)));
    assert!(!fails(&P::All(Vec::new())));
    assert!(!fails(&P::Any(vec![creature.clone(), P::OwnedBy(0)])));
    assert!(!fails(&P::Not(Box::new(creature))));
}

/// Rules 115.1 and 603.3d: a player whom the text names chooses a target: the
/// player of the event, the controller of its object, the defending player or
/// an opponent.
#[test]
fn a_named_player_chooses_a_target() {
    for (type_line, text) in [
        (
            "Enchantment",
            "At the beginning of each player's upkeep, that player may put a +1/+1 counter on target creature of their choice.",
        ),
        (
            "Enchantment",
            "Whenever a creature enters, that creature's controller may have target creature of their choice get -3/-3 until end of turn.",
        ),
        (
            "Creature — Beast",
            "Whenever this creature attacks, put a +1/+1 counter on target creature of defending player's choice.",
        ),
        (
            "Creature — Zombie",
            "When this creature enters, return target creature card of an opponent's choice from your graveyard to your hand.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

/// Rule 601.2c: an opponent chooses one target of a spell. Two such targets
/// may name two opponents, which the one handover does not ask, and an
/// opponent in the filter is the chooser only for a creature they control.
#[test]
fn an_opponent_chooses_one_target_of_a_spell() {
    let text = "Gain control of target creature of an opponent's choice they control.";
    assert_eq!(refusals("Sorcery", text), Vec::<String>::new());
    for near in [
        "Destroy target creature of an opponent's choice you don't control and target land of an opponent's choice you don't control.",
        "Destroy target creature of an opponent's choice an opponent controls.",
    ] {
        assert!(!refusals("Sorcery", near).is_empty(), "{near}");
    }
}

/// Rule 601.2d: a number that the game counts as the spell or ability is
/// announced is divided among its targets.
#[test]
fn a_counted_number_is_divided_among_targets() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Node Probe deals X damage divided as you choose among any number of target creatures, where X is the number of creatures on the battlefield as you cast this spell.",
        ),
        (
            "Creature — Demon",
            "When Node Probe dies, it deals damage equal to its power divided as you choose among any number of targets.",
        ),
        (
            "Sorcery",
            "Distribute X +1/+1 counters among any number of target creatures you control, where X is the number of creature cards in your graveyard as you cast this spell.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

/// Rule 608.2h: the most objects of a set that have one name or type in
/// common is a number that a resolution and a condition read.
#[test]
fn the_largest_group_with_a_shared_value_is_a_number() {
    for (type_line, text) in [
        (
            "Creature — Giant",
            "When this creature enters, it deals X damage to any target, where X is the greatest number of creatures you control that have a creature type in common.",
        ),
        (
            "Artifact",
            "{2}, {T}: Draw a card. Activate only if you control three or more lands with the same name.",
        ),
        (
            "Sorcery",
            "This spell costs {2} less to cast if you control at least two creatures that share a creature type.\nDraw a card.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

/// Rule 700.2: where each mode must target a different player, a mode that
/// announces one player lowers.
#[test]
fn chosen_modes_target_different_players() {
    let text = "When this creature enters, choose one or both. Each mode must target a different player.\n• Target player draws two cards.\n• Target player loses 2 life.";
    assert_eq!(refusals("Creature — Spirit", text), Vec::<String>::new());
}

/// Rules 601.2c and 608.2b: "than they do" compares a target player with the
/// player of the event, who chooses the target.
#[test]
fn a_target_player_is_compared_with_the_player_of_the_event() {
    let text = "At the beginning of each player's upkeep, that player chooses target player who controls more lands than they do and is their opponent. The first player may draw a card.";
    assert_eq!(refusals("Enchantment", text), Vec::<String>::new());
    // A spell has no player of an event.
    let near = "Target player who controls more lands than that player draws a card.";
    assert!(!refusals("Sorcery", near).is_empty());
}

/// A perpetual change of the cards of one zone that the filter names. A set in
/// no named zone would need each zone and stays refused.
#[test]
fn a_perpetual_change_reads_the_zone_that_its_filter_names() {
    let near = "All creature cards you own perpetually get +1/+1.";
    assert!(!refusals("Sorcery", near).is_empty());
    let text = "Creature cards in your graveyard perpetually get +1/+1.";
    assert_eq!(refusals("Sorcery", text), Vec::<String>::new());
}

/// The one object that a cast spell targets is read from the spell (rule
/// 115.1).
#[test]
fn the_sole_target_of_a_cast_spell_is_read_from_the_spell() {
    let copies = "Whenever a player casts an instant or sorcery spell that targets only \
        this creature, that player copies that spell for each other creature they \
        control that the spell could target. Each copy targets a different one of \
        those creatures.";
    assert_eq!(refusals("Creature", copies), Vec::<String>::new());
    let control = "Whenever you cast a spell that targets only a single creature, gain \
        control of that creature until end of turn.";
    assert_eq!(refusals("Creature", control), Vec::<String>::new());
}
