//! Characteristic-defining values and the facts that layers read (rules
//! 604.3, 613.3 and 613.4).

use vizier_content_magic::{DefinedChoice, DefinitionCatalog, StaticOperation};
use vizier_rules::Operation;

use super::CompilePath;

/// A probe prints a star for each axis that its own text defines, as a card
/// does.
fn source(text: &str) -> crate::CardSource {
    let both = text.contains("Node Probe's power and toughness");
    let power = if both || text.contains("Node Probe's power") {
        "*"
    } else {
        "1"
    };
    let toughness = if both || text.contains("Node Probe's toughness") {
        "*"
    } else {
        "1"
    };
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f9a1",
        "name": "Node Probe",
        "layout": "normal",
        "mana_cost": "{1}",
        "type_line": "Creature — Spirit",
        "oracle_text": text,
        "power": power,
        "toughness": toughness,
        "keywords": [],
    }))
    .expect("card source")
}

fn catalog(text: &str) -> DefinitionCatalog {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source(text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
}

fn refused(text: &str) {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (_, result) = compiler.compile_with_path(&source(text), &rules);
    assert!(result.is_err(), "{text}");
}

/// The one defining contribution: its axes and the operations of its value.
type Defined<'a> = (Option<(i64, i64)>, Option<(i64, i64)>, &'a [Operation]);

fn defined(catalog: &DefinitionCatalog) -> Defined<'_> {
    let mut abilities = catalog.abilities.iter();
    let ability = abilities.next().expect("one ability");
    assert!(abilities.next().is_none());
    assert_eq!(ability.active_zones.zones, [crate::AbilityZone::Any]);
    assert!(
        ability
            .traits
            .contains(&vizier_content_magic::AbilityTrait::CharacteristicDefining)
    );
    let [contribution] = ability.static_contributions.as_slice() else {
        panic!("one contribution: {:?}", ability.static_contributions);
    };
    let Ok(StaticOperation::DefinePowerToughnessByValue { power, toughness }) =
        vizier_content_magic::decode_static_operation(
            catalog.program(contribution.program).unwrap(),
        )
    else {
        panic!("a defined value");
    };
    let value = contribution.value.expect("a value program");
    let program = catalog.program(value.program).unwrap();
    assert!(vizier_content_magic::guards_static_ability(program));
    (power, toughness, &program.operations)
}

#[test]
fn a_value_outside_the_named_counts_is_one_number_program_of_the_object() {
    for (text, power, toughness) in [
        (
            "Node Probe's power is equal to the number of land cards in your graveyard.",
            Some((1, 0)),
            None,
        ),
        (
            "Node Probe's power and toughness are each equal to 2 plus the number of Soldiers and Warriors you control.",
            Some((1, 2)),
            Some((1, 2)),
        ),
        (
            "Node Probe's power and toughness are each equal to the total number of cards in all players' hands.",
            Some((1, 0)),
            Some((1, 0)),
        ),
        (
            "Node Probe's power and toughness are each equal to your life total.",
            Some((1, 0)),
            Some((1, 0)),
        ),
        (
            "Node Probe's power and toughness are each equal to the number of untapped artifacts, creatures, and lands you control.",
            Some((1, 0)),
            Some((1, 0)),
        ),
    ] {
        let catalog = catalog(text);
        let (actual_power, actual_toughness, _) = defined(&catalog);
        assert_eq!(
            (actual_power, actual_toughness),
            (power, toughness),
            "{text}"
        );
    }
}

#[test]
fn a_value_reads_a_recorded_choice_of_its_object() {
    let catalog = catalog(
        "As this creature enters, choose an opponent.\nNode Probe's power and toughness are each equal to the number of cards in the chosen player's hand.",
    );
    assert!(catalog.abilities.iter().any(|ability| {
        ability.static_contributions.iter().any(|contribution| {
            contribution.value.is_some_and(|value| {
                catalog
                    .program(value.program)
                    .is_some_and(vizier_content_magic::guards_static_ability)
            })
        })
    }));
}

/// Layer 7a comes after layers 1 to 6, but the engine computes a value while
/// keywords and powers are not yet known.
#[test]
fn a_value_that_reads_power_or_keywords_refuses() {
    for text in [
        "Node Probe's power is equal to the number of creatures on the battlefield with shadow.",
        "Node Probe's power is equal to the greatest power among other creatures you control.",
        "Node Probe's power is equal to the total power of other creatures you control.",
    ] {
        refused(text);
    }
}

/// A color definition is a layer 5 contribution in every zone. The defining
/// trait orders it before the other effects of its layer (rule 613.3).
#[test]
fn all_colors_is_a_defining_color_contribution_in_every_zone() {
    let catalog = catalog("Node Probe is all colors.");
    let mut abilities = catalog.abilities.iter();
    let ability = abilities.next().expect("one ability");
    assert!(abilities.next().is_none());
    assert!(
        ability
            .traits
            .contains(&vizier_content_magic::AbilityTrait::CharacteristicDefining)
    );
    assert_eq!(ability.active_zones.zones, [crate::AbilityZone::Any]);
    let [contribution] = ability.static_contributions.as_slice() else {
        panic!("one contribution: {:?}", ability.static_contributions);
    };
    assert_eq!(
        catalog
            .static_operations(contribution.program)
            .expect("static operations"),
        [StaticOperation::SetColorSet(31)]
    );
}

/// The base characteristics of an object hold the subtypes and the chosen
/// value that its defining abilities state, so no layer contribution carries
/// them.
#[test]
fn colors_and_subtypes_of_the_object_are_one_defining_statement() {
    for (text, expected) in [
        (
            "Node Probe is also a Cleric, Rogue, Warrior, and Wizard.",
            (0, None, 4),
        ),
        (
            "As this creature enters, choose a creature type.\nThis creature is the chosen type in addition to its other types.",
            (0, Some(DefinedChoice::CreatureType), 0),
        ),
        (
            "As this creature enters, choose a color.\nThis creature is the chosen color.",
            (0, Some(DefinedChoice::Color), 0),
        ),
    ] {
        let catalog = catalog(text);
        let abilities: Vec<_> = catalog.abilities.iter().map(|ability| ability.id).collect();
        let statements: Vec<_> =
            vizier_content_magic::defined_characteristics(&catalog, &abilities)
                .map(|(colors, choice, subtypes)| {
                    (colors, choice, subtypes.into_iter().flatten().count())
                })
                .collect();
        assert_eq!(statements, [expected], "{text}");
    }
}

/// The type chosen for another permanent is not a statement of this object.
#[test]
fn a_defining_statement_about_other_objects_is_not_this_reading() {
    let catalog =
        catalog("Creatures you control are Slivers in addition to their other creature types.");
    let abilities: Vec<_> = catalog.abilities.iter().map(|ability| ability.id).collect();
    assert!(
        vizier_content_magic::defined_characteristics(&catalog, &abilities)
            .next()
            .is_none()
    );
}

/// Rule 613.4b: the value of the source sets the base values of the
/// affected creature. A value of each affected creature has no reading.
#[test]
fn a_computed_base_value_of_the_source_is_one_value_program() {
    let catalog = catalog(
        "Creatures you control have base power and toughness each equal to the number of creatures you control.",
    );
    assert!(catalog.abilities.iter().any(|ability| {
        ability.static_contributions.iter().any(|contribution| {
            contribution.value.is_some()
                && matches!(
                    vizier_content_magic::decode_static_operation(
                        catalog.program(contribution.program).unwrap(),
                    ),
                    Ok(StaticOperation::SetBasePowerToughnessByValue {
                        power: 1,
                        toughness: 1,
                        fixed_power: 0,
                        fixed_toughness: 0,
                    })
                )
        })
    }));
    refused(
        "Creatures you control have base power and toughness each equal to the number of creatures you control with shadow.",
    );
}

/// Devotion reads mana costs and controllers, which no layer after 2
/// changes (rules 700.5a and 613.8). A count of artifacts reads types, which
/// the dependency search of its layer orders.
#[test]
fn a_type_change_takes_a_guard_before_or_in_its_layer() {
    let catalog = catalog(
        "As long as your devotion to black is less than five, Node Probe isn't a creature.",
    );
    assert!(catalog.abilities.iter().any(|ability| {
        ability.static_contributions.iter().any(|contribution| {
            contribution.condition.as_ref().is_some_and(|condition| {
                let vizier_content_magic::PermanentSetQuantifier::Program(program) =
                    condition.quantifier
                else {
                    return false;
                };
                vizier_content_magic::reads_before_type_layer(catalog.program(program).unwrap())
            })
        })
    }));
    let counted = catalog_of_conditions(
        "As long as you control three or more artifacts, Node Probe is a Golem in addition to its other types.",
    );
    assert!(counted > 0);
}

/// The rules of one conditioned sentence each take the condition (rule
/// 611.3a).
#[test]
fn a_conditioned_sentence_of_two_player_rules_guards_each_rule() {
    let catalog = catalog(
        "During your turn, your opponents can't cast spells or activate abilities of artifacts, creatures, or enchantments.",
    );
    assert!(!catalog.abilities.is_empty());
    assert!(
        catalog
            .abilities
            .iter()
            .all(|ability| ability.programs.condition.is_some()),
        "{:?}",
        catalog.abilities
    );
}

/// A keyword of an attachment reaches its host whatever its type, and power
/// and toughness a creature alone (rule 208.3).
#[test]
fn an_attachment_on_a_creature_or_vehicle_splits_its_pump_and_keyword() {
    let text = "Enchant creature or Vehicle\nEnchanted permanent gets +1/+2 and has reach.";
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-0000000c4a02", "name":"Node Harness",
        "layout":"normal", "mana_cost":"{G}", "type_line":"Enchantment — Aura",
        "keywords":["Enchant"], "oracle_text":text,
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (_, result) = compiler.compile_with_path(&source, &rules);
    let card = result.unwrap_or_else(|error| panic!("{error:?}"));
    let types: Vec<usize> = card
        .abilities
        .iter()
        .filter_map(|ability| ability.static_selector.as_ref())
        .map(|selector| selector.permanent_types.len())
        .collect();
    assert_eq!(types, [1, crate::PermanentType::ALL.len()]);
}

/// Each protection quality is a static ability of its own (rule 702.16g),
/// which a condition can guard.
#[test]
fn a_conditioned_protection_of_the_source_guards_each_quality() {
    let catalog = catalog(
        "Node Probe has protection from black and from red as long as you control three or more artifacts.",
    );
    let conditioned = catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.static_contributions)
        .filter(|contribution| contribution.condition.is_some())
        .count();
    assert_eq!(conditioned, 2);
}

/// The chosen color is a fact of the entry choice of this face.
#[test]
fn protection_from_the_chosen_color_needs_its_choice() {
    let catalog = catalog(
        "As this creature enters, choose a color.\nThis creature has protection from the chosen color.",
    );
    assert!(catalog.abilities.iter().any(|ability| {
        ability.static_contributions.iter().any(|contribution| {
            matches!(
                vizier_content_magic::decode_static_operation(
                    catalog.program(contribution.program).unwrap(),
                ),
                Ok(StaticOperation::ProtectionFromChosenColor { .. })
            )
        })
    }));
    refused("This creature has protection from the chosen color.");
}

#[test]
fn a_granted_static_change_of_layer_six_or_seven_is_read() {
    for text in [
        "Goblins you control have \"Other creatures you control get +1/+1.\"",
        "Soldiers you control have \"This creature gets +1/+1 as long as you control a Swamp.\"",
        "Soldiers you control have \"Other creatures you control have flying.\"",
    ] {
        let catalog = catalog(text);
        assert!(
            catalog.abilities.iter().any(|ability| {
                ability.kind == crate::AbilityKind::Static
                    && ability.static_contributions.iter().any(|contribution| {
                        matches!(
                            vizier_content_magic::decode_static_operation(
                                catalog.program(contribution.program).unwrap(),
                            ),
                            Ok(StaticOperation::GrantAbility { .. })
                        )
                    })
            }),
            "{text}"
        );
    }
}

#[test]
fn a_granted_static_change_of_an_earlier_layer_refuses() {
    for text in [
        "Goblins you control have \"Nonbasic lands are Mountains.\"",
        "Goblins you control have \"Creatures lose all abilities.\"",
        "Goblins you control have \"Other creatures you control are black.\"",
    ] {
        refused(text);
    }
}

#[test]
fn abilities_borrowed_from_a_described_set_name_that_set() {
    for text in [
        "As long as this creature is on the battlefield, it has all activated abilities of all artifact cards in your graveyard.",
        "This creature has all activated abilities of all legendary creatures you control.",
        "This creature has all activated abilities of each other creature with a +1/+1 counter on it.",
        "This creature has all activated abilities of all creature cards exiled with it.",
    ] {
        let catalog = catalog(text);
        let contribution = catalog
            .abilities
            .iter()
            .flat_map(|ability| &ability.static_contributions)
            .find(|contribution| {
                matches!(
                    vizier_content_magic::decode_static_operation(
                        catalog.program(contribution.program).unwrap(),
                    ),
                    Ok(StaticOperation::GrantActivatedAbilitiesFromSet { .. })
                )
            })
            .unwrap_or_else(|| panic!("{text}"));
        assert!(contribution.value.is_some(), "{text}");
    }
    for text in [
        "This creature has all activated abilities of creatures your opponents control. You may spend mana as though it were mana of any color to activate those abilities.",
        "This creature has all activated abilities of lands your opponents control except mana abilities.",
    ] {
        catalog(text);
    }
    refused("This creature has all triggered abilities of all creature cards exiled with it.");
}

#[test]
fn keywords_and_group_rules_without_a_marker_lower() {
    for text in [
        "This creature has protection from everything.",
        "Creatures you control have protection from everything.",
        "Creatures with flying can block only creatures with flying.",
        "Each creature you control with menace can't be blocked except by three or more creatures.",
        "During your turn, you and this creature have hexproof.",
    ] {
        catalog(text);
    }
}

#[test]
fn a_recipient_mana_value_and_every_creature_type_lower() {
    catalog(
        "Each other non-Aura enchantment is a creature in addition to its other types and has base \
         power and base toughness each equal to its mana value.",
    );
    catalog(
        "Each noncreature artifact is an artifact creature with power and toughness each equal to its mana value.",
    );
    catalog(
        "This creature can't be blocked as long as defending player controls the most creatures or is tied for the most.",
    );
}

#[test]
fn a_group_takes_the_chosen_color() {
    catalog(
        "As this creature enters, choose a color.\nAll nonland permanents are the chosen color.",
    );
}

#[test]
fn a_graveyard_count_guards_a_type_change_as_a_program() {
    catalog(
        "As long as there are fewer than eight cards in your graveyard, Node Probe isn't a creature.",
    );
}

/// The printed card passes the codec and the validation of a loaded pack,
/// which follow the references of its guards.
fn pack_round_trips(name: &str, cost: &str, type_line: &str, keywords: &[&str], text: &str) {
    let mut source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f9a2",
        "name": name,
        "layout": "normal",
        "mana_cost": cost,
        "type_line": type_line,
        "oracle_text": text,
        "keywords": keywords,
    });
    if type_line.contains("Creature") {
        source["power"] = "2".into();
        source["toughness"] = "2".into();
    }
    let source = source.to_string();
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_json_line(&source, &ruleset).expect("compiled");
    let evidence = crate::draft_evidence(&[card]).expect("evidence");
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("encode");
    let loaded = crate::load_cardpack(&bytes).expect("decode");
    assert_eq!(crate::encode_cardpack(&loaded).expect("reencode"), bytes);
}

/// A devotion guard on a type change, and a guard on a protection.
#[test]
fn guarded_types_and_protection_pass_the_pack() {
    pack_round_trips(
        "Erebos, God of the Dead",
        "{3}{B}",
        "Legendary Enchantment Creature \u{2014} God",
        &["Indestructible"],
        "Indestructible\nAs long as your devotion to black is less than five, Erebos isn't a creature.\nYour opponents can't gain life.\n{1}{B}, Pay 2 life: Draw a card.",
    );
    pack_round_trips(
        "Etched Champion",
        "{3}",
        "Artifact Creature \u{2014} Soldier",
        &["Metalcraft"],
        "Metalcraft \u{2014} This creature has protection from each color as long as you control three or more artifacts.",
    );
    pack_round_trips(
        "Mystic Familiar",
        "{1}{W}",
        "Creature \u{2014} Bird",
        &["Flying", "Threshold"],
        "Flying\nThreshold \u{2014} As long as there are seven or more cards in your graveyard, this creature gets +1/+1 and has protection from black.",
    );
    pack_round_trips(
        "Masked Gorgon",
        "{4}{B}",
        "Creature \u{2014} Gorgon",
        &["Threshold"],
        "Green creatures and white creatures have protection from Gorgons.\nThreshold \u{2014} This creature has protection from green and from white as long as there are seven or more cards in your graveyard.",
    );
}

/// A state trigger can test an intervening if beside the observed state
/// (rules 603.4 and 603.8).
#[test]
fn a_state_trigger_with_an_intervening_if_passes_the_pack() {
    pack_round_trips(
        "Opal Avenger",
        "{2}{W}",
        "Enchantment",
        &[],
        "When you have 10 or less life, if this permanent is an enchantment, it becomes a 3/5 Soldier creature.",
    );
}

/// A color chosen for every nonland permanent, a graveyard observer of a
/// group of attackers, and a tax that holds while its source attacks.
#[test]
fn chosen_colors_graveyard_attack_observers_and_guarded_taxes_pass_the_pack() {
    pack_round_trips(
        "Shifting Sky",
        "{2}{U}",
        "Enchantment",
        &[],
        "As this enchantment enters, choose a color.\nAll nonland permanents are the chosen color.",
    );
    pack_round_trips(
        "Warcry Phoenix",
        "{3}{R}",
        "Creature \u{2014} Phoenix",
        &["Flying", "Haste"],
        "Flying, haste\nWhenever you attack with three or more creatures, you may pay {2}{R}. If you do, return this card from your graveyard to the battlefield tapped and attacking.",
    );
    pack_round_trips(
        "Archangel of Tithes",
        "{1}{W}{W}{W}",
        "Creature \u{2014} Angel",
        &["Flying"],
        "Flying\nAs long as this creature is untapped, creatures can't attack you or planeswalkers you control unless their controller pays {1} for each of those creatures.\nAs long as this creature is attacking, creatures can't block unless their controller pays {1} for each of those creatures.",
    );
    pack_round_trips(
        "Siege Behemoth",
        "{5}{G}{G}",
        "Creature \u{2014} Beast",
        &["Hexproof"],
        "Hexproof\nAs long as this creature is attacking, for each creature you control, you may have that creature assign its combat damage as though it weren't blocked.",
    );
}

/// Each axis of a defined value in its own change, several granted
/// abilities, rules that no one effect states together, and a base value
/// beside a granted ability.
#[test]
fn split_axes_several_grants_and_rules_beside_each_other_lower() {
    pack_round_trips(
        "Yavimaya Kavu",
        "{2}{R}{G}",
        "Creature \u{2014} Kavu",
        &[],
        "Yavimaya Kavu's power is equal to the number of red creatures on the battlefield.\nYavimaya Kavu's toughness is equal to the number of green creatures on the battlefield.",
    );
    pack_round_trips(
        "Armed with Proof",
        "{2}{W}",
        "Enchantment",
        &["Investigate", "Equip"],
        "When this enchantment enters, investigate twice. (To investigate, create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")\nClues you control are Equipment in addition to their other types and have \"Equipped creature gets +2/+0\" and equip {2}.",
    );
    pack_round_trips(
        "Qal Sisma Behemoth",
        "{2}{R}",
        "Creature \u{2014} Ogre Warrior",
        &[],
        "This creature can't attack or block unless you pay {2}.",
    );
    pack_round_trips(
        "Withercrown",
        "{1}{B}",
        "Enchantment \u{2014} Aura",
        &["Enchant"],
        "Enchant creature\nEnchanted creature has base power 0 and has \"At the beginning of your upkeep, you lose 1 life unless you sacrifice this creature.\"",
    );
    pack_round_trips(
        "Undercover Skrull",
        "{1}{G}",
        "Creature \u{2014} Skrull Rogue",
        &[],
        "As long as there are two or more creature cards in your graveyard, this creature gets +2/+2 and is all creature types.\n{T}: Add one mana of any color.",
    );
}

/// A set of one object in a name comparison is that object.
#[test]
fn abilities_of_creatures_with_another_name_pass_the_pack() {
    pack_round_trips(
        "Marvin, Murderous Mimic",
        "{2}",
        "Legendary Artifact Creature \u{2014} Toy",
        &[],
        "Marvin has all activated abilities of creatures you control that don't have the same name as this creature.",
    );
}

/// A keyword that holds while the source has another.
#[test]
fn a_keyword_that_holds_with_defender_passes_the_pack() {
    pack_round_trips(
        "Manor Gargoyle",
        "{5}",
        "Artifact Creature \u{2014} Gargoyle",
        &["Defender"],
        "Defender\nThis creature has indestructible as long as it has defender.\n{1}: Until end of turn, this creature loses defender and gains flying.",
    );
}

/// A base value from each recipient's own counters.
#[test]
fn a_base_value_from_each_recipients_counters_passes_the_pack() {
    pack_round_trips(
        "Spark Rupture",
        "{2}{W}",
        "Enchantment",
        &[],
        "When this enchantment enters, draw a card.\nEach planeswalker with one or more loyalty counters on it loses all abilities and is a creature with power and toughness each equal to the number of loyalty counters on it.",
    );
}

/// Abilities of the cards that the source's abilities exiled, for the source
/// and for a group.
#[test]
fn abilities_of_cards_exiled_with_the_source_pass_the_pack() {
    for (name, type_line, text) in [
        (
            "Patchwork Crawler",
            "Creature \u{2014} Horror",
            "This creature has all activated abilities of all creature cards exiled with it.",
        ),
        (
            "Steward of the Harvest",
            "Creature \u{2014} Human Warlock",
            "Creatures you control have all activated abilities of all land cards exiled with this creature.",
        ),
        (
            "Territory Forge",
            "Artifact",
            "This artifact has all activated abilities of the exiled card.",
        ),
    ] {
        pack_round_trips(name, "{4}", type_line, &[], text);
    }
}

/// A condition that reads what layer 4 writes, and a rule of the source
/// under a condition.
#[test]
fn a_condition_that_reads_types_guards_a_type_change() {
    for (name, type_line, text) in [
        (
            "Rusted Relic",
            "Artifact",
            "Metalcraft \u{2014} This artifact is a 5/5 Golem artifact creature as long as you control three or more artifacts.",
        ),
        (
            "Starfield of Nyx",
            "Enchantment",
            "As long as you control five or more enchantments, each other non-Aura enchantment you control is a creature in addition to its other types and has base power and base toughness each equal to its mana value.",
        ),
        (
            "Grond, the Gatebreaker",
            "Legendary Artifact \u{2014} Vehicle",
            "As long as it's your turn and you control an Army, Grond is an artifact creature.",
        ),
        (
            "Zhao, the Moon Slayer",
            "Legendary Creature \u{2014} Human Soldier",
            "As long as Zhao has a conqueror counter on him, nonbasic lands are Mountains.",
        ),
    ] {
        pack_round_trips(name, "{4}", type_line, &[], text);
    }
}

/// "Power and toughness are each equal to" states each axis in its own
/// change. One contribution holds both.
#[test]
fn one_value_of_both_axes_is_one_base_change() {
    pack_round_trips(
        "Beorn's Hospitality",
        "{2}{G}",
        "Enchantment",
        &[],
        "Landfall \u{2014} Whenever a land you control enters, put a +1/+1 counter on target creature you control.\n{5}{G}{G}: This enchantment becomes a Bear creature in addition to its other types and gains \"This creature's power and toughness are each equal to the number of lands you control.\" (This effect doesn't end.)",
    );
}

/// "The same is true for" lists keyword families that the cards supply,
/// with their qualities.
#[test]
fn a_gain_of_listed_keywords_reads_the_cards() {
    for (name, type_line, text) in [
        (
            "Cairn Wanderer",
            "Creature \u{2014} Shapeshifter",
            "Changeling\nAs long as a creature card with flying is in a graveyard, this creature has flying. The same is true for fear, first strike, double strike, deathtouch, haste, landwalk, lifelink, protection, reach, trample, shroud, and vigilance.",
        ),
        (
            "Urborg Scavengers",
            "Creature \u{2014} Spirit",
            "Whenever this creature enters or attacks, exile target card from a graveyard. Put a +1/+1 counter on this creature.\nThis creature has flying as long as a card exiled with it has flying. The same is true for first strike, double strike, deathtouch, haste, hexproof, indestructible, lifelink, menace, reach, trample, and vigilance.",
        ),
    ] {
        pack_round_trips(name, "{4}{B}", type_line, &[], text);
    }
}

/// "That card" on top of the controller's library supplies its activated
/// abilities while the guard holds.
#[test]
fn a_gain_reads_the_top_card_of_the_library() {
    for (name, type_line, text) in [
        (
            "Skill Borrower",
            "Artifact Creature \u{2014} Human Wizard",
            "Play with the top card of your library revealed.\nAs long as the top card of your library is an artifact or creature card, this creature has all activated abilities of that card.",
        ),
        (
            "Conspicuous Snoop",
            "Creature \u{2014} Goblin Rogue",
            "Play with the top card of your library revealed.\nYou may cast Goblin spells from the top of your library.\nAs long as the top card of your library is a Goblin card, this creature has all activated abilities of that card.",
        ),
    ] {
        pack_round_trips(name, "{2}{U}", type_line, &[], text);
    }
}

/// "Must be blocked if able" of the source under a condition stays on the
/// contribution, which each declaration reads.
#[test]
fn a_conditional_required_block_of_the_source_keeps_its_guard() {
    pack_round_trips(
        "Guarded Lure",
        "{2}{G}",
        "Creature \u{2014} Beast",
        &[],
        "As long as this creature is equipped, it must be blocked if able.",
    );
}

/// The contributions of the card that hold a condition.
fn catalog_of_conditions(text: &str) -> usize {
    catalog(text)
        .abilities
        .iter()
        .flat_map(|ability| &ability.static_contributions)
        .filter(|contribution| contribution.condition.is_some())
        .count()
}

#[test]
fn a_top_card_lends_abilities_only_when_the_face_reveals_it() {
    const GAIN: &str = "As long as the top card of your library is a creature card, this creature \
                        has all activated abilities of that card.";
    catalog(&format!(
        "Play with the top card of your library revealed.\n{GAIN}"
    ));
    refused(GAIN);
    refused(&format!(
        "You may look at the top card of your library any time.\n{GAIN}"
    ));
}

#[test]
fn a_permission_to_spend_mana_for_the_source_names_the_source() {
    for text in [
        "Mana of any type can be spent to activate Node Probe's abilities.",
        "This creature has all activated abilities of lands your opponents control except mana \
         abilities.\nMana of any type can be spent to activate Node Probe's abilities.",
    ] {
        let catalog = catalog(text);
        assert!(
            catalog.programs.iter().any(|program| matches!(
                vizier_content_magic::decode_static_mana_permission(program),
                Ok(vizier_content_magic::StaticManaPermission::OwnAbilities { .. })
            )),
            "{text}"
        );
    }
}

#[test]
fn a_keyword_that_a_permanent_has_is_gained() {
    catalog(
        "As long as an opponent controls a creature with flying not named Node Probe, this \
         creature has flying. The same is true for first strike, trample, and protection from any \
         color.",
    );
}

#[test]
fn a_resolving_effect_tests_each_listed_keyword_once() {
    catalog(
        "At the beginning of each combat, creatures you control gain first strike until end of \
         turn if a creature you control has first strike. The same is true for flying, \
         deathtouch, and vigilance.",
    );
    // Hexproof is each hexproof ability, and two sets are two conditions.
    catalog(
        "At the beginning of each combat, this creature gains flying until end of turn if a \
         creature you control or a card in your hand has flying. The same is true for first \
         strike, hexproof, and vigilance.",
    );
    // A quality of protection or landwalk has no test.
    refused(
        "At the beginning of each combat, creatures you control gain flying until end of turn \
         if a creature you control has flying. The same is true for first strike, protection, \
         and vigilance.",
    );
}

#[test]
fn an_attacker_rule_on_weaker_creatures_is_their_blocker_rule() {
    catalog(
        "Creatures with power less than this creature's power can't block creatures you control.",
    );
}

#[test]
fn borrowed_abilities_of_caged_cards_are_limited() {
    catalog(
        "This creature has all activated abilities of all cards you own in exile with charge \
         counters on them. You may activate each of those abilities only once each turn.",
    );
}

#[test]
fn a_grant_selects_by_a_keyword_of_its_own_layer() {
    catalog("Creatures you control with first strike have double strike.");
    catalog("Other creatures you control with flying have indestructible.");
}

#[test]
fn a_rule_selects_by_toughness_above_power() {
    catalog(
        "Each creature you control with toughness greater than its power assigns combat damage \
         equal to its toughness rather than its power.",
    );
}

#[test]
fn a_set_takes_a_combat_rule_as_a_granted_ability() {
    catalog(
        "Creatures you control with trample have \"You may have this creature assign its combat \
         damage as though it weren't blocked.\"",
    );
}

#[test]
fn a_granted_rule_is_asked_of_its_recipient() {
    // Each rule of a joined quotation is an ability of its own.
    catalog("Creatures you control have \"Enchanted creature gets +1/+1 and has trample.\"");
    catalog(
        "Creatures you control have \"Spells your opponents cast that target this creature cost \
         {2} more to cast.\"",
    );
}

#[test]
fn a_resolving_casting_keyword_is_a_casting_grant() {
    catalog(
        "{T}: Target instant or sorcery card in your graveyard gains flashback until end of \
         turn. The flashback cost is equal to its mana cost.",
    );
}
