//! Facts about the past that a trigger or a reader takes, and their near
//! misses.
use super::CompilePath;
use super::tests::probe_source;
use crate::gather::Gather as _;

/// The catalog of the card, or none when the card is refused.
fn compiled(type_line: &str, text: &str) -> Option<crate::DefinitionCatalog> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source(type_line, text), &rules);
    let card = result.ok()?;
    assert_eq!(path, CompilePath::Node, "{text}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Some(catalog)
}

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    super::tests::audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

fn lowers(type_line: &str, text: &str) {
    assert!(
        compiled(type_line, text).is_some(),
        "{text}: {:?}",
        refusals(type_line, text)
    );
}

fn refuses(type_line: &str, text: &str, gap: &str) {
    let found = refusals(type_line, text);
    assert!(
        found.iter().any(|refusal| refusal.contains(gap)),
        "{text}: {found:?}"
    );
    assert!(compiled(type_line, text).is_none(), "{text}");
}

#[test]
fn an_observed_event_tests_the_intervening_condition_of_its_ability() {
    for (type_line, text) in [
        (
            "Enchantment",
            "When you have 10 or less life, if this permanent is an enchantment, it becomes a 3/5 Soldier creature.",
        ),
        (
            "Creature — Human Hero",
            "Whenever you draw a card, if you control another Hero, Node Probe deals 1 damage to target opponent.",
        ),
        (
            "Creature — Elf Warrior",
            "Whenever this creature attacks or blocks, if you control another non-Human creature, this creature gets +1/+1 until end of turn.",
        ),
        (
            "Creature — Goblin Rogue",
            "When this creature is turned face up, if it's your turn, draw a card.",
        ),
        (
            "Creature — Elf",
            "Whenever this creature becomes blocked, if you control a Wall, it gets +1/+1 until end of turn.",
        ),
    ] {
        lowers(type_line, text);
    }
}

#[test]
fn a_block_event_cannot_read_the_blocks_that_are_not_recorded() {
    refuses(
        "Creature — Wall",
        "Whenever this creature blocks, if you control another blocking creature, this creature gets +1/+1 until end of turn.",
        "block state",
    );
}

#[test]
fn an_attack_condition_reads_the_defending_player() {
    lowers(
        "Artifact — Vehicle",
        "Whenever this Vehicle attacks, if defending player controls more lands than you, draw a card.",
    );
}

#[test]
fn a_zone_condition_on_the_source_is_a_count_of_that_zone() {
    lowers(
        "Creature — Vampire",
        "Whenever you surveil, if this card is in your graveyard, you may pay 3 life. If you do, return this card to your hand.",
    );
}

#[test]
fn a_resolution_reads_the_zone_of_its_source_and_names_a_zone_it_cannot_count() {
    lowers(
        "Creature — Giant",
        "{1}{G}, {T}: If this creature is on the battlefield, you gain 3 life.",
    );
    lowers(
        "Creature — Yeti",
        "When this creature enters, if Node Probe is on the battlefield, draw a card.",
    );
    lowers(
        "Creature — Giant",
        "At the beginning of your upkeep, if Node Probe is in the command zone, you gain 2 life.",
    );
    // A card in the command zone does not wait for a gain of life.
    refuses(
        "Creature — Giant",
        "Whenever you gain life, if Node Probe is in the command zone, draw a card.",
        "zone",
    );
}

#[test]
fn one_turn_limit_covers_every_event_of_its_trigger() {
    lowers(
        "Enchantment",
        "Whenever you scry or surveil, you gain 1 life. This ability triggers only once each turn.",
    );
    lowers(
        "Creature — Bird",
        "Whenever this creature enters and whenever you gain life, draw a card. This ability triggers only once each turn.",
    );
}

#[test]
fn an_activation_observer_names_the_permanents_whose_abilities_it_counts() {
    for text in [
        "Whenever an opponent activates an ability of a creature or land that isn't a mana ability, you may draw a card.",
        "Whenever you activate an ability of a Sarkhan planeswalker, Node Probe deals 1 damage to any target.",
        "Whenever an opponent activates an ability of a permanent that isn't a mana ability, you gain 1 life.",
    ] {
        lowers("Creature — Beast", text);
    }
    lowers(
        "Creature — Beast",
        "Whenever you activate a loyalty ability of a Chandra planeswalker, Node Probe deals 1 damage to each opponent.",
    );
}

#[test]
fn a_mana_ability_tests_the_object_that_its_cost_changed() {
    lowers(
        "Land",
        "{T}, Remove a mining counter from this land: Add one mana of any color.",
    );
    // The engine runs the program of a mana ability before it pays the cost,
    // so the test would see the counter that the cost removes (rule 608.2c).
    // Rule 605.3b: the test follows the mana, on the counters that the cost
    // left.
    lowers(
        "Land",
        "{T}, Remove a mining counter from this land: Add one mana of any color. If there are no mining counters on this land, sacrifice it.",
    );
}

#[test]
fn a_draw_or_a_discard_does_not_hide_a_cast_from_a_later_read() {
    lowers(
        "Instant",
        "Draw two cards, then discard a card. If you've cast a creature spell this turn, you gain 3 life.",
    );
    // The count of the moves of a turn includes those of this resolution.
    lowers(
        "Sorcery",
        "Destroy all artifacts, then Node Probe deals damage to each creature equal to the number of artifacts that were put into graveyards from the battlefield this turn.",
    );
}

#[test]
fn a_departed_creature_reads_the_damage_that_it_was_dealt() {
    lowers(
        "Creature — Rat",
        "When this creature dies, create X 1/1 black Rat creature tokens, where X is the amount of damage dealt to it this turn.",
    );
}

#[test]
fn a_use_limit_counts_each_turn_or_the_life_of_the_object() {
    for text in [
        "Whenever you gain life, draw a card. This ability triggers only once each turn.",
        "Whenever a source you control deals damage to you, draw a card. This ability triggers only once each turn.",
        "Whenever one or more cards are put into exile, put a +1/+1 counter on this creature. This ability triggers only once each turn.",
        "Whenever this creature attacks, draw a card. This ability triggers only once each turn.",
        "Whenever you gain life, if you control an artifact, draw a card. This ability triggers only once each turn.",
        "Creatures you control have \"Whenever this creature becomes the target of a spell or ability, draw a card. This ability triggers only twice each turn.\"",
        "Whenever you gain life, draw a card. This ability triggers only once.",
    ] {
        lowers("Creature — Beast", text);
    }
}

#[test]
fn a_later_part_reads_what_one_damage_instruction_dealt() {
    for text in [
        "Node Probe deals 4 damage to target attacking or blocking creature. You gain life equal to the excess damage dealt this way.",
        "Node Probe deals 3 damage to any target. If a creature is dealt damage this way, it gets +5/+0 until end of turn.",
        "Node Probe deals 3 damage to target creature. If a Werewolf is dealt damage this way, destroy it.",
        // A group of damage proposals returns no result, and the running
        // total holds what it damaged.
        "Node Probe deals 1 damage to each creature target player controls. Each creature dealt damage this way attacks this turn if able.",
    ] {
        lowers("Instant", text);
    }
}

#[test]
fn a_targeting_trigger_names_the_controller_of_the_spell_or_ability() {
    for text in [
        "Whenever this creature becomes the target of a spell or ability, this creature deals 3 damage to that spell or ability's controller.",
        "Whenever this creature becomes the target of a spell or ability, that spell or ability's controller sacrifices a land of their choice.",
        "Whenever this creature becomes the target of a spell or ability an opponent controls, that player loses 4 life.",
        "Whenever a Dragon you control becomes the target of a spell or ability an opponent controls, this creature deals 3 damage to that player.",
    ] {
        lowers("Creature — Dragon", text);
    }
    // The spell that targets the source is the object of the event.
    let text = "Whenever this creature becomes the target of a spell an opponent controls, \
                counter that spell unless its controller discards a card.";
    let catalog = compiled("Creature — Beast", text)
        .unwrap_or_else(|| panic!("{:?}", refusals("Creature — Beast", text)));
    let programs = format!("{:?}", catalog.programs);
    assert!(programs.contains("CounterStackObject"), "{programs}");
}

#[test]
fn a_stored_test_names_the_host_as_the_permanent_with_the_source() {
    for text in [
        "Enchant creature\nOther creatures you control get -1/-1.",
        "Enchant creature\nOther creatures get -1/-1.",
    ] {
        lowers("Enchantment — Aura", text);
    }
    lowers(
        "Enchantment Creature — Spirit",
        "Bestow {2}{B}{B}\nThis creature and enchanted creature each get +1/+1.",
    );
}

#[test]
fn the_starting_player_is_a_fact_of_the_game() {
    for text in [
        "Destroy target creature. If you weren't the starting player, you gain 3 life.",
        "If you weren't the starting player, this spell costs {1} less to cast.\nDestroy target creature.",
    ] {
        lowers("Instant", text);
    }
    lowers(
        "Land",
        "If you were the starting player, this land enters tapped.\n{T}: Add {C}.",
    );
}

#[test]
fn a_condition_names_one_of_two_printed_kickers() {
    lowers(
        "Creature — Metathran Wizard",
        "Kicker {W} and/or {2}{B}\nWhen this creature enters, if it was kicked with its {W} kicker, you gain 3 life.\nWhen this creature enters, if it was kicked with its {2}{B} kicker, destroy target nonblack creature. That creature can't be regenerated.",
    );
    refuses(
        "Creature — Wizard",
        "Kicker {W}\nWhen this creature enters, if it was kicked with its {W} kicker, you gain 3 life.",
        "kicker cost that a condition names",
    );
}

#[test]
fn a_condition_reads_what_was_paid_for_the_spell_of_a_permanent() {
    lowers(
        "Instant",
        "Target creature you control gets +3/+2 until end of turn. If that creature was cast for its warp cost, it also gains trample and haste until end of turn.",
    );
    lowers(
        "Creature — Human Shaman",
        "Spectacle {2}{B}{R}\nWhen this creature enters, discard a card, then draw a card. If this creature's spectacle cost was paid, instead discard your hand, then draw three cards.",
    );
}

#[test]
fn alternative_events_share_a_schedule_that_reads_no_event_input() {
    lowers(
        "Legendary Creature — Elder Giant Dog",
        "Whenever this creature enters or attacks, you may exile five cards from your graveyard. When you do, return target creature card from your graveyard to the battlefield.",
    );
    lowers(
        "Creature — Vampire Knight",
        "Whenever this creature blocks or becomes blocked by a creature with power 1 or less, destroy this creature at end of combat.",
    );
}

#[test]
fn a_condition_names_the_first_combat_phase_of_the_turn() {
    lowers(
        "Legendary Creature — Tiefling Barbarian",
        "Whenever you attack, if it's the first combat phase of the turn, untap all attacking creatures. They gain first strike until end of turn. After this phase, there is an additional combat phase.",
    );
}

#[test]
fn a_departed_creature_was_attacking_as_its_snapshot_shows() {
    lowers(
        "Legendary Creature — Demon Berserker",
        "Whenever an attacking creature dies, each opponent loses 1 life and you gain 1 life.",
    );
}

#[test]
fn a_draw_or_discard_adds_no_cast_to_a_later_count() {
    lowers(
        "Legendary Creature — Human Monk",
        "At the beginning of your end step, discard your hand, then draw cards equal to the number of spells you've cast this turn.",
    );
    // Inside a branch the count reads what the branch committed.
    lowers(
        "Legendary Creature — Human Monk",
        "At the beginning of your end step, you may discard your hand. If you do, draw cards equal to the number of spells you've cast this turn.",
    );
}

#[test]
fn an_attached_object_trigger_tests_the_turn() {
    lowers(
        "Artifact — Equipment",
        "Whenever equipped creature attacks, if it's the first combat phase of the turn, untap it.\nEquip {3}",
    );
}

#[test]
fn a_condition_reads_the_counters_put_and_loyalty_used_this_turn() {
    for text in [
        "At the beginning of each end step, if you put a counter on a creature this turn, investigate.",
        "At the beginning of each end step, if a +1/+1 counter was put on a permanent under your control this turn, put a +1/+1 counter on this creature.",
        "At the beginning of your end step, create a 1/1 green Insect creature token for each +1/+1 counter you've put on creatures under your control this turn.",
        "Whenever you attack, if you've activated a loyalty ability this turn, you draw a card.",
    ] {
        lowers("Creature — Human Druid", text);
    }
}

#[test]
fn a_card_target_reads_whose_graveyard_it_is_in() {
    for text in [
        "Exile target card from an opponent's graveyard.",
        "Return target creature card from an opponent's graveyard to the battlefield under your control.",
    ] {
        lowers("Sorcery", text);
    }
}

#[test]
fn a_permanent_keeps_the_alternative_cost_that_was_paid_for_it() {
    for text in [
        "When this creature enters, choose target creature an opponent controls. Exile that creature until this creature leaves the battlefield. If this creature's sneak cost was paid, instead exile the chosen creature.",
        "When this creature enters, if his sneak cost was paid, creatures you control get +2/+0 until end of turn.",
        "Whenever this creature deals combat damage to a player, return target creature card from your graveyard to your hand. If her sneak cost was paid this turn, instead return that card to the battlefield.",
    ] {
        lowers("Creature — Ninja", text);
    }
}

#[test]
fn another_card_after_a_death_is_not_the_card_that_died() {
    for text in [
        "When this creature dies, return another target creature card from your graveyard to your hand.",
        "When this creature dies, you may pay {2}. If you do, return another target creature card from your graveyard to your hand.",
    ] {
        lowers("Creature — Zombie", text);
    }
}

#[test]
fn any_damage_of_the_source_can_trigger_an_effect_that_reads_no_hit() {
    for text in [
        "Whenever this creature deals damage, you gain 3 life.",
        "Whenever this creature deals damage, tap target creature.",
    ] {
        lowers("Creature — Angel", text);
    }
}

#[test]
fn a_departed_permanent_keeps_that_it_was_modified() {
    lowers(
        "Creature — Spirit",
        "Whenever a modified creature you control dies, draw a card.",
    );
}

#[test]
fn a_targeting_trigger_counters_the_spell_or_ability_that_targets() {
    for text in [
        "Whenever this creature becomes the target of a spell or ability, counter that spell or ability.",
        "Whenever this creature becomes the target of a spell or ability an opponent controls, counter that spell or ability unless its controller pays {2}.",
    ] {
        lowers("Creature — Spirit", text);
    }
}

#[test]
fn a_counted_bonus_reaches_the_source_and_its_host() {
    lowers(
        "Enchantment Creature — Horror",
        "Bestow {2}{B}{B}\nThis creature and enchanted creature each get +X/+X, where X is the number of creature cards in all graveyards.",
    );
}

#[test]
fn a_consequence_happens_unless_a_card_is_exiled_from_the_graveyard() {
    lowers(
        "Creature — Zombie Giant",
        "Whenever this creature attacks or blocks, sacrifice it unless you exile a card from your graveyard.",
    );
}

#[test]
fn a_paid_card_can_return_to_the_hand_or_the_bottom_of_the_library() {
    lowers(
        "Creature — Wurm",
        "When this creature enters, sacrifice it unless you return a basic land card from your graveyard to your hand.",
    );
    lowers(
        "Creature — Frog Beast",
        "At the beginning of your upkeep, sacrifice this creature unless you put a card from your graveyard on the bottom of your library.",
    );
}

#[test]
fn an_intervening_condition_of_an_attached_attack_reads_the_attacker() {
    lowers(
        "Enchantment — Aura",
        "Enchant creature\nWhenever enchanted creature attacks, if its power is 2 or less, it can't be blocked this turn.",
    );
}
