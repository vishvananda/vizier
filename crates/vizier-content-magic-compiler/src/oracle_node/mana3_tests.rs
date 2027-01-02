//! Mana: each case states the accepted reading and a near reading that still
//! has no engine part.
use super::context::NodeCapability;
use super::tests::{audit, probe_source};
use vizier_rules::{IntegerComparison, Operation};

fn lowers(type_line: &str, text: &str) {
    let audits = audit(type_line, text);
    assert!(
        audits.iter().all(|audit| audit.lowered.is_some()),
        "{text}: {:?}",
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .collect::<Vec<_>>()
    );
}

fn refuses(type_line: &str, text: &str, gap: &'static str) {
    let audits = audit(type_line, text);
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.capability == NodeCapability::Engine(gap)),
        "{text}: {:?}",
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_resolving_effect_names_one_of_some_colors() {
    lowers("Sorcery", "Add {R} or {G}.\nDraw a card.");
    lowers(
        "Sorcery",
        "Add two mana in any combination of {R} and/or {G}.",
    );
    lowers(
        "Creature \u{2014} Elf",
        "When this creature enters, add {W}, {U}, or {B}.",
    );
}

#[test]
fn a_computed_number_of_separate_choices_states_how_many_are_of_each_color() {
    lowers(
        "Sorcery",
        "Add X mana in any combination of {R} and/or {G}, where X is the number of creatures you control.",
    );
    lowers(
        "Sorcery",
        "Add X mana in any combination of {R}, {G}, and/or {U}, where X is the number of creatures you control.",
    );
    lowers(
        "Sorcery",
        "Add X mana in any combination of colors, where X is the number of creatures you control.",
    );
}

#[test]
fn a_computed_number_of_one_kind_needs_no_choice() {
    lowers("Sorcery", "Add {C}{C} for each creature you control.");
}

#[test]
fn an_activation_that_uses_the_stack_chooses_as_it_resolves() {
    // A card moves from the library, so this is no mana ability (rule 605.1a).
    lowers(
        "Creature \u{2014} Wizard",
        "{T}, Mill a card: Add one mana of any color.",
    );
    lowers("Artifact", "{T}: Add one mana of any color. Draw a card.");
}

#[test]
fn a_mana_trigger_offers_any_color_or_counts_one_kind() {
    lowers(
        "Enchantment \u{2014} Aura",
        "Enchant land\nWhenever enchanted land is tapped for mana, its controller adds an additional one mana of any color.",
    );
    lowers(
        "Enchantment \u{2014} Aura",
        "Enchant land\nWhenever enchanted land is tapped for mana, its controller adds an additional {G}{G}.",
    );
    lowers(
        "Enchantment \u{2014} Aura",
        "Enchant land\nWhenever enchanted land is tapped for mana, its controller adds an additional {G} for each Elf on the battlefield.",
    );
    // One answer names one kind.
    refuses(
        "Enchantment \u{2014} Aura",
        "Enchant land\nWhenever enchanted land is tapped for mana, its controller adds an additional two mana in any combination of colors.",
        "several color choices in one mana trigger",
    );
}

#[test]
fn a_mana_ability_does_its_other_effects_after_it_adds_mana() {
    lowers(
        "Land",
        "{T}: Add {U}. Remove a time counter from this land.",
    );
    lowers(
        "Land",
        "{T}: Add {B}. This land deals 1 damage to you if you don't control an Ogre.",
    );
    lowers(
        "Creature \u{2014} Mutant",
        "{T}: Add {G}. If you control another Mutant, you gain 1 life.",
    );
}

#[test]
fn a_depletion_test_after_a_counter_cost_reads_the_count_before_it() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = probe_source(
        "Land",
        "{T}, Remove a depletion counter from this land: Add {G}{G}. If there are no depletion counters on this land, sacrifice it.",
    );
    let card = compiler.compile(&source, &rules).unwrap();
    let operations = &card.abilities[0].program.operations;
    // A mana program runs before its cost is paid (rule 605.3b). The land has
    // no counter after the cost when it has one before it.
    assert!(
        operations.iter().any(|operation| matches!(
            operation,
            Operation::SelectMatching {
                predicate: vizier_rules::ObjectPredicate::CounterCount {
                    kind: Some(vizier_rules::CounterKind::Depletion),
                    comparison: IntegerComparison::Equal,
                    value: 1,
                },
                ..
            }
        )),
        "{operations:?}"
    );
    // Another counter than the removed one says nothing of the removal.
    refuses(
        "Land",
        "{T}, Remove a depletion counter from this land: Add {G}{G}. If there are no charge counters on this land, sacrifice it.",
        "object test after an effect of a mana ability",
    );
}

#[test]
fn an_intervening_if_reads_the_mana_spent_on_the_cast_spell() {
    lowers(
        "Creature \u{2014} Fish",
        "Whenever you cast a noncreature spell, if at least four mana was spent to cast it, draw a card.",
    );
    lowers(
        "Artifact",
        "Whenever a player casts a spell, if no mana was spent to cast it, you gain 1 life.",
    );
}

#[test]
fn kept_mana_can_carry_a_use_or_end_with_combat() {
    lowers(
        "Artifact Creature \u{2014} Golem",
        "At the beginning of your upkeep, add {C} for each artifact you control. This mana can't be spent to cast nonartifact spells. Until end of turn, you don't lose this mana as steps and phases end.",
    );
    lowers(
        "Creature \u{2014} Avatar",
        "Whenever this creature attacks, add {R}{R}. Until end of combat, you don't lose this mana as steps end.",
    );
    // Outside an attack the combat that ends can be a later one.
    refuses(
        "Creature \u{2014} Avatar",
        "At the beginning of your upkeep, add {R}{R}. Until end of combat, you don't lose this mana as steps end.",
        "restricted mana that stays past its step",
    );
}

/// The catalog admission of the pack reads the traits, the captures and the
/// program of each ability together.
#[test]
fn an_immediate_mana_trigger_reaches_the_pack() {
    for source in [
        r#"{"oracle_id":"cf14d4e5-5965-45ad-97f7-26facf2884b5","name":"Fertile Ground","layout":"normal","mana_cost":"{1}{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nWhenever enchanted land is tapped for mana, its controller adds an additional one mana of any color.","keywords":["Enchant"]}"#,
        r#"{"oracle_id":"5ffed544-1656-4753-ac8f-ad8fb4442c7f","name":"Snowfall","layout":"normal","mana_cost":"{2}{U}","type_line":"Enchantment","oracle_text":"Cumulative upkeep {U} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nWhenever an Island is tapped for mana, its controller may add an additional {U}. If that Island is snow, its controller may add an additional {U}{U} instead. Spend this mana only to pay cumulative upkeep costs.","keywords":["Cumulative upkeep"]}"#,
    ] {
        let source: crate::CardSource = serde_json::from_str(source).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let card = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile(&source, &rules)
            .unwrap();
        let mana_triggers = card
            .abilities
            .iter()
            .filter(|ability| ability.spec.trigger.is_some())
            .filter(|ability| {
                ability.program.required_capabilities.iter().any(|used| {
                    matches!(
                        used,
                        vizier_rules::Capability::CoreAction(
                            vizier_rules::ActionKind::AddResource
                                | vizier_rules::ActionKind::ProduceColoredMana
                        )
                    )
                })
            })
            .count();
        assert_eq!(mana_triggers, 1);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn a_mana_ability_counts_devotion_to_the_color_it_names() {
    lowers(
        "Legendary Land",
        "{T}: Add {C}.\n{2}, {T}: Choose a color. Add an amount of mana of that color equal to your devotion to that color.",
    );
}

#[test]
fn a_mana_ability_tests_your_permanents_after_it_adds_mana() {
    lowers(
        "Creature \u{2014} Mutant",
        "{T}: Add {G}. If you control another Mutant, you gain 1 life.",
    );
}

#[test]
fn a_color_of_your_objects_is_one_mana_choice() {
    lowers(
        "Land",
        "{T}: Choose a color of a permanent you control. Add one mana of that color.",
    );
}

#[test]
fn a_spells_own_reduction_may_remove_colored_mana() {
    lowers(
        "Instant",
        "This spell costs {U} less to cast if an opponent cast two or more spells this turn.\nCounter target spell.",
    );
    lowers(
        "Creature \u{2014} Hydra",
        "This spell costs {G} less to cast for each green creature you control.\nTrample",
    );
}

#[test]
fn a_sacrificed_creatures_mana_value_makes_restricted_mana_too() {
    lowers(
        "Creature \u{2014} Goblin",
        "{T}, Sacrifice an artifact: Add an amount of {R} equal to the sacrificed artifact's mana value. Spend this mana only to cast artifact spells or activate abilities of artifacts.",
    );
    lowers(
        "Artifact Creature \u{2014} Necron",
        "{T}, Sacrifice another creature: Add an amount of {B} equal to the sacrificed creature's mana value.",
    );
}

#[test]
fn a_depletion_land_is_sacrificed_after_its_last_counter() {
    lowers(
        "Land",
        "This land enters tapped with two depletion counters on it.\n{T}, Remove a depletion counter from this land: Add {G}{G}. If there are no depletion counters on this land, sacrifice it.",
    );
    lowers(
        "Land",
        "This land enters with three mining counters on it.\n{T}, Remove a mining counter from this land: Add one mana of any color. If there are no mining counters on this land, sacrifice it.",
    );
}

#[test]
fn the_colors_of_the_linked_exiled_cards_are_one_mana_choice() {
    lowers(
        "Artifact",
        "Imprint \u{2014} When this artifact enters, you may exile a nonartifact, nonland card from your hand.\n{T}: Add one mana of any of the exiled card's colors.",
    );
    lowers(
        "Land \u{2014} Cave",
        "This land enters tapped.\nWhen this land enters, exile up to three target cards from graveyards.\n{T}: Add {C}.\n{T}: Add one mana of any of the exiled cards' colors.",
    );
}

#[test]
fn removed_counters_and_one_more_are_that_much_mana() {
    lowers(
        "Artifact",
        "{1}, {T}: Put a charge counter on this artifact.\n{T}, Remove X charge counters from this artifact: Add an amount of {C} equal to X plus one.",
    );
}

#[test]
fn a_commander_color_is_one_mana_choice() {
    lowers(
        "Land",
        "{T}: Add one mana of any color in your commander's color identity.",
    );
}

#[test]
fn entry_counters_read_the_mana_spent_on_the_entering_spell() {
    lowers(
        "Creature \u{2014} Plant",
        "Converge \u{2014} This creature enters with two +1/+1 counters on it for each color of mana spent to cast it.",
    );
    lowers(
        "Creature \u{2014} Treefolk",
        "This creature enters with a number of +1/+1 counters on it equal to the amount of mana spent to cast it.",
    );
}

#[test]
fn an_activation_divides_a_computed_amount_among_the_colors() {
    let divided = |oracle: &str| {
        let source = crate::oracle_node::tests::probe_source("Creature \u{2014} Druid", oracle);
        let card = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source, &crate::default_ruleset().unwrap())
            .1
            .unwrap();
        vizier_content_magic::mana_combination(&card.abilities[0].program)
    };
    assert!(divided(
        "{T}: Add X mana in any combination of colors, where X is the number of creatures you control."
    ));
    assert!(!divided(
        "{T}: Add X mana of any one color, where X is the number of creatures you control."
    ));
    lowers(
        "Creature \u{2014} Druid",
        "{T}: Add X mana in any combination of {G} and/or {W}, where X is the number of creatures you control.",
    );
    // Each division states the number of counters that it removes.
    lowers(
        "Land",
        "{1}, Remove X storage counters from this land: Add X mana in any combination of {G} and/or {W}.",
    );
    // A payment could use a source without a tap or a mana cost without end.
    let audits = audit(
        "Land",
        "Remove X storage counters from this land: Add X mana in any combination of {G} and/or {W}.",
    );
    assert!(audits.iter().any(|audit| audit.lowered.is_none()));
}
