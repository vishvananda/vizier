//! "That player" at the observers of attacks, damage to the controller and
//! taps for mana: the printed readings and the near misses that stay refused.
use super::CompilePath;
use crate::{
    TargetSpecPredicate, TriggerCapture, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let source = super::tests::probe_source(type_line, text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|error| format!("{error:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

fn admitted(type_line: &str, text: &str) -> crate::CompiledCard {
    let card = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card
}

fn captures(type_line: &str, text: &str) -> Vec<TriggerCapture> {
    admitted(type_line, text).abilities[0]
        .trigger_captures
        .clone()
        .unwrap_or_default()
}

/// Rules 508.1 and 603.2e: the attacking player of a declaration.
#[test]
fn a_declaration_names_its_attacking_player() {
    for text in [
        "Whenever an opponent attacks with two or more creatures, that player loses 1 life.",
        "Whenever an opponent attacks you and/or one or more planeswalkers you control, that player loses 1 life.",
        "Whenever a player attacks, that player loses 1 life.",
    ] {
        assert_eq!(
            captures("Enchantment", text),
            vec![TriggerCapture::AttackingPlayer],
            "{text}"
        );
    }
    // A body that names no player keeps none.
    assert_eq!(
        captures(
            "Enchantment",
            "Whenever an opponent attacks with two or more creatures, you gain 1 life.",
        ),
        Vec::new()
    );
    // "You attack" has no "that player", and a planeswalker is no player.
    for text in [
        "Whenever you attack, that player loses 1 life.",
        "Whenever one or more creatures you control attack a planeswalker, that player loses 1 life.",
    ] {
        assert!(compile("Enchantment", text).is_err(), "{text}");
    }
}

/// Rule 109.5: for damage to the controller, "that player" controls the source.
#[test]
fn damage_to_the_controller_names_the_controller_of_the_source() {
    let card = admitted(
        "Creature — Human",
        "Whenever a source an opponent controls deals damage to you, that player loses 1 life.",
    );
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    let TriggerSubject::MatchingDamage(watch) = trigger.subject else {
        panic!("{trigger:?}");
    };
    assert!(watch.names_dealer_controller(), "{watch:?}");
    assert!(vizier_content_magic::reads_event_values(
        &card.abilities[0].program
    ));
}

/// Rule 106.12a: the observer stores the player who tapped the permanent.
#[test]
fn a_tap_for_mana_by_another_player_names_that_player() {
    for (text, scope) in [
        (
            "Whenever a player taps an Island for mana, this enchantment deals 1 damage to that player.",
            TriggerControllerScope::Any,
        ),
        (
            "Whenever a player taps a nonbasic land for mana, this enchantment deals 1 damage to that player.",
            TriggerControllerScope::Any,
        ),
        (
            "Whenever an opponent taps a land for mana, this enchantment deals 1 damage to that player.",
            TriggerControllerScope::OpponentOfSourceController,
        ),
    ] {
        let card = admitted("Enchantment", text);
        let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, TriggerEventKind::AbilityActivated, "{text}");
        assert_eq!(trigger.controller_scope, scope, "{text}");
        assert!(
            matches!(
                trigger.object_filter,
                Some(
                    TargetSpecPredicate::PermanentSubtype(_)
                        | TargetSpecPredicate::PermanentTypes(_)
                        | TargetSpecPredicate::ObjectMatching { .. }
                )
            ),
            "{text}: {trigger:?}"
        );
    }
    // The program names the player, who receives the mana of the immediate
    // ability (rule 106.12a).
    let card = admitted(
        "Enchantment",
        "Whenever an opponent taps a land for mana, that player adds {G}.",
    );
    assert!(
        vizier_content_magic::event_parameter(
            &card.abilities[0].program,
            vizier_content_magic::EventRole::Player,
        )
        .is_some()
    );
}

/// Rule 603.2: a cast trigger reads its caster beside the spell. The engine
/// binds both by their event roles.
#[test]
fn a_cast_names_its_caster_beside_the_spell() {
    let card = admitted(
        "Enchantment",
        "Whenever a player casts a spell, that player gains X life, where X is the number of cards in all graveyards with the same name as that spell.",
    );
    let program = &card.abilities[0].program;
    for role in [
        vizier_content_magic::EventRole::Player,
        vizier_content_magic::EventRole::Object,
    ] {
        assert!(
            vizier_content_magic::event_parameter(program, role).is_some(),
            "{role:?}"
        );
    }
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, TriggerEventKind::SpellCast);
    assert_eq!(card.abilities[0].trigger_captures, None);
}

/// Rule 603.2: "during your turn" is part of a tap event, so the tap observer
/// tests it once, as the permanent becomes tapped.
#[test]
fn a_tap_event_tests_its_condition() {
    let card = admitted(
        "Creature — Elf",
        "Whenever this creature becomes tapped during your turn, you gain 1 life.",
    );
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, TriggerEventKind::PermanentTapped);
    assert!(
        matches!(
            trigger.observation_condition,
            Some(crate::TriggerObservationCondition::AtEvent { .. })
        ),
        "{trigger:?}"
    );
}

/// Rules 104.3 and 724.1: the acts that a participation record and a monarch
/// record complete, and the enchanted player of a player Aura.
#[test]
fn a_new_monarch_and_a_lost_game_are_acts_of_a_player() {
    for (text, action, scope) in [
        (
            "Whenever you become the monarch, you gain 1 life.",
            crate::PlayerAction::BecomeMonarch,
            TriggerControllerScope::SourceController,
        ),
        (
            "Whenever a player loses the game, you gain 1 life.",
            crate::PlayerAction::LoseGame,
            TriggerControllerScope::Any,
        ),
    ] {
        let card = admitted("Enchantment", text);
        let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, TriggerEventKind::PlayerAction(action));
        assert_eq!(trigger.controller_scope, scope, "{text}");
    }
    let curse = admitted(
        "Enchantment — Aura Curse",
        "Enchant player\nWhen enchanted player loses the game, you draw a card.",
    );
    assert!(
        curse.abilities.iter().any(|ability| {
            ability.spec.trigger.as_ref().is_some_and(|trigger| {
                trigger.controller_scope == TriggerControllerScope::AttachedController
            })
        }),
        "{curse:?}"
    );
}

/// Rule 603.2: "when the Nth counter is put" is the placement that brings the
/// source to that total.
#[test]
fn the_nth_counter_of_the_source_is_one_placement() {
    for (text, total) in [
        (
            "When the third plan counter is put on this enchantment, sacrifice it and create three 2/2 colorless Robot Villain artifact creature tokens.",
            3,
        ),
        (
            "When the twelfth hour counter is put on this artifact, draw a card.",
            12,
        ),
    ] {
        let type_line = if total == 3 {
            "Enchantment \u{2014} Plan"
        } else {
            "Artifact"
        };
        let card = admitted(type_line, text);
        let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
        assert!(matches!(trigger.event, TriggerEventKind::CountersPlaced(_)));
        assert_eq!(trigger.subject, TriggerSubject::Source);
        assert!(
            matches!(
                trigger.observation_condition,
                Some(crate::TriggerObservationCondition::CounterTotalReaches(found))
                    if found == total
            ),
            "{trigger:?}"
        );
    }
}

/// Rules 603.6c, 603.10a and 700.4: a zone change that excludes one zone is
/// one observer with that exclusion, for one permanent and for a group.
#[test]
fn a_zone_change_can_exclude_one_zone() {
    for text in [
        "Whenever another creature you control leaves the battlefield without dying, you gain 1 life.",
        "Whenever one or more other creatures you control leave the battlefield without dying, draw a card.",
    ] {
        let card = admitted("Creature — Human", text);
        let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, TriggerEventKind::ZoneChange, "{text}");
        assert_eq!(
            trigger.observation_condition,
            Some(crate::TriggerObservationCondition::LeavesWithoutDying),
            "{text}"
        );
    }
    let card = admitted(
        "Creature — Robot",
        "Whenever an artifact card is put into your graveyard from anywhere other than the battlefield, you gain 1 life.",
    );
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(
        trigger.observation_condition,
        Some(crate::TriggerObservationCondition::OriginNotBattlefield)
    );
}

/// Rule 702.110b: the creature that a permanent of yours exploits.
#[test]
fn a_creature_you_control_can_be_the_exploiter() {
    let card = admitted(
        "Creature — Zombie",
        "Whenever a creature you control exploits a nontoken creature, you gain 1 life.",
    );
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(
        trigger.observation_condition,
        Some(crate::TriggerObservationCondition::Exploited)
    );
    assert_eq!(
        trigger.controller_scope,
        TriggerControllerScope::SourceController
    );
}

/// Rules 113.6k and 603.2: a card in a graveyard observes an act of a player
/// and a group of attackers.
#[test]
fn a_card_in_a_graveyard_observes_player_events() {
    for text in [
        "When you proliferate, return this card from your graveyard to your hand.",
        "Whenever an opponent gains life, you may pay {R}. If you do, return this card from your graveyard to your hand.",
        "Whenever you attack with three or more creatures, you may pay {R}. If you do, return this card from your graveyard to your hand.",
    ] {
        let card = admitted("Creature — Phoenix", text);
        assert_eq!(
            card.abilities[0].spec.active_zones,
            [crate::AbilityZone::Graveyard],
            "{text}"
        );
    }
}

/// Rule 603.2h: an event condition that does not hold leaves a use limit
/// unspent, which the tap observer keeps.
#[test]
fn a_conditional_tap_observer_takes_a_use_limit() {
    admitted(
        "Creature — Elf",
        "Whenever this creature becomes tapped during your turn, untap it. This ability triggers only once each turn.",
    );
}

/// Rule 603.2h: an event condition does not hide the use limit.
#[test]
fn a_limited_trigger_with_an_event_condition_keeps_its_limit() {
    let card = admitted(
        "Enchantment",
        "Whenever a creature you control becomes tapped during your turn, you gain 1 life. This ability triggers only once each turn.",
    );
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let ability = catalog.abilities.iter().next().unwrap();
    assert!(
        ability
            .traits
            .contains(&vizier_content_magic::AbilityTrait::TriggerOnceEachTurn),
        "{ability:?}"
    );
}

/// The description passes the codec and the validation of a loaded pack. The
/// catalog validation alone does not test ability shapes.
fn assert_loads(type_line: &str, text: &str) {
    let rules = crate::default_ruleset().unwrap();
    let card = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let bytes = crate::artifact::encode_structured_fixture_artifact(vec![card], &rules)
        .unwrap_or_else(|error| panic!("{text}: {error}"));
    crate::load_cardpack(&bytes).unwrap_or_else(|error| panic!("{text}: {error}"));
}

/// Rules 113.6k and 603.4: an attack observer in a graveyard and a guarded
/// turned-face-up trigger are admitted by a loaded pack.
#[test]
fn guarded_and_graveyard_observers_load_from_a_pack() {
    assert_loads(
        "Creature — Phoenix",
        "Whenever you attack with three or more creatures, you may pay {2}{R}. If you do, return this card from your graveyard to the battlefield tapped and attacking.",
    );
    assert_loads(
        "Creature — Goblin Rogue",
        "When this creature is turned face up, if it's your turn, gain control of another target creature until end of turn. Untap that creature. It gains haste until end of turn.",
    );
}

/// Rules 603.4 and 608.2h: an "if" reads the mana spent on the spell and the
/// body names its caster.
#[test]
fn an_if_about_the_mana_spent_keeps_the_caster() {
    assert_eq!(
        captures(
            "Enchantment",
            "Whenever a player casts a spell, if no mana was spent to cast that spell, this enchantment deals 5 damage to that player.",
        ),
        vec![TriggerCapture::SpellManaSpent]
    );
}

/// Rule 603.2c: an exiled card observes each counter that leaves it.
#[test]
fn an_exiled_card_observes_its_counters_leaving() {
    let card = admitted(
        "Creature — Spirit",
        "Whenever a time counter is removed from this card while it's exiled, draw a card.",
    );
    let ability = &card.abilities[0];
    assert_eq!(
        ability.spec.trigger.as_ref().map(|trigger| trigger.event),
        Some(TriggerEventKind::CounterRemoved(crate::CounterKind::Time))
    );
    assert_eq!(ability.spec.active_zones, [crate::AbilityZone::Exile]);
}

/// Rule 603.2: the amount of damage is part of the event, and the observer
/// tests it as the damage is dealt.
#[test]
fn a_damage_amount_is_a_condition_of_the_event() {
    for text in [
        "Whenever a source you control deals 5 or more damage to a player, draw a card.",
        "Whenever this creature is dealt 3 or more damage, draw a card.",
        "Whenever this creature deals 4 or more damage, draw a card.",
    ] {
        let card = admitted("Creature — Spirit", text);
        let trigger = card.abilities[0].spec.trigger.as_ref().expect("a trigger");
        assert!(matches!(
            trigger.observation_condition,
            Some(crate::TriggerObservationCondition::AtEvent { .. })
        ));
        assert_loads("Creature — Spirit", text);
    }
}

/// Rule 122.6: the observer compares the player who puts the counters.
#[test]
fn a_counter_observer_names_the_player_who_puts_them() {
    let text = "Whenever you put one or more -1/-1 counters on a creature, create a 1/1 green Snake creature token with deathtouch.";
    let card = admitted("Legendary Creature — Human Cleric", text);
    assert_eq!(
        card.abilities[0]
            .spec
            .trigger
            .as_ref()
            .and_then(|trigger| trigger.observation_condition.clone()),
        Some(crate::TriggerObservationCondition::CountersBy(
            TriggerControllerScope::SourceController
        ))
    );
    assert_loads("Legendary Creature — Human Cleric", text);
}

/// Rule 603.2c: "one or more ... on one or more" is one occurrence.
#[test]
fn counters_on_several_permanents_are_one_occurrence() {
    let text = "Whenever one or more +1/+1 counters are put on one or more Humans you control, draw a card. This ability triggers only once each turn.";
    let card = admitted("Creature — Human Soldier", text);
    let trigger = card.abilities[0].spec.trigger.as_ref().expect("a trigger");
    assert_eq!(trigger.subject, TriggerSubject::SimultaneousMatching);
    assert_loads("Creature — Human Soldier", text);
}

/// Rule 603.2c: a counter that leaves a permanent has its own observer.
#[test]
fn a_counter_removal_is_observed_on_the_battlefield() {
    assert_loads(
        "Creature — Hydra",
        "Whenever a +1/+1 counter is removed from this creature, draw a card.",
    );
}

/// Rule 603.2: the discard record is read beside the spell or ability that
/// resolves as it happens.
#[test]
fn a_discard_that_an_opponent_causes_is_observed() {
    for (type_line, text) in [
        (
            "Artifact",
            "When a spell or ability an opponent controls causes you to discard this card, create four 1/1 colorless Gnome artifact creature tokens.",
        ),
        (
            "Enchantment",
            "Whenever a spell or ability an opponent controls causes you to discard a card, you gain 2 life.",
        ),
    ] {
        assert_loads(type_line, text);
    }
}

/// Rule 601.1a: a play from exile is a land play or a cast from there.
#[test]
fn a_play_from_exile_is_observed() {
    for text in [
        "Whenever you play a land from exile or cast a spell from exile, you gain 2 life.",
        "Whenever you play a card from exile, you gain 1 life.",
    ] {
        assert_loads("Creature — Elf", text);
    }
}

/// Rules 510.1b and 303.4e: the damaged player of a watch.
#[test]
fn a_damage_watch_names_the_defending_or_the_enchanted_player() {
    assert_loads(
        "Creature — Human",
        "Whenever this creature deals combat damage to defending player, you gain 1 life.",
    );
    assert_loads(
        "Enchantment — Aura Curse",
        "Enchant player\nWhenever a creature deals combat damage to enchanted player, put a +1/+1 counter on that creature.",
    );
}

/// Rule 705.2: a called coin flip is won or lost.
#[test]
fn a_won_or_lost_coin_flip_is_observed() {
    assert_loads(
        "Creature — Homunculus",
        "Whenever a player wins a coin flip, draw a card.",
    );
    assert_loads(
        "Enchantment",
        "Whenever you lose a coin flip, you gain 1 life.",
    );
}

/// Rule 603.8: a state that needs a program is tested as the state.
#[test]
fn a_state_trigger_takes_a_condition_program() {
    for text in [
        "When you control seven or more Thrulls, sacrifice this creature.",
        "When you control a creature with toughness 2 or less, sacrifice this creature.",
    ] {
        assert_loads("Creature — Beast", text);
    }
}

/// Rules 509.3a and 509.3c: an Aura observes its creature's blocks.
#[test]
fn an_aura_observes_the_block_of_its_creature() {
    for text in [
        "Enchant creature\nWhenever enchanted creature blocks, you gain 3 life.",
        "Enchant creature\nWhenever enchanted creature blocks or becomes blocked, it gets +0/+3 until end of turn and you gain 1 life.",
    ] {
        assert_loads("Enchantment — Aura", text);
    }
}

/// Rules 122.6 and 603.2c: "that many" is the count of one change.
#[test]
fn a_counter_change_supplies_its_count() {
    for text in [
        "Whenever one or more +1/+1 counters are put on this creature, you gain that much life.",
        "Whenever you put one or more +1/+1 counters on a creature you control, draw that many cards.",
    ] {
        assert_loads("Creature — Elf", text);
    }
    // Each counter triggers alone, so there is no count.
    assert!(
        compile(
            "Creature — Elf",
            "Whenever a +1/+1 counter is put on this creature, you gain that much life.",
        )
        .is_err()
    );
}

/// Rules 509.1h and 603.2c: a declaration of blockers is one event.
#[test]
fn a_declaration_of_blockers_triggers_once() {
    assert_loads(
        "Enchantment",
        "Whenever one or more creatures you control block, you gain 1 life.",
    );
}

/// Rule 603.2e: "it" of several events is the permanent of the one that
/// happened.
#[test]
fn several_events_share_the_permanent_of_each() {
    assert_loads(
        "Enchantment",
        "Whenever a creature attacks or blocks, this enchantment deals 2 damage to it.",
    );
    assert_loads(
        "Creature — Treefolk",
        "Whenever this creature or another creature you control is turned face up, untap that creature.",
    );
    assert_loads(
        "Enchantment — Aura",
        "Enchant creature\nWhen enchanted creature attacks or blocks, sacrifice this Aura.",
    );
}

/// Rule 608.2h: a source that left names its host as it last was.
#[test]
fn a_departed_attachment_names_its_host() {
    assert_loads(
        "Enchantment — Aura",
        "Enchant creature\nWhen this Aura leaves the battlefield, destroy enchanted creature.",
    );
}

/// Rule 603.2: a condition of the event leaves its amount to the body.
#[test]
fn a_life_change_on_a_named_turn_supplies_its_amount() {
    for text in [
        "Whenever an opponent loses life during your turn, you draw that many cards.",
        "Whenever you lose life during your turn, this creature deals that much damage to each opponent.",
    ] {
        assert_loads("Creature — Elf", text);
    }
}

/// Rules 701.22a, 701.25a, 706.2 and 122.1: the number of a player's act.
#[test]
fn an_act_of_a_player_supplies_its_number() {
    for (type_line, text) in [
        (
            "Creature — Elf",
            "Whenever you scry, this creature gets +1/+1 until end of turn for each card looked at while scrying this way.",
        ),
        (
            "Enchantment",
            "Whenever you get one or more {E}, you gain that much life.",
        ),
        (
            "Creature — Robot",
            "Whenever you roll a 4 or higher, create a 3/3 colorless Robot artifact creature token.",
        ),
        ("Creature — Zombie", "Whenever you roll a 6, draw a card."),
    ] {
        assert_loads(type_line, text);
    }
}

/// Rule 603.2c: the permanents and tokens of one change are one group.
#[test]
fn permanents_that_enter_together_are_one_group() {
    for (type_line, text) in [
        (
            "Creature — Plant",
            "Whenever one or more tokens you control enter, put a +1/+1 counter on this creature.",
        ),
        (
            "Creature — Elf Scout",
            "Whenever one or more tokens you control enter, put that many +1/+1 counters on this creature.",
        ),
        (
            "Artifact",
            "Whenever you create one or more creature tokens, put a story counter on this artifact.",
        ),
    ] {
        assert_loads(type_line, text);
    }
}

/// Rule 113.6k: a card in a graveyard watches damage.
#[test]
fn a_card_in_a_graveyard_watches_damage() {
    assert_loads(
        "Creature — Goblin Rogue",
        "Whenever a Goblin or Rogue you control deals combat damage to a player, if this card is in your graveyard, you may return this card to your hand.",
    );
}

/// Rule 508.3a: the first attack of the source this turn.
#[test]
fn the_source_attacks_for_the_first_time_each_turn() {
    assert_loads(
        "Creature — Angel",
        "Whenever this creature attacks for the first time each turn, untap all creatures you control.",
    );
}

/// Rule 303.4: the permanents of the enchanted player.
#[test]
fn a_curse_watches_the_permanents_of_the_enchanted_player() {
    assert_loads(
        "Enchantment — Aura Curse",
        "Enchant player\nWhenever a land enchanted player controls enters, you create a 2/2 black Zombie creature token.",
    );
}

/// Rule 603.4: an intervening "if" joins the test of who causes the discard.
#[test]
fn an_opponent_caused_discard_takes_an_intervening_condition() {
    let text = "When a spell or ability an opponent controls causes you to discard this card, if you control a Plains, create a 4/4 white Avatar creature token with flying.";
    let card = admitted("Enchantment", text);
    let trigger = card.abilities[0].spec.trigger.as_ref().expect("a trigger");
    assert_eq!(
        trigger.observation_condition,
        Some(crate::TriggerObservationCondition::CausedByOpponent)
    );
    assert_loads("Enchantment", text);
}
