//! One frame for each ability kind, and one owner for each body.
use super::NodeCapability;
use super::tests::audit;

/// The capabilities that the printed abilities of a card refuse.
fn refusals(type_line: &str, text: &str) -> Vec<NodeCapability> {
    audit(type_line, text)
        .iter()
        .flat_map(|ability| ability.refusals.iter().map(|refusal| refusal.capability))
        .collect()
}

fn lowers(type_line: &str, text: &str) {
    let found = refusals(type_line, text);
    assert!(found.is_empty(), "{text}: {found:?}");
}

fn refuses(type_line: &str, text: &str, expected: NodeCapability) {
    let found = refusals(type_line, text);
    assert!(found.contains(&expected), "{text}: {found:?}");
}

#[test]
fn a_casting_branch_is_a_condition_around_two_ordinary_bodies() {
    for text in [
        "Kicker {U}\nDestroy target tapped creature. If this spell was kicked, scry 2.",
        "Kicker {4}\nTarget player discards a card. If this spell was kicked, that player discards three cards instead.",
        "Kicker {1}{B}\nDraw two cards. If this spell was kicked, each opponent discards a card.",
    ] {
        lowers("Sorcery", text);
    }
}

/// The targets and the program of each mode of a card that the catalog admits.
fn modes(type_line: &str, text: &str, keywords: &[&str]) -> Vec<(usize, vizier_rules::Program)> {
    let mut source = super::tests::probe_source(type_line, text);
    source.keywords = keywords.iter().map(|&keyword| keyword.to_owned()).collect();
    let rules = crate::default_ruleset().unwrap();
    let card = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source, &rules)
        .expect(text);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
        .abilities
        .iter()
        .find_map(|ability| ability.mode_choice.as_ref())
        .expect("modes")
        .modes
        .iter()
        .map(|mode| {
            let program = catalog.program(mode.program).expect("mode program");
            (mode.targets.len(), program.clone())
        })
        .collect()
}

/// Rules 601.2c and 702.33d: a kicked spell that announces another target has
/// its own form.
#[test]
fn a_casting_branch_that_changes_the_announcement_has_its_own_form() {
    let text = "Kicker {1}{R}\nReturn target creature to its owner's hand. If this spell was kicked, it deals 2 damage to another target creature.";
    lowers("Sorcery", text);
    let forms = modes("Sorcery", text, &["Kicker"]);
    let [(1, plain), (2, kicked)] = forms.as_slice() else {
        panic!("{forms:?}");
    };
    assert_ne!(plain, kicked);
    // A delayed trigger has no form of its own.
    refuses(
        "Sorcery",
        "Kicker {2}\nDestroy target creature. If this spell was kicked, destroy target artifact and draw a card at the beginning of the next turn's upkeep.",
        NodeCapability::Engine("resolution procedure in a casting branch"),
    );
}

#[test]
fn both_casting_branches_may_wait_for_a_choice() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"277757c6-4c4c-4a4c-84f6-4a64fe3b3bfe", "name":"Hypnotic Cloud",
        "layout":"normal", "mana_cost":"{1}{B}", "type_line":"Sorcery", "keywords":["Kicker"],
        "oracle_text":"Kicker {4}\nTarget player discards a card. If this spell was kicked, that player discards three cards instead."
    }))
    .unwrap();
    let card = compiler.compile(&source, &rules).expect("two waiting arms");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked).unwrap();
}

#[test]
fn deck_rules_are_typed_data_of_the_card() {
    for text in [
        "Choose a Background (You can have a Background as a second commander.)",
        "Doctor's companion (You can have two commanders if the other is the Doctor.)",
        "Rulebreaker \u{2014} A deck with this commander can have Angel cards of any color identity and any basic land cards.",
        "Rulebreaker \u{2014} A deck with this commander can have artifact creature and Equipment cards of any color identity and any basic land cards.",
        "Rulebreaker \u{2014} A deck with this commander can have creature cards with mana value 7 or greater of any color identity and any basic land cards.",
        "Rulebreaker \u{2014} A deck with this commander can have any land cards.",
        "Rulebreaker \u{2014} A deck with this commander has no maximum deck size.",
        "A deck can have up to seven cards named Node Probe.",
    ] {
        lowers("Legendary Creature \u{2014} Angel", text);
    }
}

#[test]
fn a_commander_rule_that_changes_the_game_is_refused_by_name() {
    refuses(
        "Legendary Creature \u{2014} Shapeshifter",
        "If Node Probe is your commander, choose a color before the game begins. Node Probe is the chosen color.",
        NodeCapability::Engine("color chosen before the game begins"),
    );
}

#[test]
fn a_triggered_ability_of_any_event_chooses_its_modes() {
    for text in [
        "Landfall \u{2014} Whenever a land you control enters, choose one \u{2014}\n\u{2022} Put a +1/+1 counter on target creature.\n\u{2022} You gain 2 life.",
        "Whenever this creature attacks or blocks, choose one \u{2014}\n\u{2022} You gain 3 life.\n\u{2022} Draw a card.",
        "Whenever you cast a creature spell, choose one \u{2014}\n\u{2022} You gain 2 life.\n\u{2022} Target player mills two cards.",
    ] {
        lowers("Creature \u{2014} Bird", text);
    }
    // The first mode reads the permanent that entered, and no other mode does.
    let text = "Whenever another creature you control enters, choose one \u{2014}\n\u{2022} Destroy that creature.\n\u{2022} Draw a card.";
    lowers("Creature \u{2014} Bird", text);
    let entry = modes("Creature \u{2014} Bird", text, &[]);
    let destroys = vizier_rules::Capability::CoreAction(vizier_rules::ActionKind::DestroyObject);
    let read: Vec<_> = entry
        .iter()
        .map(|(targets, program)| {
            let objects = program
                .parameters
                .iter()
                .filter(|parameter| parameter.value_type == vizier_rules::ValueType::Object)
                .count();
            (
                *targets,
                objects,
                program.required_capabilities.contains(&destroys),
            )
        })
        .collect();
    assert_eq!(read, [(0, 1, true), (0, 0, false)]);
    // A later mode may read the entrant: the catalog checks the capture on
    // the first mode that reads it.
    let reversed = "Whenever another creature you control enters, choose one \u{2014}\n\u{2022} Draw a card.\n\u{2022} Destroy that creature.";
    lowers("Creature \u{2014} Bird", reversed);
    let read: Vec<_> = modes("Creature \u{2014} Bird", reversed, &[])
        .iter()
        .map(|(_, program)| program.required_capabilities.contains(&destroys))
        .collect();
    assert_eq!(read, [false, true]);
    // A choice of no mode has no program that holds the capture.
    refuses(
        "Creature \u{2014} Bird",
        "Whenever another creature you control enters, choose up to one \u{2014}\n\u{2022} Destroy that creature.\n\u{2022} Draw a card.",
        NodeCapability::Engine("modal trigger mode that reads an event value"),
    );
    // A mode cannot keep a number of the event.
    refuses(
        "Creature \u{2014} Bird",
        "Whenever this creature deals combat damage to a player, choose one \u{2014}\n\u{2022} You gain that much life.\n\u{2022} Draw a card.",
        NodeCapability::Engine("modal trigger mode that reads an event value"),
    );
}

#[test]
fn unleash_is_a_supported_keyword_of_a_card() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"763a2d27-52a8-43d9-b649-0f6c0cf87a07", "name":"Rakdos Cackler",
        "layout":"normal", "mana_cost":"{B/R}", "type_line":"Creature \u{2014} Devil",
        "power":"1", "toughness":"1", "keywords":["Unleash"],
        "oracle_text":"Unleash (You may have this creature enter with a +1/+1 counter on it. It can't block as long as it has a +1/+1 counter on it.)"
    }))
    .unwrap();
    let card = compiler.compile(&source, &rules).expect("unleash");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked).unwrap();
}

/// Compile one card of the named type and admit it into a catalog.
fn admits(name: &str, type_line: &str, text: &str) {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = super::tests::probe_source(type_line, text);
    let card = compiler
        .compile(&source, &rules)
        .unwrap_or_else(|refusal| panic!("{name}: {refusal:?}"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked).unwrap();
}

#[test]
fn a_mana_ability_reads_its_source_and_a_stack_ability_adds_mana() {
    for text in [
        "{T}: Add an amount of {G} equal to this creature's power.",
        "{T}: Add {B}{B}{B}{B}. Target opponent gains control of this creature.",
        "When this creature enters, add one mana of any color.",
    ] {
        admits(text, "Creature \u{2014} Elf Druid", text);
    }
}

#[test]
fn a_mana_ability_changes_life_after_it_adds_mana() {
    admits("Artifact", "Artifact", "{T}: Add {C}. You gain 1 life.");
    refuses(
        "Artifact",
        "{T}: You gain 1 life. Add {C}.",
        NodeCapability::Engine("life change in a mana ability"),
    );
}

#[test]
fn otherwise_is_the_negated_condition_and_a_rule_is_its_own_contribution() {
    for (type_line, text) in [
        (
            "Enchantment \u{2014} Aura",
            "Enchant creature\nEnchanted creature gets +1/+2 as long as it's white. Otherwise, it gets -2/-1.",
        ),
        (
            "Creature \u{2014} Horror",
            "Threshold \u{2014} As long as there are seven or more cards in your graveyard, this creature gets +2/+2 and can't block.",
        ),
        (
            "Creature \u{2014} Spirit Avatar",
            "Other creatures have base power and toughness 1/1.",
        ),
        (
            "Enchantment \u{2014} Aura",
            "Enchant creature\nAs long as enchanted creature is legendary, it gets +1/+1 and has ward {1}.",
        ),
    ] {
        admits(text, type_line, text);
    }
}

#[test]
fn a_group_changes_its_creature_type_beside_a_base_size() {
    // The type applies in layer 4 and the size in layer 7b (rule 613).
    admits(
        "group type and size",
        "Enchantment",
        "Each creature is a Treefolk with base power and toughness 0/4.",
    );
    refuses(
        "Enchantment",
        "Each creature is a Treefolk with base power and toughness 0/4 and loses all abilities.",
        NodeCapability::Engine("subtype change of this recipient"),
    );
}

#[test]
fn a_token_mana_ability_without_a_fixed_color_is_an_ordinary_ability() {
    admits(
        "any color token",
        "Sorcery",
        "Create a colorless artifact token named Etherium Cell with \"{T}, Sacrifice this token: Add one mana of any color.\"",
    );
}

#[test]
fn a_spell_has_flash_while_its_condition_holds() {
    admits(
        "conditional flash",
        "Sorcery",
        "You may cast this spell as though it had flash if you control a Faerie.\nDraw a card.",
    );
    refuses(
        "Sorcery",
        "You may cast this spell as though it had flash if it targets a commander.\nDestroy target creature.",
        NodeCapability::Engine("flash that depends on targets"),
    );
}

#[test]
fn a_kind_that_the_engine_cannot_hold_names_its_gap() {
    admits(
        "flash as long as",
        "Sorcery",
        "This spell has flash as long as you control a Merfolk.\nDraw a card.",
    );
    admits(
        "attack limit",
        "Enchantment",
        "No more than two creatures can attack you each combat.",
    );
    refuses(
        "Enchantment",
        "Damage can't be prevented.",
        NodeCapability::Engine("damage that cannot be prevented"),
    );
}

#[test]
fn an_aura_of_a_creature_forbids_an_untapped_creature_target() {
    let text = "Enchant creature\nYou can't choose an untapped creature as this spell's target as you cast it.\nYou control enchanted creature.";
    admits("untapped creature", "Enchantment \u{2014} Aura", text);
    // The card keeps the printed noun, so its rules text prints it again.
    let card = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile(
            &super::tests::probe_source("Enchantment \u{2014} Aura", text),
            &crate::default_ruleset().unwrap(),
        )
        .expect("a compiled Aura");
    assert_eq!(
        card.card.casting_restrictions,
        std::collections::BTreeSet::from([
            crate::CardCastingRestriction::NoUntappedCreatureTargets
        ])
    );
    // The Aura can also target a permanent that is no creature.
    refuses(
        "Enchantment \u{2014} Aura",
        &text.replacen("Enchant creature", "Enchant permanent", 1),
        NodeCapability::Engine("target prohibition but of untapped permanents"),
    );
}
