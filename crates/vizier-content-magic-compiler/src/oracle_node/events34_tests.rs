//! Acts of players at their observers, and the near misses that stay refused.
use super::CompilePath;
use crate::{PlayerAction, TriggerEventKind, TriggerSubject};
use vizier_content_magic::ObjectAct;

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

/// Rules 701.23, 701.30, 701.62, 702.24 and 719.3: each act has its own
/// observer.
#[test]
fn an_act_of_a_player_has_an_observer() {
    for (text, action) in [
        (
            "Whenever an opponent searches their library, you gain 1 life.",
            PlayerAction::SearchLibrary,
        ),
        (
            "Whenever you face a dilemma, draw a card.",
            PlayerAction::FaceDilemma,
        ),
        (
            "Whenever you manifest dread, you gain 1 life.",
            PlayerAction::ManifestDread,
        ),
        ("Whenever you clash, you gain 1 life.", PlayerAction::Clash),
        (
            "Whenever you clash and win, you may draw a card.",
            PlayerAction::WinClash,
        ),
        (
            "When a player doesn't pay this enchantment's cumulative upkeep, you gain 1 life.",
            PlayerAction::DeclineCumulativeUpkeep,
        ),
        (
            "Whenever you pay this enchantment's cumulative upkeep, you gain 1 life.",
            PlayerAction::PayCumulativeUpkeep,
        ),
    ] {
        let card = admitted("Enchantment", text);
        let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
        assert_eq!(
            trigger.event,
            TriggerEventKind::PlayerAction(action),
            "{text}"
        );
        let about_source = matches!(
            action,
            PlayerAction::PayCumulativeUpkeep | PlayerAction::DeclineCumulativeUpkeep
        );
        assert_eq!(
            trigger.subject == TriggerSubject::Source,
            about_source,
            "{text}"
        );
    }
}

/// Acts that the engine does not record stay refused.
#[test]
fn an_act_without_a_commit_point_stays_refused() {
    for text in [
        "Whenever you forage, you gain 1 life.",
        "Whenever you investigate, you gain 1 life.",
        "Whenever you set a scheme in motion, you gain 1 life.",
    ] {
        assert!(compile("Enchantment", text).is_err(), "{text}");
    }
}

/// Rules 603.10a and 608.2h: a body reads the permanent of its event, also
/// after it left, beside targets and where the event is the source's own.
#[test]
fn a_body_reads_the_permanent_of_its_event() {
    for (type_line, text) in [
        (
            "Enchantment",
            "Whenever a permanent is returned to a player's hand, that player discards a card.",
        ),
        (
            "Enchantment",
            "Whenever a creature you control with a +1/+1 counter on it attacks, you may have that creature deal 1 damage to target player or planeswalker.",
        ),
        (
            "Creature — Hydra",
            "Whenever a +1/+1 counter is removed from this creature, put two +1/+1 counters on it at the beginning of the next end step.",
        ),
    ] {
        admitted(type_line, text);
    }
}

/// Rules 701.3, 702.122, 702.154 and 702.171: an act of one object on
/// another has one observer, which reads both objects.
#[test]
fn an_act_of_one_object_on_another_has_an_observer() {
    for (type_line, text, act) in [
        (
            "Creature — Pilot",
            "Whenever this creature crews a Vehicle, that Vehicle gains haste until end of turn.",
            ObjectAct::Crews,
        ),
        (
            "Creature — Elemental",
            "Whenever an Aura becomes attached to this creature, create a 1/1 green Saproling creature token.",
            ObjectAct::BecomesAttached,
        ),
        (
            "Artifact — Equipment",
            "Whenever this Equipment becomes attached to a creature, tap that creature.",
            ObjectAct::BecomesAttached,
        ),
        (
            "Artifact — Equipment",
            "Whenever this Equipment becomes unattached from a permanent, sacrifice that permanent.",
            ObjectAct::BecomesUnattached,
        ),
        (
            "Creature — Soldier",
            "Whenever this creature enlists a creature, scry 2.",
            ObjectAct::Enlists,
        ),
    ] {
        let card = admitted(type_line, text);
        let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, TriggerEventKind::ObjectAct(act), "{text}");
    }
}

/// Both alternatives keep their own subtype test. The condition reads the
/// turn at payment, and the body takes the second object (rules 603.2, 611.2c).
#[test]
fn crew_and_saddle_keep_the_object_beside_the_event_condition() {
    for text in [
        "Whenever this creature saddles a Mount or crews a Vehicle during your main phase, that Mount or Vehicle gets +2/+0 and gains trample until end of turn.",
        "Whenever this creature saddles a Mount or crews a Vehicle during your main phase, that Mount or Vehicle gains flying until end of turn.",
    ] {
        let card = admitted("Creature — Pilot", text);
        assert_eq!(card.abilities.len(), 2);
        for act in [ObjectAct::Crews, ObjectAct::Saddles] {
            let ability =
                card.abilities
                    .iter()
                    .find(|ability| {
                        ability.spec.trigger.as_ref().is_some_and(|trigger| {
                            trigger.event == TriggerEventKind::ObjectAct(act)
                        })
                    })
                    .unwrap();
            let trigger = ability.spec.trigger.as_ref().unwrap();
            // The source is the actor filter; the subject is the other
            // permanent.
            assert_eq!(trigger.subject, TriggerSubject::Any);
            assert!(matches!(
                &trigger.object_filter,
                Some(crate::TargetSpecPredicate::ObjectMatching {
                    predicate: vizier_rules::ObjectPredicate::SameObject(0),
                    inputs,
                    ..
                }) if matches!(inputs.as_slice(), [crate::TargetSpecPredicateInput::Source])
            ));
            let guard = trigger.observation_condition.as_ref().unwrap();
            assert!(matches!(
                guard.observation(),
                Some(crate::TriggerObservationCondition::ActsOn(Some(_)))
            ));
            assert_eq!(
                guard.event_condition().unwrap().kind,
                vizier_rules::ProgramKind::TriggerEventCondition
            );
            assert!(trigger.intervening_condition.is_none());
            assert_eq!(
                ability
                    .program
                    .parameters
                    .iter()
                    .filter(|p| p.value_type == vizier_rules::ValueType::Object)
                    .count(),
                1
            );
        }
    }
}

/// No record names a creature that stations or mentors, and no test reads
/// what an object that was unattached from last was.
#[test]
fn an_act_of_one_object_without_a_record_stays_refused() {
    for (type_line, text) in [
        (
            "Artifact — Spacecraft",
            "Whenever a creature stations this Spacecraft, you gain 1 life.",
        ),
        (
            "Creature — Soldier",
            "Whenever this creature mentors a creature, you gain 1 life.",
        ),
        (
            "Artifact — Equipment",
            "Whenever this Equipment becomes unattached from a creature, you gain 1 life.",
        ),
    ] {
        assert!(compile(type_line, text).is_err(), "{text}");
    }
}

/// Rule 701.23: the history counts the searches of each player this turn.
#[test]
fn a_search_of_this_turn_is_history() {
    admitted(
        "Instant",
        "If an opponent searched their library this turn, you may pay {0} rather than pay this spell's mana cost.\nDraw a card.",
    );
}

/// Rule 603.2c: "one or more counters" counts every kind in one trigger.
#[test]
fn counters_of_every_kind_have_one_observer() {
    for (type_line, text) in [
        (
            "Creature — Goblin",
            "Whenever you put one or more counters on this creature, you gain 1 life.",
        ),
        (
            "Enchantment",
            "Whenever one or more counters are removed from a creature you control, draw a card.",
        ),
    ] {
        admitted(type_line, text);
    }
}

/// Rule 603.2: the first time each turn that something happens to one object.
#[test]
fn the_first_time_an_object_is_concerned_has_an_observer() {
    for (type_line, text) in [
        (
            "Creature — Dwarf",
            "Whenever one or more +1/+1 counters are put on this creature for the first time each turn, you gain 1 life.",
        ),
        (
            "Creature — Spirit",
            "Whenever this creature becomes the target of a spell or ability for the first time each turn, counter that spell or ability.",
        ),
    ] {
        admitted(type_line, text);
    }
}

/// Rule 603.4: an intervening "if" stays a test of its own beside an event
/// condition.
#[test]
fn an_intervening_if_joins_an_event_condition() {
    for (type_line, text) in [
        (
            "Creature — Human Noble",
            "Whenever a creature attacks one of your opponents, if that player is the monarch, that creature gets +1/+1 until end of turn.",
        ),
        (
            "Enchantment",
            "When a player has no cards in hand, if this permanent is an enchantment, it becomes a 4/4 Crocodile creature.",
        ),
    ] {
        let card = admitted(type_line, text);
        let ability = &card.abilities[0];
        assert!(ability.condition_program.is_some(), "{text}");
        assert!(
            matches!(
                ability
                    .spec
                    .trigger
                    .as_ref()
                    .and_then(|trigger| trigger.intervening_condition.as_ref()),
                Some(crate::TriggerConditionSpec::Program(_))
            ),
            "{text}"
        );
    }
}

/// Rule 603.2c: the first counters of a turn on each permanent of a group.
#[test]
fn a_first_time_observer_describes_its_permanents() {
    admitted(
        "Creature — Elemental",
        "Whenever one or more +1/+1 counters are put on another permanent you control, if it's the first time +1/+1 counters have been put on that permanent this turn, put a +1/+1 counter on this creature.",
    );
}

/// Rules 119.3 and 601.2i: every spell cast and the life gained are counted
/// for the whole game. Attacks of one creature have no such total.
#[test]
fn a_total_of_the_whole_game_lowers() {
    admitted(
        "Instant",
        "If this spell is the first spell you've cast this game, you may cast it without paying its mana cost.",
    );
    admitted(
        "Sorcery",
        "Create a 2/2 colorless Wizard Soldier creature token named Cadet. For every 3 life you gained this game, create an additional one of those tokens.",
    );
    let text = "This creature gets +2/+2 for each time this creature attacked this game.";
    assert!(compile("Creature \u{2014} Bear", text).is_err(), "{text}");
}

/// Rules 120.3 and 608.2h: the damage of this turn is read by what each
/// source was as it dealt it, and rule 508.6 by who attacked whom.
#[test]
fn damage_by_source_and_attacked_players_lower() {
    for (type_line, text) in [
        (
            "Creature — Zombie",
            "At the beginning of your second main phase, if a player was dealt combat damage by a Zombie this turn, mill three cards.",
        ),
        (
            "Creature — Spirit",
            "{B}: Target player dealt damage by this creature this turn loses 1 life.",
        ),
        (
            "Sorcery",
            "Create a Treasure token for each creature you controlled that dealt combat damage to a player this turn.",
        ),
        (
            "Sorcery",
            "This spell costs {1} less to cast for each opponent you attacked this turn.\nDraw a card.",
        ),
    ] {
        admitted(type_line, text);
    }
}

/// Excess damage has no record.
#[test]
fn excess_damage_of_the_turn_stays_refused() {
    let text = "At the beginning of your end step, if an opponent was dealt excess noncombat damage this turn, draw a card.";
    assert!(compile("Enchantment", text).is_err(), "{text}");
}

/// Rules 113.6k and 603.2: a card in a graveyard counts the acts of the turn.
#[test]
fn a_card_in_a_graveyard_sees_the_first_act_of_a_turn() {
    admitted(
        "Creature — Skeleton Knight",
        "When you gain life for the first time each turn, return this card from your graveyard to your hand.",
    );
}

/// Rule 310.12b: a Siege has its defeat as an ability that no text states. A
/// battle without a back face stays refused.
#[test]
fn the_defeat_of_a_siege_lowers_without_text() {
    assert!(super::siege::defeat(0).is_ok());
    assert!(compile("Battle — Siege", "When this Siege enters, draw a card.").is_err());
}

/// Rules 107.3a and 702.62a: no time counters in the declaration stand for an
/// announced X, which the printed line must keep from being 0.
#[test]
fn suspend_x_lowers_with_its_limit() {
    admitted(
        "Sorcery",
        "Suspend X—{X}{W}{W}. X can't be 0.\nDraw a card.",
    );
    assert!(compile("Sorcery", "Suspend X—{X}{W}{W}.\nDraw a card.").is_err());
}

/// Rule 601.2b: a keyword or a timing rule can stand above an additional cost.
#[test]
fn a_rule_above_an_additional_cost_keeps_the_cost_on_the_spell() {
    for text in [
        "Cast this spell only during your end step.\nAs an additional cost to cast this spell, pay X life.\nDraw X cards.",
        "This spell has flash as long as you control a permanent with flash.\nAs an additional cost to cast this spell, sacrifice a creature.\nDestroy target creature.",
    ] {
        admitted("Sorcery", text);
    }
}

/// Rules 720.2 and 720.3d: an omen card has the two faces of an adventurer
/// card. Its alternate face must be an instant or a sorcery.
#[test]
fn an_omen_card_is_admitted_with_its_two_faces() {
    let card = |alternate: &str| {
        format!(
            r#"{{"oracle_id":"00000000-0000-0000-0000-000000000720","name":"Wyrm // Gust","layout":"adventure","card_faces":[{{"name":"Wyrm","mana_cost":"{{4}}{{U}}","type_line":"Creature — Dragon","oracle_text":"Flying","power":"4","toughness":"4"}},{{"name":"Gust","mana_cost":"{{1}}{{U}}","type_line":"{alternate}","oracle_text":"Draw a card."}}]}}"#
        )
    };
    let ruleset = crate::default_ruleset().expect("ruleset");
    assert!(crate::compile_oracle_fixture(&card("Sorcery — Omen"), &ruleset).is_ok());
    assert!(crate::compile_oracle_fixture(&card("Creature — Omen"), &ruleset).is_err());
}

/// Rules 701.44b and 702.112b: the act of one permanent has an observer on the
/// battlefield. The act of a pair that has no observer still refuses.
#[test]
fn an_observer_of_one_permanent_act_lowers() {
    for text in [
        "Whenever a creature you control explores, you gain 3 life.",
        "Whenever a creature you control becomes renowned, draw a card.",
        "Whenever a creature you control connives, draw a card.",
        "Whenever a creature you control fights, draw a card.",
    ] {
        admitted("Enchantment", text);
    }
    admitted("Creature", "Whenever this creature mutates, draw a card.");
    let pair = "Whenever this creature mentors a creature, draw a card.";
    assert!(compile("Creature", pair).is_err());
}

/// Rule 615.12: a static ability that forbids prevention is one rule, about
/// all damage or about the damage of the permanents that have it.
#[test]
fn a_static_ability_forbids_prevention() {
    use vizier_rules::{Operation, ProhibitedAct};
    for (type_line, text, combat_only, of_recipient) in [
        ("Enchantment", "Damage can't be prevented.", false, false),
        (
            "Enchantment",
            "Combat damage can't be prevented.",
            true,
            false,
        ),
        (
            "Creature — Avatar",
            "Damage that would be dealt by this creature can't be prevented.",
            false,
            true,
        ),
        (
            "Creature — Beast",
            "Combat damage that would be dealt by creatures you control can't be prevented.",
            true,
            true,
        ),
    ] {
        let card = admitted(type_line, text);
        let expected = ProhibitedAct::DamageUnpreventable {
            combat_only,
            of_recipient,
        };
        let rules = crate::default_ruleset().unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        assert!(
            catalog.programs.iter().any(|program| {
                program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        Operation::EmitProhibition { act, .. } if *act == expected
                    )
                })
            }),
            "{text}"
        );
    }
}

/// Rules 614.1a and 616.1: "twice that much life" is a factor of the gain.
#[test]
fn a_life_gain_can_be_a_number_of_times_as_large() {
    let card = admitted(
        "Enchantment",
        "If you would gain life, you gain twice that much life instead.",
    );
    assert_eq!(
        crate::decode_static_restriction(&card.abilities[0].program),
        Ok(crate::StaticRestriction::MultiplyLifeGain { factor: 2 })
    );
    for text in [
        "If an opponent would gain life, that player gains twice that much life instead.",
        "If you would gain life, you gain half that much life instead, rounded down.",
    ] {
        assert!(compile("Enchantment", text).is_err(), "{text}");
    }
}

/// Rules 400.7d and 603.4: how the creature was cast is kept by its observer,
/// and the other half of the condition is a program beside it.
#[test]
fn a_cast_record_stands_beside_another_entry_condition() {
    let card = admitted(
        "Creature",
        "When this creature enters, if you cast it from your hand and there are five or more other creatures on the battlefield, destroy all other creatures.",
    );
    assert!(card.abilities[0].condition_program.is_some());
    assert!(
        compile(
            "Creature",
            "When Test Card enters, if you cast it and you cast it from your hand, draw a card.",
        )
        .is_err()
    );
}
