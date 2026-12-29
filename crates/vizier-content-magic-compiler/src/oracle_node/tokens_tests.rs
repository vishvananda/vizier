use vizier_rules::{Operation, ProposalKind};

/// Compile one card by node lowering and link its catalog.
fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let mut printed = serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-0000000d0001", "name":"Token Probe",
        "layout":"normal", "mana_cost":"{1}", "type_line":type_line, "oracle_text":text
    });
    if type_line.starts_with("Creature") {
        printed["power"] = "2".into();
        printed["toughness"] = "2".into();
    }
    let source: crate::CardSource = serde_json::from_value(printed).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (_, result) = compiler.compile_with_path(&source, &rules);
    let card = result.map_err(|error| format!("{error:?}"))?;
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Ok(card)
}

fn creations(card: &crate::CompiledCard) -> Vec<usize> {
    card.abilities
        .iter()
        .flat_map(|ability| &ability.program.operations)
        .filter_map(|operation| {
            let Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs,
            } = operation
            else {
                return None;
            };
            Some(inputs.len())
        })
        .collect()
}

fn mechanics(card: &crate::CompiledCard) -> Vec<&str> {
    card.tokens
        .iter()
        .flat_map(|token| &token.abilities)
        .map(|ability| ability.mechanic_id.as_str())
        .collect()
}

#[test]
fn several_recipes_of_one_instruction_are_proposals_of_one_program() {
    let card = compile(
        "Sorcery",
        "Create a 1/1 green Snake creature token, a 2/2 green Wolf creature token, and a 3/3 green Elephant creature token.",
    )
    .unwrap();
    assert_eq!(card.tokens.len(), 3);
    assert_eq!(creations(&card), [3, 3, 3]);
}

#[test]
fn a_mechanic_of_a_token_has_the_definitions_its_owner_emits() {
    let card = compile(
        "Creature — Human",
        "Whenever this creature attacks, create a 2/2 red Soldier creature token with firebending 1.",
    )
    .unwrap();
    assert_eq!(mechanics(&card), ["keyword.firebending"]);
    let card = compile(
        "Creature — Insect",
        "When this creature dies, create a 1/1 colorless Phyrexian Mite artifact creature token with toxic 1 and \"This token can't block.\"",
    )
    .unwrap();
    assert_eq!(card.tokens[0].abilities.len(), 2);
    assert_eq!(mechanics(&card)[0], "toxic.combat_damage_poison");
}

#[test]
fn tokens_that_differ_only_in_a_program_have_different_keys() {
    let key = |text: &str| {
        let card = compile("Artifact", text).unwrap();
        crate::token_key::TokenKey::new(&card.tokens[0].spec)
    };
    let artifacts = key(
        "{1}: Create a 0/0 colorless Construct artifact creature token with \"This token gets +1/+1 for each artifact you control.\"",
    );
    let creatures = key(
        "{1}: Create a 0/0 colorless Construct artifact creature token with \"This token gets +1/+1 for each creature you control.\"",
    );
    assert_ne!(artifacts, creatures);
}

#[test]
fn a_vehicle_token_keeps_its_size_and_crew() {
    let card = compile(
        "Sorcery",
        "Create a 3/2 colorless Vehicle artifact token with crew 1.",
    )
    .unwrap();
    assert_eq!(
        (card.tokens[0].spec.power, card.tokens[0].spec.toughness),
        (3, 2)
    );
    assert_eq!(card.tokens[0].abilities.len(), 1);
}

#[test]
fn an_attacker_enters_untapped_unless_the_instruction_says_tapped() {
    let card = compile(
        "Creature — Cat",
        "Whenever this creature attacks, create a 1/1 white Cat Soldier creature token with vigilance that's attacking.",
    )
    .unwrap();
    // Definition, player, count, tapped, attacking.
    assert_eq!(creations(&card), [5]);
}

/// Definition, player, count, tapped, the stated defender and whether that
/// player's planeswalkers serve too (rule 508.4).
#[test]
fn an_attacker_enters_attacking_the_player_that_the_instruction_states() {
    let card = compile(
        "Creature — Beast",
        "Whenever this creature attacks, for each opponent, you create a 2/2 green Boar creature token that's tapped and attacking that opponent.",
    )
    .unwrap();
    // One creation in each visit of the loop over the opponents.
    let visits: Vec<usize> = card.abilities[0]
        .program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ForEach { operations, .. } = operation {
                Some(operations)
            } else {
                None
            }
        })
        .flatten()
        // The visit of an opponent is the branch of that test.
        .flat_map(|operation| {
            if let Operation::If {
                then_operations, ..
            } = operation
            {
                then_operations.as_slice()
            } else {
                std::slice::from_ref(operation)
            }
        })
        .filter_map(|operation| {
            if let Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs,
            } = operation
            {
                Some(inputs.len())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(visits, [6]);
    // Without a stated defender each creation would ask on its own record.
    let error = compile(
        "Creature — Beast",
        "Whenever this creature attacks, create a 1/1 white Soldier creature token and a 2/2 green Boar creature token that are tapped and attacking.",
    )
    .unwrap_err();
    assert!(
        error.contains("several creations of attacking tokens"),
        "{error}"
    );
}

#[test]
fn a_blocking_entry_lowers_and_a_named_token_is_made() {
    let blocking = "Whenever this creature blocks a creature, create a 1/1 white Cat Soldier creature token with vigilance that's blocking that creature.";
    compile("Creature — Beast", blocking).unwrap();
    // Rule 111.11: the name alone means the card of that name, which the
    // linker takes into the pack.
    let card = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile(
            &super::tests::probe_source(
                "Creature — Elf",
                "Whenever this creature attacks, create a Tarmogoyf token.",
            ),
            &crate::default_ruleset().unwrap(),
        )
        .unwrap();
    assert_eq!(
        card.named_conjure_dependencies().collect::<Vec<_>>(),
        ["Tarmogoyf"]
    );
}

#[test]
fn a_copy_of_each_member_of_a_set_is_one_proposal() {
    let card = compile(
        "Sorcery",
        "For each creature you control, create a token that's a copy of that creature.",
    )
    .unwrap();
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateTokenCopy,
                    inputs,
                } if inputs[0].value_type == vizier_rules::ValueType::ObjectSet
            ))
    );
    // A token may be an Aura. Its host is chosen as it enters (rule 303.4f).
    compile(
        "Sorcery",
        "For each token you control, create a token that's a copy of that permanent.",
    )
    .unwrap();
}

#[test]
fn replacing_creature_types_on_a_copy_preserves_the_card_types() {
    use super::context::Lowering;
    use oracle_ir_grammar::model::{
        ir,
        mtg_types::{CreatureType, SubType},
    };
    use vizier_content_magic::token_copy_program::CopyChange;

    let replacement = ir::CopyException::Subtypes(ir::SubtypeEdit::Replace(
        ir::SubtypeReplacement::Creature(vec![CreatureType::Alien, CreatureType::AssemblyWorker]),
    ));
    let addition = ir::CopyException::Subtypes(ir::SubtypeEdit::Add(vec![SubType::Alien]));
    for (change, action, types) in [
        (
            replacement,
            CopyChange::SetCreatureTypes,
            vec!["Alien", "Assembly-Worker"],
        ),
        (addition, CopyChange::AddCreatureTypes, vec!["Alien"]),
    ] {
        let mut definition = crate::compiler_token_copy::creature_copy_token();
        let original = definition.permanent_types.clone();
        let mut lowering = Lowering::default();
        assert!(
            super::tokens::copy::apply_exceptions(&mut lowering, &mut definition, &[change])
                .is_ok()
        );
        assert_eq!(definition.copy_changes, [action]);
        assert_eq!(definition.permanent_types, original);
        assert_eq!(definition.subtypes, types);
    }
}

#[test]
fn a_copy_exception_with_another_subtype_names_its_engine_gap() {
    use super::context::{Lowering, NodeCapability};
    use oracle_ir_grammar::model::{ir, mtg_types::SubType};
    // A set type replaces creature types, and Food is an artifact type.
    let exceptions = [ir::CopyException::SetTypes {
        card_types: vec![oracle_ir_grammar::model::mtg_types::CardType::Creature],
        subtypes: vec![SubType::Food],
    }];
    let mut lowering = Lowering::default();
    let mut definition = crate::compiler_token_copy::creature_copy_token();
    assert!(
        super::tokens::copy::apply_exceptions(&mut lowering, &mut definition, &exceptions).is_err()
    );
    let capabilities: Vec<_> = lowering
        .into_refusals()
        .into_iter()
        .map(|refusal| refusal.capability)
        .collect();
    assert_eq!(
        capabilities,
        [NodeCapability::Engine(
            "copy that adds a subtype of another card type"
        )]
    );
}

#[test]
fn each_saga_chapter_quotes_the_text_of_its_own_token() {
    let card = compile(
        "Enchantment \u{2014} Saga",
        "I \u{2014} Create a 1/1 white Human creature token with \"This token can't block.\"\nII \u{2014} Create a 2/2 white Horse creature token with \"This token can't be blocked.\"\nIII \u{2014} Draw a card.",
    )
    .unwrap();
    assert_eq!(card.tokens.len(), 2);
    assert!(card.tokens.iter().all(|token| token.abilities.len() == 1));
}

#[test]
fn decayed_is_a_block_restriction_and_a_scheduled_sacrifice() {
    let token = compile(
        "Sorcery",
        "Create two 2/2 black Zombie creature tokens with decayed.",
    )
    .unwrap();
    assert_eq!(mechanics(&token)[0], "keyword.decayed");
    assert!(mechanics(&token).contains(&"combat.cant_block"));
    let card = compile("Creature \u{2014} Zombie", "Decayed").unwrap();
    let intrinsic = card
        .abilities
        .iter()
        .filter(|ability| ability.intrinsic)
        .map(|ability| ability.mechanic_id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(intrinsic, ["keyword.decayed", "combat.cant_block"]);
    assert_eq!(card.abilities.len(), 3);
}

#[test]
fn a_copy_of_a_chosen_object_suspends_for_the_choice() {
    let card = compile(
        "Sorcery",
        "Create a token that's a copy of a creature you control.",
    )
    .unwrap();
    let operations = &card.abilities[0].program.operations;
    assert!(operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: vizier_rules::ActionKind::ObjectSelection,
            ..
        }
    )));
    assert!(operations.iter().any(|operation| matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::CreateTokenCopy,
            ..
        }
    )));
}

#[test]
fn a_role_attaches_to_the_object_that_a_move_returned() {
    let card = compile(
        "Sorcery",
        "Return target creature card with mana value 3 or less from your graveyard to the battlefield. Create a Young Hero Role token attached to it.",
    )
    .unwrap();
    assert_eq!(card.tokens.len(), 1);
    assert_eq!(card.tokens[0].spec.subtypes, ["Aura", "Role"]);
}

#[test]
fn a_copy_of_an_object_that_can_be_an_aura_lowers() {
    compile(
        "Sorcery",
        "Gain control of target creature with mana value 3 or less. Create a token that's a copy of that creature.",
    )
    .unwrap();
    compile(
        "Creature \u{2014} Phyrexian",
        "Whenever this creature attacks, create a token that's a copy of this creature.",
    )
    .unwrap();
    // A permanent can be an Aura, whose token takes a host (rule 303.4f).
    compile(
        "Sorcery",
        "Create a token that's a copy of target permanent.",
    )
    .unwrap();
}
