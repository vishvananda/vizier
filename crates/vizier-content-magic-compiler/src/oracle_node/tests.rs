use super::{AbilityAudit, NodeCapability, PathStep};
use crate::gather::Gather as _;

/// Read a single-face card through the bundled grammar and audit its nodes.
pub(super) fn audit(type_line: &str, oracle_text: &str) -> Vec<AbilityAudit> {
    let source = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f001",
        "name": "Node Probe",
        "layout": "normal",
        "mana_cost": "{1}",
        "type_line": type_line,
        "oracle_text": oracle_text,
        "power": type_line.contains("Creature").then_some("1"),
        "toughness": type_line.contains("Creature").then_some("1"),
        "keywords": [],
    }))
    .expect("card source");
    crate::OracleGrammarCompiler::shared()
        .expect("bundled grammar")
        .audit_nodes(&source)
        .expect("readable faces")
}

#[test]
fn audit_names_each_refused_ability_and_the_forms_beneath_it() {
    // A modified permanent is a fact of the battlefield, not of the source's
    // characteristics (rule 700.9).
    let audits = audit("Creature — Bird", "Protection from modified creatures");
    let [ability] = audits.as_slice() else {
        panic!("one ability: {audits:?}");
    };
    assert_eq!((ability.face, ability.ordinal), (0, 0));
    let [refusal] = ability.refusals.as_slice() else {
        panic!("one refusal: {ability:?}");
    };
    assert_eq!(refusal.form, "ObjectFilter::AllOf");
    assert_eq!(
        refusal.capability,
        NodeCapability::Engine("a protection quality reads only the characteristics of its source")
    );
    assert_eq!(
        refusal.path.to_string(),
        "abilities[0].Keyword.Protection.filter"
    );
    assert!(ability.lowered.is_none());
}

#[test]
fn presentation_is_transparent_to_the_refusal_path() {
    let audits = audit(
        "Creature — Elemental",
        "Landfall — Whenever you lose life, target opponent loses that much life.",
    );
    let refusal = &audits[0].refusals[0];
    assert_eq!(refusal.form, "Ability::Triggered", "{audits:?}");
    assert_eq!(
        refusal.capability,
        NodeCapability::Binding("life lost event amount")
    );
    assert!(
        refusal.path.0.ends_with(&[PathStep::Field("ability")]),
        "{audits:?}"
    );
}

#[test]
fn audit_continues_past_the_first_refused_ability() {
    let audits = audit(
        "Creature — Bird",
        "Protection from modified creatures\nWhenever you lose life, target opponent loses that much life.",
    );
    assert_eq!(audits.len(), 2);
    assert!(audits.iter().all(|ability| !ability.admitted()));
}

/// Protection from everything is protection from each object (rule 702.16j).
#[test]
fn protection_from_everything_is_a_quality_that_each_source_has() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = probe_source("Creature — Bird", "Protection from everything");
    let card = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile(&source, &ruleset)
        .expect("protection from everything");
    let [ability] = card.abilities.as_slice() else {
        panic!("one ability: {:?}", card.abilities);
    };
    assert_eq!(
        ability.program.operations,
        [
            vizier_rules::Operation::EmitProtection {
                quality: vizier_rules::ObjectPredicate::All(Vec::new()),
                inputs: Vec::new(),
            },
            vizier_rules::Operation::Return,
        ]
    );
}

/// These spells compile through node lowering and render their Oracle text.
#[test]
fn simple_spells_compile_through_node_lowering() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (type_line, text) in [
        ("Sorcery", "Target player draws two cards and loses 2 life."),
        ("Instant", "Node Probe deals 3 damage to any target."),
        ("Sorcery", "Draw two cards."),
        (
            "Instant",
            "Destroy target creature. It can't be regenerated.",
        ),
        ("Instant", "Destroy target artifact or enchantment."),
        ("Instant", "Return target creature to its owner's hand."),
        ("Instant", "Exile target creature."),
        (
            "Sorcery",
            "Put target creature on top of its owner's library.",
        ),
        (
            "Instant",
            "Put target creature on the bottom of its owner's library.",
        ),
        ("Instant", "Tap target creature."),
        ("Instant", "Untap target land."),
        ("Instant", "Counter target spell."),
        ("Instant", "Put a +1/+1 counter on target creature."),
        ("Sorcery", "Put two -1/-1 counters on target creature."),
        ("Sorcery", "Put a flying counter on target creature."),
        ("Sorcery", "Target player gets two poison counters."),
        (
            "Instant",
            "Destroy target creature. Its controller gains 3 life.",
        ),
    ] {
        let compiled = crate::OracleGrammarCompiler::shared()
            .expect("grammar")
            .compile(&probe_source(type_line, text), &ruleset)
            .unwrap_or_else(|coverage| panic!("{text}: {:?}", coverage.diagnostics));
        let [ability] = compiled.abilities.as_slice() else {
            panic!("one ability");
        };
        assert_eq!(ability.mechanic_id, "oracle.spell", "{text}");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("card ruleset");
        linked.verify(&ability.program).expect("verifies");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).expect("text"), text);
    }
}

#[test]
fn a_targeted_draw_and_life_loss_emits_one_validation_and_two_proposals() {
    let audits = audit("Sorcery", "Target player draws two cards and loses 2 life.");
    let Some(super::NodeAbility::Spell(spell)) = &audits[0].lowered else {
        panic!("{:?}", audits[0].refusals);
    };
    assert_eq!(
        shape(&spell.program),
        ["validate 1", "int 2", "draw", "int -2", "life", "return"]
    );
}

#[test]
fn a_move_names_the_owned_region_and_the_controller() {
    use vizier_rules::{Operation, QueryKind, RegionKind};
    for (text, kind, owned) in [
        (
            "Return target creature to its owner's hand.",
            RegionKind::Hand,
            true,
        ),
        ("Exile target creature.", RegionKind::Exile, false),
        (
            "Put target creature on top of its owner's library.",
            RegionKind::Library,
            true,
        ),
    ] {
        let audits = audit("Instant", text);
        let Some(super::NodeAbility::Spell(spell)) = &audits[0].lowered else {
            panic!("{text}: {:?}", audits[0].refusals);
        };
        let operations = &spell.program.operations;
        let queried = operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::Query {
                    kind: QueryKind::Owner,
                    ..
                }
            )
        });
        assert_eq!(queried, owned, "{text}");
        assert!(operations.iter().any(|operation| matches!(
            operation,
            Operation::ResolveRegion { kind: region, owner, .. }
                if *region == kind && owner.is_some() == owned
        )));
        assert_eq!(
            shape(&spell.program).last().map(String::as_str),
            Some("return")
        );
        assert!(shape(&spell.program).contains(&"propose ZoneMove".to_owned()));
    }
}

/// A short name for each operation of a program; other operations print
/// in full.
fn shape(program: &vizier_rules::Program) -> Vec<String> {
    use vizier_rules::{Operation, ProposalKind};
    program
        .operations
        .iter()
        .map(|operation| {
            if let Operation::ValidateTarget { target_spec, .. } = operation {
                format!("validate {target_spec}")
            } else if let Operation::ConstInt { value, .. } = operation {
                format!("int {value}")
            } else if let Operation::ProposeEvent { kind, .. } = operation {
                if *kind == ProposalKind::Draw {
                    "draw".to_owned()
                } else if *kind == ProposalKind::LifeChange {
                    "life".to_owned()
                } else {
                    format!("propose {kind:?}")
                }
            } else if matches!(operation, Operation::ConstBool { .. }) {
                "bool".to_owned()
            } else if let Operation::ApplyAction { kind, .. } = operation
                && *kind == vizier_rules::ActionKind::DestroyObject
            {
                "destroy".to_owned()
            } else if matches!(operation, Operation::Return) {
                "return".to_owned()
            } else {
                format!("{operation:?}")
            }
        })
        .collect()
}

#[test]
fn a_refused_operand_names_its_own_node() {
    let chosen = audit("Sorcery", "Each player discards a card.");
    assert!(chosen[0].refusals.is_empty(), "{chosen:?}");
    // Only a printed number draws at random from several hands.
    let audits = audit("Sorcery", "Each player discards X cards at random.");
    let refusal = &audits[0].refusals[0];
    assert_eq!(refusal.form, "PlayerSet::All", "{audits:?}");
    assert_eq!(
        refusal.path.to_string(),
        "abilities[0].body.instructions[0].operation.players"
    );
}

/// Rule 701.9b: the game selects the card. Each player in turn order draws
/// one selection from their own hand.
#[test]
fn each_player_discards_at_random_from_their_own_hand() {
    use vizier_rules::{ActionKind, Operation, SelectorKind};
    let ruleset = crate::default_ruleset().unwrap();
    let card = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile(
            &probe_source("Sorcery", "Each player discards a card at random."),
            &ruleset,
        )
        .expect("compiles");
    let program = &card.abilities[0].program;
    let [
        Operation::ConstInt {
            out: count,
            value: 1,
        },
        Operation::Select {
            out: order,
            selector: SelectorKind::PlayersInTurnOrder,
            ..
        },
        Operation::ForEach {
            collection,
            item,
            operations,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        panic!("{program:?}")
    };
    assert_eq!(collection, order);
    assert!(
        matches!(operations.as_slice(), [Operation::ApplyAction {
            kind: ActionKind::DiscardRandom,
            inputs,
            ..
        }] if inputs.as_slice() == [*item, *count]),
        "{program:?}"
    );
}

pub(super) fn probe_source(type_line: &str, oracle_text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f001",
        "name": "Node Probe",
        "layout": "normal",
        "mana_cost": "{1}",
        "type_line": type_line,
        "oracle_text": oracle_text,
        "keywords": [],
    }))
    .expect("card source")
}

/// A node-lowered card keeps its template through the cardpack artifact.
#[test]
fn display_templates_round_trip_through_the_cardpack() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let text = "Node Probe deals 3 damage to any target.";
    let compiled = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile(&probe_source("Instant", text), &ruleset)
        .expect("compiles");
    let bytes = crate::artifact::encode_structured_fixture_artifact(vec![compiled], &ruleset)
        .expect("artifact");
    let pack = crate::load_cardpack(&bytes).expect("loads");
    let ability = pack.catalog.abilities.iter().next().expect("one ability");
    assert!(ability.display.is_some());
    let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert_eq!(rendered.plain_text(&pack.catalog).expect("text"), text);
}

#[test]
fn a_counter_placement_names_the_engine_counter_kind() {
    for (text, amount, kind) in [
        (
            "Put a +1/+1 counter on target creature.",
            1,
            vizier_rules::CounterKind::PlusOnePlusOne,
        ),
        (
            "Put two -1/-1 counters on target creature.",
            2,
            vizier_rules::CounterKind::MinusOneMinusOne,
        ),
        (
            "Put three time counters on target permanent.",
            3,
            vizier_rules::CounterKind::Time,
        ),
        (
            "Put a flying counter on target creature.",
            1,
            vizier_rules::CounterKind::Flying,
        ),
    ] {
        let audits = audit("Sorcery", text);
        let Some(super::NodeAbility::Spell(spell)) = &audits[0].lowered else {
            panic!("{text}: {:?}", audits[0].refusals);
        };
        assert_eq!(
            shape(&spell.program),
            [
                "validate 1".to_owned(),
                format!("int {amount}"),
                format!("int {}", kind.runtime_tag()),
                "propose CounterChange".to_owned(),
                "return".to_owned(),
            ],
            "{text}"
        );
    }
}

/// Counter placement validates the announced target and uses its typed
/// counter kind and amount in the proposal.
#[test]
fn counter_placements_use_the_announced_target_and_counter_kind() {
    use vizier_rules::{CounterKind, Operation, ProposalKind, ValueType};
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    for (text, amount, kind) in [
        (
            "Put a +1/+1 counter on target creature.",
            1,
            CounterKind::PlusOnePlusOne,
        ),
        (
            "Put two -1/-1 counters on target creature.",
            2,
            CounterKind::MinusOneMinusOne,
        ),
    ] {
        let source = probe_source("Instant", text);
        let node = compiler.compile(&source, &ruleset).expect("node lowering");
        let program = &node.abilities[0].program;
        let [target] = program.parameters.as_slice() else {
            panic!("{text}: {:?}", program.parameters);
        };
        assert_eq!(target.value_type, ValueType::Target);
        let [
            Operation::ValidateTarget {
                target: validated,
                target_spec: 1,
            },
            Operation::ConstInt { out: count, value },
            Operation::ConstInt {
                out: counter,
                value: tag,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            panic!("{text}: {:?}", program.operations);
        };
        assert_eq!(validated, target, "{text}");
        assert_eq!(*value, amount, "{text}");
        assert_eq!(*tag, kind.runtime_tag(), "{text}");
        assert_eq!(inputs, &vec![*target, *counter, *count], "{text}");
    }
}

/// "Its controller" reads the target object before the body's first
/// effect, so it reads the creature as it last existed (rule 608.2h).
#[test]
fn a_controller_reference_queries_the_target_object() {
    use vizier_rules::{Operation, QueryKind, ValueType};
    for text in [
        "Destroy target creature. Its controller gains 3 life.",
        "Exile target creature. Its controller draws a card.",
    ] {
        let audits = audit("Instant", text);
        let Some(super::NodeAbility::Spell(spell)) = &audits[0].lowered else {
            panic!("{text}: {:?}", audits[0].refusals);
        };
        let target = spell.program.parameters[0];
        assert_eq!(target.value_type, ValueType::Target);
        let operations = &spell.program.operations;
        assert!(matches!(operations[0], Operation::ValidateTarget { .. }));
        assert!(
            matches!(
                &operations[1],
                Operation::Query { kind: QueryKind::TargetController, inputs, out }
                    if inputs == &[target] && out.value_type == ValueType::Player
            ),
            "{text}: {operations:?}"
        );
    }
}

/// Tapped tokens carry the tapped entry in their definition and in the
/// proposal's fourth input.
#[test]
fn tapped_tokens_enter_tapped() {
    use vizier_rules::{Operation, ProposalKind};
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let source = probe_source("Sorcery", "Create a tapped 3/3 green Beast creature token.");
    let node = compiler.compile(&source, &ruleset).expect("node lowering");
    let operations = &node.abilities[0].program.operations;
    let Some(Operation::ProposeEvent {
        kind: ProposalKind::CreateToken,
        inputs,
    }) = operations
        .iter()
        .find(|operation| matches!(operation, Operation::ProposeEvent { .. }))
    else {
        panic!("{operations:?}");
    };
    assert!(operations.contains(&Operation::ConstBool {
        out: inputs[3],
        value: true
    }));
}

/// A player other than the controller creates the tokens.
#[test]
fn a_target_player_creates_the_tokens() {
    use vizier_rules::{Operation, ProposalKind};
    let audits = audit(
        "Sorcery",
        "Target player creates a 2/2 black Zombie creature token.",
    );
    let Some(super::NodeAbility::Spell(spell)) = &audits[0].lowered else {
        panic!("{:?}", audits[0].refusals);
    };
    let player = spell.program.parameters[0];
    assert!(spell.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ProposeEvent { kind: ProposalKind::CreateToken, inputs }
            if inputs[1] == player
    )));
    assert_eq!(spell.tokens.len(), 1);
    assert_eq!(spell.tokens[0].name, "Zombie Token");
}

#[test]
fn token_block_restriction_is_owned_by_the_created_token() {
    let audits = audit(
        "Sorcery",
        "Create a 1/1 white Spirit creature token with \"This creature can't block.\"",
    );
    let Some(super::NodeAbility::Spell(spell)) = &audits[0].lowered else {
        panic!("{:?}", audits[0].refusals);
    };
    assert_eq!(spell.tokens.len(), 1);
    assert_eq!(
        spell.tokens[0].abilities,
        [crate::compiler_static::source_cant_block().0]
    );
}

#[test]
fn attributed_token_abilities_and_mixed_batches() {
    let text = r#"Create a 1/1 white Spirit creature token with "{T}: Draw a card.""#;
    let audits = audit("Sorcery", text);
    assert!(audits[0].admitted(), "{:?}", audits[0].refusals);
    let audits = audit(
        "Sorcery",
        "Create a 1/1 white Soldier creature token and a 1/1 red Goblin creature token.",
    );
    let Some(super::NodeAbility::Spell(spell)) = &audits[0].lowered else {
        panic!("{:?}", audits[0].refusals);
    };
    assert_eq!(spell.tokens.len(), 2);
}

#[test]
fn the_controller_mills_and_discards_its_own_cards() {
    use vizier_rules::{ActionKind, Operation, RegionKind};
    let audits = audit("Sorcery", "Mill two cards.");
    let Some(super::NodeAbility::Spell(spell)) = &audits[0].lowered else {
        panic!("{:?}", audits[0].refusals);
    };
    let controller = spell.program.parameters[0];
    for kind in [RegionKind::Library, RegionKind::Graveyard] {
        assert!(spell.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ResolveRegion { kind: region, owner: Some(owner), .. }
                if *region == kind && *owner == controller
        )));
    }
    let audits = audit("Sorcery", "Discard a card.");
    let Some(super::NodeAbility::Spell(spell)) = &audits[0].lowered else {
        panic!("{:?}", audits[0].refusals);
    };
    let controller = spell.program.parameters[0];
    assert!(spell.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::DiscardChosen,
            inputs,
            continuation_slot: Some(0),
            ..
        } if inputs[..] == [controller, controller]
    )));
}

/// A chosen discard waits for its player's decision. The engine resumes it
/// only in the programs it stages, so a discard inside a sequence of
/// other effects is refused at the body.
#[test]
fn a_decision_inside_a_sequence_follows_completed_effects() {
    let audits = audit(
        "Instant",
        "You gain 2 life. Draw two cards, then discard a card.",
    );
    assert!(audits[0].admitted(), "{:?}", audits[0].refusals);
    let audits = audit("Instant", "Target player mills two cards. Draw a card.");
    assert!(audits[0].admitted(), "{:?}", audits[0].refusals);
}

/// The instruction evaluator commits each effect in printed order, so a
/// random discard can follow a draw (rule 608.2c).
#[test]
fn a_random_discard_follows_a_draw() {
    let audits = audit(
        "Sorcery",
        "Draw four cards, then discard three cards at random.",
    );
    assert!(audits[0].admitted(), "{:?}", audits[0].refusals);
    assert!(
        audit(
            "Sorcery",
            "Target player discards a card at random. Draw a card."
        )[0]
        .admitted()
    );
}

/// A keyword action such as "Mill" is no keyword ability (rule 701), so its
/// metadata proves nothing: the printed text lowers or refuses by itself. The
/// name stays on a card whose text mills, is dropped from any other, and adds
/// no rule. A keyword ability that no ability of the card carries is refused.
#[test]
fn keyword_action_metadata_adds_nothing_to_the_card() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    for (text, kept) in [
        ("Target player mills five cards.", &["Mill"][..]),
        ("Draw a card.", &[]),
    ] {
        let compile = |keywords: &[&str]| {
            let mut source = probe_source("Sorcery", text);
            source.keywords = keywords.iter().map(|&name| name.to_owned()).gather();
            compiler
                .compile(&source, &ruleset)
                .unwrap_or_else(|coverage| panic!("{:?}", coverage.diagnostics))
        };
        let (tagged, plain) = (compile(&["Mill"]), compile(&[]));
        assert_eq!(tagged.abilities[0].mechanic_id, "oracle.spell", "{text}");
        assert_eq!(tagged.abilities.len(), plain.abilities.len(), "{text}");
        assert_eq!(tagged.abilities[0].spec, plain.abilities[0].spec, "{text}");
        assert_eq!(
            tagged.abilities[0].program, plain.abilities[0].program,
            "{text}"
        );
        assert_eq!(tagged.card.keywords, kept, "{text}");
        assert!(plain.card.keywords.is_empty(), "{text}");
    }
    let mut source = probe_source("Sorcery", "Draw a card.");
    source.keywords = vec!["Storm".to_owned()];
    assert!(compiler.compile(&source, &ruleset).is_err());
}

/// A count of objects is the size of the selection, read where the
/// instruction that uses it is performed. Arithmetic over counts is
/// checked.
#[test]
fn a_count_of_objects_is_the_size_of_its_selection() {
    use vizier_rules::{Operation, QueryKind};
    for (text, arithmetic) in [
        ("You gain 1 life for each creature you control.", false),
        ("Draw a card for each artifact you control.", false),
        ("You gain 2 life for each creature you control.", true),
        (
            "Target player loses 1 life for each creature they control.",
            false,
        ),
        (
            "Put a +1/+1 counter on target creature for each Elf you control.",
            false,
        ),
    ] {
        let audits = audit("Sorcery", text);
        let Some(super::NodeAbility::Spell(spell)) = &audits[0].lowered else {
            panic!("{text}: {:?}", audits[0].refusals);
        };
        let operations = &spell.program.operations;
        let counts = operations
            .iter()
            .filter(|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::ObjectSetSize,
                        ..
                    }
                )
            })
            .count();
        assert_eq!(counts, 1, "{text}");
        assert!(
            operations
                .iter()
                .any(|operation| matches!(operation, Operation::SelectMatching { .. })),
            "{text}"
        );
        assert_eq!(
            operations
                .iter()
                .any(|operation| matches!(operation, Operation::CheckedMultiply { .. })),
            arithmetic,
            "{text}"
        );
    }
}

/// A draw or life change for each player visits the players in turn order;
/// "each opponent" tests each player against the controller.
#[test]
fn a_player_set_visits_each_player_in_turn_order() {
    use vizier_rules::{Operation, QueryKind, SelectorKind};
    for (text, opponents) in [
        ("Each player draws two cards.", false),
        ("Each opponent loses 2 life.", true),
        ("Each player gains 3 life.", false),
    ] {
        let audits = audit("Sorcery", text);
        let Some(super::NodeAbility::Spell(spell)) = &audits[0].lowered else {
            panic!("{text}: {:?}", audits[0].refusals);
        };
        let operations = &spell.program.operations;
        assert!(
            operations.iter().any(|operation| matches!(
                operation,
                Operation::Select {
                    selector: SelectorKind::PlayersInTurnOrder,
                    ..
                }
            )),
            "{text}"
        );
        let Some(Operation::ForEach { operations, .. }) = operations
            .iter()
            .find(|operation| matches!(operation, Operation::ForEach { .. }))
        else {
            panic!("{text}: {operations:?}");
        };
        let tested = matches!(
            operations.as_slice(),
            [
                Operation::Query {
                    kind: QueryKind::PlayersAreOpponents,
                    ..
                },
                Operation::If { .. },
            ]
        );
        assert_eq!(tested, opponents, "{text}: {operations:?}");
    }
}

/// A modal spell lowers each mode as a spell frame of its own. The catalog
/// reads the choice's bounds, each mode's targets and program, and the
/// first mode as the ability's program; the rules text is the Oracle text.
#[test]
fn modal_spells_compile_each_mode_through_node_lowering() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (text, bounds, shapes) in [
        (
            "Choose one —\n• Target player draws two cards.\n• Destroy target artifact.",
            (1, 1),
            [
                &["validate 1", "int 2", "draw", "return"][..],
                &["validate 1", "bool", "destroy", "return"][..],
            ],
        ),
        (
            "Choose one or both —\n• Destroy target artifact.\n• Draw a card.",
            (1, 2),
            [
                &["validate 1", "bool", "destroy", "return"][..],
                &["int 1", "draw", "return"][..],
            ],
        ),
    ] {
        let compiled = crate::OracleGrammarCompiler::shared()
            .expect("grammar")
            .compile(&probe_source("Instant", text), &ruleset)
            .unwrap_or_else(|coverage| panic!("{text}: {:?}", coverage.diagnostics));
        let [ability] = compiled.abilities.as_slice() else {
            panic!("one ability");
        };
        assert_eq!(ability.mechanic_id, "oracle.spell", "{text}");
        assert_eq!(ability.program, ability.modes[0].program, "{text}");
        for (mode, expected) in ability.modes.iter().zip(shapes) {
            assert_eq!(shape(&mode.program), expected, "{text}");
        }
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("card ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let choice = catalog.abilities[0]
            .mode_choice
            .as_deref()
            .expect("mode choice");
        assert_eq!((choice.minimum, choice.maximum), bounds, "{text}");
        assert_eq!(choice.modes.len(), 2);
        assert_eq!(choice.modes[0].targets.len(), 1);
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).expect("text"), text);
    }
}

/// A refusal inside a mode names the mode's own path.
#[test]
fn a_refusal_inside_a_mode_names_the_mode() {
    let audits = audit(
        "Instant",
        "Choose one —\n• Each player discards a card.\n• Draw a card.",
    );
    let refusal = &audits[0].refusals[0];
    assert_eq!(refusal.form, "PlayerSet::All", "{audits:?}");
    assert_eq!(
        refusal.path.to_string(),
        "abilities[0].announcement.modes.options[0].body.instructions[0].operation.players"
    );
}

/// A spell's continuous effect captures the affected object and each
/// change's values as it resolves; each change is one contribution program
/// that loads them.
#[test]
fn a_continuous_effect_captures_its_object_and_values() {
    use vizier_rules::{ContributionKind, Operation};
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (text, contributions) in [
        (
            "Target creature gets +2/+2 until end of turn.",
            &[(ContributionKind::ModifyPowerToughness, &[1, 2][..])][..],
        ),
        (
            "Target creature gains flying until end of turn.",
            &[(ContributionKind::GrantKeyword, &[1][..])][..],
        ),
        (
            "Target creature gets +2/+0 and gains first strike until end of turn.",
            &[
                (ContributionKind::ModifyPowerToughness, &[1, 2][..]),
                (ContributionKind::GrantKeyword, &[3][..]),
            ][..],
        ),
        (
            "Creatures you control get +1/+1 until end of turn.",
            &[(ContributionKind::ModifyPowerToughness, &[1, 2][..])][..],
        ),
    ] {
        let compiled = crate::OracleGrammarCompiler::shared()
            .expect("grammar")
            .compile(&probe_source("Instant", text), &ruleset)
            .unwrap_or_else(|coverage| panic!("{text}: {:?}", coverage.diagnostics));
        let ability = &compiled.abilities[0];
        assert_eq!(ability.mechanic_id, "oracle.spell", "{text}");
        assert_eq!(
            ability.continuous_programs.len(),
            contributions.len(),
            "{text}"
        );
        for (program, (kind, tags)) in ability.continuous_programs.iter().zip(contributions) {
            let loaded: Vec<u16> = program
                .operations
                .iter()
                .filter_map(|operation| {
                    if let Operation::LoadCapture { capture_tag, .. } = operation {
                        Some(*capture_tag)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(loaded, *tags, "{text}");
            assert!(
                program.operations.iter().any(|operation| matches!(
                    operation,
                    Operation::EmitContribution { kind: emitted, .. } if emitted == kind
                )),
                "{text}"
            );
            assert_eq!(program.captures[0].tag, 0);
        }
        // A set's members each receive their own effect inside the loop.
        let captured = ability
            .program
            .operations
            .iter()
            .flat_map(|operation| {
                if let Operation::ForEach { operations, .. } = operation {
                    operations.as_slice()
                } else {
                    std::slice::from_ref(operation)
                }
            })
            .filter(|operation| matches!(operation, Operation::Capture { .. }))
            .count();
        assert_eq!(
            captured,
            1 + contributions
                .iter()
                .map(|(_, tags)| tags.len())
                .sum::<usize>(),
            "{text}"
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("card ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert_eq!(rendered.plain_text(&catalog).expect("text"), text);
    }
}

#[test]
fn printed_keywords_keep_their_position_after_linking() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let pack = |compiled: crate::CompiledCard| {
        let bytes = crate::artifact::encode_structured_fixture_artifact(vec![compiled], &ruleset)
            .expect("artifact");
        let pack = crate::load_cardpack(&bytes).expect("loads");
        let face = &pack.catalog.faces[0];
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id)
            .plain_text(&pack.catalog)
            .expect("text");
        (
            face.keywords.clone(),
            face.keyword_ordinals.clone(),
            rendered,
        )
    };
    // The renderer joins adjacent keyword lines and names each keyword.
    for (text, keywords, expected) in [
        ("Flying", &["Flying"][..], "Flying"),
        (
            "Flying, vigilance",
            &["Flying", "Vigilance"],
            "Flying, Vigilance",
        ),
        (
            "Flying, vigilance, haste",
            &["Haste", "Flying", "Vigilance"],
            "Flying, Vigilance, Haste",
        ),
        (
            "Flying, deathtouch, lifelink",
            &["Flying", "Deathtouch", "Lifelink"],
            "Flying, Deathtouch, lifelink",
        ),
        (
            "Haste (This creature can attack and {T} as soon as it comes under your control.)",
            &["Haste"],
            "Haste",
        ),
        ("Flash\nFlying", &["Flash", "Flying"], "Flash, Flying"),
        ("Plainswalk", &["Landwalk", "Plainswalk"], "Plainswalk"),
        (
            "Swampwalk\n{B}: Node Probe gets +1/+1 until end of turn.",
            &["Landwalk", "Swampwalk"],
            "Swampwalk\n{B}: Node Probe gets +1/+1 until end of turn.",
        ),
        (
            "Defender\n{T}: Add {G}.",
            &["Defender"],
            "Defender\n{T}: Add {G}.",
        ),
        (
            "Flying\n{T}: Target creature gains flying until end of turn.",
            &["Flying"],
            "Flying\n{T}: Target creature gains flying until end of turn.",
        ),
    ] {
        let mut source = probe_source("Creature — Bird", text);
        source.power = Some("1".to_owned());
        source.toughness = Some("1".to_owned());
        source.keywords = keywords.iter().map(|&keyword| keyword.to_owned()).collect();
        let node = compiler.compile(&source, &ruleset).expect("node lowering");
        assert!(
            node.abilities
                .iter()
                .all(|ability| ability.display.is_some())
        );
        let (keywords, ordinals, rendered) = pack(node);
        assert_eq!(keywords.len(), ordinals.len(), "{text}");
        assert_eq!(rendered, expected, "{text}");
    }
}

/// Costs the catalog has no field for are refused with the slot that names
/// them, and a cost the controller cannot pay stays a refusal at
/// activation, not a lowering.
#[test]
fn activation_costs_and_limits_the_catalog_cannot_hold_are_refused() {
    for (text, capability) in [
        // A payment for mana cannot fix the number of a cost (rule 605.3b).
        (
            "{T}, Remove all charge counters from this artifact: Add {C}.",
            NodeCapability::Engine("a cost with a number that the payer fixes in a mana ability"),
        ),
        (
            "{T}: You gain 1 life. Activate only as an instant.",
            NodeCapability::Engine("a mana ability that a payment cannot activate"),
        ),
    ] {
        let audits = audit("Artifact", text);
        assert!(audits[0].lowered.is_none(), "{text}");
        assert!(
            audits[0]
                .refusals
                .iter()
                .any(|refusal| refusal.capability == capability),
            "{text}: {:?}",
            audits[0].refusals
        );
    }
    // Rule 118.3: the source loses every counter of the kind, which can be
    // none.
    let audits = audit(
        "Artifact",
        "{T}, Remove all charge counters from this artifact: You gain 1 life.",
    );
    let Some(super::NodeAbility::Activated(ability)) = &audits[0].lowered else {
        panic!("{:?}", audits[0]);
    };
    let [
        crate::AdditionalCostSpec::Extension(crate::AdditionalCostExtension::Counted {
            each,
            amount: vizier_content_magic::CostAmount::All,
            reduces: 0,
        }),
    ] = ability.activation.additional_costs.as_slice()
    else {
        panic!("{:?}", ability.activation.additional_costs);
    };
    assert_eq!(
        **each,
        crate::AdditionalCostSpec::RemoveSourceCounters {
            counter: crate::CounterKind::Charge,
            count: crate::NumberExpr::Constant(1),
        }
    );
}

/// A mana ability with a choice binds its activation.
#[test]
fn mana_choices_bind_the_activation() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    for text in [
        "{T}: Add {C}{G}.",
        "{1}, {T}: Add {G}{W}.",
        "{1}, {T}: Add {U}{R}.",
        "{T}: Add {W}{U}{B}{R}{G}.",
        "{T}, Sacrifice this artifact: Add {R}{G}{W}.",
        "{T}: Add {R} or {G}.",
        "{T}: Add {W}, {U}, or {B}.",
        "{T}: Add {C} or {R}.",
        "{T}: Add {R}, {G}, or {C}.",
        "{T}: Add one mana of any color.",
        "{1}, {T}: Add {R} or {G}.",
        "{T}: Add two mana of any one color.",
        "{T}: Add {R}{R} or {G}{G}.",
        "{T}: Add {R} or {G}{G}.",
        "{T}, Sacrifice this artifact: Add three mana of any one color.",
        "{T}, Sacrifice this artifact: Add {R} or {G}.",
    ] {
        let source = probe_source("Artifact", text);
        let node = compiler.compile(&source, &ruleset).expect("node lowering");
        let node = &node.abilities[0];
        assert_eq!(node.mechanic_id, "oracle.activated", "{text}");
        assert!(
            crate::catalog_builder::display::is_node_lowered(node),
            "{text}"
        );
        assert!(
            node.spec
                .activation
                .as_ref()
                .is_some_and(|a| a.mana_ability)
        );
    }
}

/// A choice beside other mana or outside a mana ability is refused.
#[test]
fn mana_choices_the_catalog_cannot_hold_are_refused() {
    use super::NodeCapability;
    {
        let (text, type_line, form, path, capability) = (
            "{T}: Add {R} or {G}. Add {B}.",
            "Artifact",
            "Program",
            "abilities[0]",
            NodeCapability::Engine("mana choice outside a mana ability"),
        );
        let audits = audit(type_line, text);
        let [ability] = audits.as_slice() else {
            panic!("{text}: {audits:?}");
        };
        let [refusal] = ability.refusals.as_slice() else {
            panic!("{text}: {:?}", ability.refusals);
        };
        assert_eq!(refusal.form, form, "{text}");
        assert_eq!(refusal.path.to_string(), path, "{text}");
        assert_eq!(refusal.capability, capability, "{text}");
    }
}

/// A trigger with a limit, another object's event and another player's step
/// are refused when their binding is not represented.
#[test]
fn triggers_the_frame_cannot_bind_are_refused() {
    for (text, form, capability) in [
        // A departure as a permanent phases out has no read of that moment
        // (rule 603.10b).
        (
            "Whenever this creature phases out, if you control another non-Human creature, draw a card.",
            "Condition::Compare",
            NodeCapability::Engine("observer cannot test an intervening condition"),
        ),
        (
            "When this creature enters or dies, draw a card. This ability triggers only once each turn.",
            "TriggerLimits",
            NodeCapability::Engine("shared trigger limit"),
        ),
    ] {
        let audits = audit("Creature — Bird", text);
        let refusals = audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .gather::<Vec<_>>();
        assert!(
            refusals
                .iter()
                .any(|refusal| refusal.capability == capability
                    && (form.is_empty() || refusal.form == form)),
            "{text}: {refusals:?}"
        );
    }
}

/// An attack and a block each test the clause as they happen, and the ability
/// tests it again as it resolves (rule 603.4). One program answers all of
/// them, the same one an attack alone has.
#[test]
fn an_intervening_condition_of_an_attack_or_a_block_is_one_program() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let compile = |events: &str| {
        let text = format!(
            "Whenever this creature {events}, if you control another non-Human creature, this creature gets +1/+1 until end of turn."
        );
        compiler
            .compile(&creature_source(&text), &ruleset)
            .unwrap_or_else(|coverage| panic!("{text}: {:?}", coverage.diagnostics))
    };
    let attack = compile("attacks");
    let condition = &attack.abilities[0].condition_program;
    assert!(condition.is_some());
    let both = compile("attacks or blocks");
    for ability in &both.abilities {
        assert_eq!(&ability.condition_program, condition);
        assert_eq!(ability.program, attack.abilities[0].program);
    }
}

/// A creature probe card, for abilities that name their source creature.
fn creature_source(oracle_text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f002",
        "name": "Node Probe",
        "layout": "normal",
        "mana_cost": "{1}",
        "type_line": "Creature — Golem",
        "power": "2",
        "toughness": "2",
        "oracle_text": oracle_text,
        "keywords": [],
    }))
    .expect("card source")
}

/// A regeneration shield validates its source.
#[test]
fn regeneration_validates_the_live_source() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = creature_source("{B}: Regenerate this creature.");
    let node = compiler.compile(&source, &ruleset).expect("node lowering");
    let node = &node.abilities[0].program;
    assert!(matches!(
        node.operations[0],
        vizier_rules::Operation::ValidateTarget {
            target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
            ..
        }
    ));
}

/// A shield is made for one permanent, so each member of the group gets its
/// own (rule 701.19a). The group is selected once (rule 608.2h).
#[test]
fn each_permanent_of_a_group_gets_a_regeneration_shield() {
    use vizier_rules::{ActionKind, Operation};
    let ruleset = crate::default_ruleset().unwrap();
    let card = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile(
            &probe_source("Sorcery", "Regenerate each creature you control."),
            &ruleset,
        )
        .expect("compiles");
    let program = &card.abilities[0].program;
    let loops: Vec<_> = program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ForEach {
                item, operations, ..
            } = operation
            {
                Some((*item, operations))
            } else {
                None
            }
        })
        .collect();
    let [(item, body)] = loops.as_slice() else {
        panic!("{program:?}")
    };
    assert!(
        matches!(body.as_slice(), [
            Operation::AsTarget { out, input },
            Operation::ApplyAction { kind: ActionKind::RegenerateObject, inputs, .. },
        ] if input == item && inputs.as_slice() == [*out]),
        "{program:?}"
    );
    // A card in a graveyard is no permanent.
    let cards = crate::OracleGrammarCompiler::shared().unwrap().compile(
        &probe_source(
            "Sorcery",
            "Regenerate each creature card in your graveyard.",
        ),
        &ruleset,
    );
    assert!(cards.is_err(), "{cards:?}");
}

/// The ability word labels the second ability (rule 207.2c).
#[test]
fn an_ability_word_label_witnesses_its_keyword_metadata() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000009d01",
        "name": "Generic Threshold Slinger", "layout": "normal",
        "mana_cost": "{3}{R}", "type_line": "Creature — Human Barbarian",
        "power": "2", "toughness": "2", "keywords": ["Threshold"],
        "oracle_text": "{1}{R}, {T}: This creature deals 1 damage to any target.\nThreshold — {2}{R}, {T}: This creature deals 2 damage to any target. Activate only if there are seven or more cards in your graveyard.",
    }))
    .expect("source");
    let node = compiler.compile(&source, &ruleset).expect("node lowering");
    assert!(
        node.abilities
            .iter()
            .all(|ability| ability.display.is_some())
    );
    let bytes = crate::artifact::encode_structured_fixture_artifact(vec![node], &ruleset)
        .expect("artifact");
    let pack = crate::load_cardpack(&bytes).expect("loads");
    assert_eq!(pack.catalog.faces[0].keyword_ordinals, [1]);
}

/// Flavor words describe the printed ability without adding any rule (CR 207.2d).
#[test]
fn a_flavor_word_requires_the_selected_label_and_its_lowered_ability() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let mut source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000009d02",
        "name": "Label Probe", "layout": "normal", "mana_cost": "{1}{U}",
        "type_line": "Creature — Human Wizard", "power": "1", "toughness": "3",
        "oracle_text": "Sleight of Hand — {8}: Draw two cards.",
        "keywords": ["Sleight of Hand"],
    }))
    .unwrap();
    let card = compiler
        .compile(&source, &ruleset)
        .expect("label on an activation");
    assert_eq!(card.abilities.len(), 1);
    assert!(card.abilities[0].display.is_some());
    let bytes = crate::artifact::encode_structured_fixture_artifact(vec![card], &ruleset).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    assert!(pack.catalog.faces[0].keywords.is_empty());
    assert!(pack.catalog.faces[0].keyword_ordinals.is_empty());

    // A name that is no keyword ability proves nothing about the card.
    source.keywords.push("Unrelated label".to_string());
    let unrelated = compiler
        .compile(&source, &ruleset)
        .expect("a label of no face adds no rule");
    assert!(
        !unrelated
            .card
            .keywords
            .iter()
            .any(|k| k == "Unrelated label")
    );
    source.keywords.pop();
    source.keywords.push("Fortify".to_string());
    let coverage = compiler
        .compile(&source, &ruleset)
        .expect_err("a keyword ability that no node carries stays refused");
    // Fortify has a mechanic package, so the refusal is that no ability
    // of this card holds it.
    assert!(
        coverage
            .diagnostics
            .iter()
            .any(|d| d.detail == "unsupported keyword data"),
        "{:?}",
        coverage.diagnostics
    );
    source.keywords.pop();
    source.oracle_text = Some("{8}: Draw two cards.".into());
    let unlabelled = compiler
        .compile(&source, &ruleset)
        .expect("plain activation");
    assert!(unlabelled.card.keywords.is_empty());

    // A label between two hints in metadata must not suppress the
    // ordinary printed order of genuine keywords.
    source.oracle_text = Some("Flash\nFlying\nSleight of Hand — {8}: Draw two cards.".into());
    source.keywords = vec!["Flying".into(), "Sleight of Hand".into(), "Flash".into()];
    let with_label = compiler.compile(&source, &ruleset).unwrap();
    source.keywords.remove(1);
    let plain = compiler.compile(&source, &ruleset).unwrap();
    assert_eq!(with_label.card.keywords, ["Flash", "Flying"]);
    assert_eq!(with_label.card.keywords, plain.card.keywords);
}

/// An Aura's enchant ability is the Aura spell's target (rules 303.4a and
/// 702.5a). Node lowering emits the target and Aura spell trait.
#[test]
fn enchant_abilities_target_one_host_and_link_the_aura_trait() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let traits = |compiled: crate::CompiledCard| {
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        catalog.abilities[0].traits.clone()
    };
    for host in [
        "creature",
        "land",
        "artifact",
        "enchantment",
        "permanent",
        "player",
        "creature you control",
        "artifact or creature",
    ] {
        let text = format!("Enchant {host}");
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000009e01",
            "name": "Generic Node Aura", "layout": "normal", "mana_cost": "{W}",
            "type_line": "Enchantment — Aura", "keywords": ["Enchant"],
            "oracle_text": text,
        }))
        .expect("source");
        let node = compiler.compile(&source, &ruleset).expect("node lowering");
        let ability = &node.abilities[0];
        assert_eq!(ability.mechanic_id, "oracle.enchant", "{text}");
        assert!(node.frame_syntax.is_empty(), "{text}");
        assert_eq!(ability.spec.targets.len(), 1, "{text}");
        if host.ends_with("you control") {
            assert!(
                matches!(
                    ability.spec.targets[0].predicate,
                    crate::TargetSpecPredicate::ObjectMatching {
                        domain: vizier_content_magic::TargetObjectDomain::Permanent,
                        ..
                    }
                ),
                "{text}: {:?}",
                ability.spec.targets
            );
        }
        let traits = traits(node);
        assert!(
            traits.contains(&crate::AbilityTrait::AuraSpell),
            "{text}: {traits:?}"
        );
    }
}

/// Graveyard enchant hosts accept creature cards.
#[test]
fn graveyard_hosts_accept_only_creature_cards() {
    let creature = audit("Enchantment — Aura", "Enchant creature card in a graveyard");
    assert_eq!(creature.len(), 1);
    assert!(creature[0].refusals.is_empty());
    let audits = audit("Enchantment — Aura", "Enchant instant card in a graveyard");
    let refusals = audits
        .iter()
        .flat_map(|audit| &audit.refusals)
        .gather::<Vec<_>>();
    assert!(
        refusals.iter().any(|refusal| refusal.capability
            == NodeCapability::Engine("an Aura that enchants a card in a graveyard")),
        "{refusals:?}"
    );
}

/// "You may discard a card. If you do, draw N cards" and its mandatory
/// form are the canonical programs the engine decodes and resumes.
#[test]
fn discarded_card_payment_resumes_the_trigger_draw() {
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = compiler
        .compile(
            &probe_source(
                "Artifact",
                "When this artifact enters, you may discard a card. If you do, draw two cards.",
            ),
            &ruleset,
        )
        .expect("node lowering");
    assert_eq!(
        vizier_content_magic::optional_discard_followup::decode(&card.abilities[0].program),
        Some(2)
    );
}

/// The offer, the draw and the random discard are instructions of one program.
#[test]
fn a_random_discard_follows_an_accepted_draw() {
    let audits = audit(
        "Creature — Bear",
        "When this creature enters, you may draw a card. If you do, discard a card at random.",
    );
    assert!(audits[0].refusals.is_empty(), "{audits:?}");
}

/// Optional draw and life gain retain their single-action decisions.
/// A spell cannot use a trigger's optional-resolution contract.
#[test]
fn an_optional_draw_or_life_gain_is_the_optional_action() {
    use vizier_rules::{ActionKind, Operation};
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    for (text, kind, amount) in [
        (
            "At the beginning of your upkeep, you may draw a card.",
            ActionKind::MayDrawCards,
            1,
        ),
        (
            "At the beginning of your upkeep, you may gain 2 life.",
            ActionKind::OptionalLifeGain,
            2,
        ),
    ] {
        let card = compiler
            .compile(&probe_source("Enchantment", text), &ruleset)
            .expect("node lowering");
        let program = &card.abilities[0].program;
        let [
            Operation::ConstInt { value, .. },
            Operation::ApplyAction {
                kind: found,
                continuation_slot: Some(0),
                ..
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            panic!("{text}: {:?}", program.operations);
        };
        assert_eq!((*found, *value), (kind, amount), "{text}");
    }
    // Any other option is a choice and then a branch.
    for text in [
        "Draw a card. You may draw a card.",
        "You may put a +1/+1 counter on target creature.",
        "You may draw two cards. Draw a card.",
    ] {
        let audits = audit("Sorcery", text);
        assert!(audits[0].admitted(), "{text}: {:?}", audits[0].refusals);
    }
}

/// "If <count> ..." reads the count when it is performed and runs the branch
/// the comparison selects. Both branches are blocks of one `If`.
#[test]
fn an_if_over_a_count_emits_one_conditional_block() {
    use vizier_rules::{IntegerComparison, Operation};
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let card = compiler
        .compile(
            &probe_source(
                "Sorcery",
                "Draw a card. If you control an artifact, draw two cards.",
            ),
            &ruleset,
        )
        .expect("node lowering");
    let operations = &card.abilities[0].program.operations;
    let Some(Operation::If {
        condition,
        then_operations,
        else_operations,
    }) = operations
        .iter()
        .find(|operation| matches!(operation, Operation::If { .. }))
    else {
        panic!("{operations:?}");
    };
    assert!(else_operations.is_empty());
    assert!(
        then_operations.iter().any(|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Draw,
                ..
            }
        )),
        "{then_operations:?}"
    );
    assert!(
        operations.iter().any(|operation| matches!(
            operation,
            Operation::CompareInt {
                out,
                comparison: IntegerComparison::GreaterThanOrEqual,
                ..
            } if out == condition
        )),
        "{operations:?}"
    );
    // The condition's reads run before the branch, not inside it.
    assert!(
        !then_operations.iter().any(|operation| matches!(
            operation,
            Operation::Query {
                kind: vizier_rules::QueryKind::ObjectSetSize,
                ..
            }
        )),
        "{then_operations:?}"
    );
}

#[test]
fn an_if_after_a_draw_can_read_the_active_player_but_not_prior_life_gain() {
    use vizier_rules::{Operation, ProposalKind, QueryKind};
    let audits = audit(
        "Instant",
        "Draw a card. If you gained 3 or more life this turn, draw a card.",
    );
    assert!(
        audits[0]
            .refusals
            .iter()
            .any(|refusal| refusal.path.to_string().contains("condition")),
        "{audits:?}"
    );

    let audits = audit("Instant", "Draw a card. If it's your turn, draw a card.");
    let Some(super::NodeAbility::Spell(body)) = &audits[0].lowered else {
        panic!("{audits:?}");
    };
    let [
        Operation::ConstInt { value: 1, .. },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            ..
        },
        Operation::Query {
            out: active,
            kind: QueryKind::ActivePlayer,
            ..
        },
        Operation::Query {
            out: same,
            kind: QueryKind::SamePlayer,
            inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = body.program.operations.as_slice()
    else {
        panic!("{body:?}");
    };
    assert_eq!(inputs.as_slice(), [body.program.parameters[0], *active]);
    assert_eq!(condition, same);
    assert!(matches!(
        then_operations.as_slice(),
        [
            Operation::ConstInt { value: 1, .. },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                ..
            }
        ]
    ));
    assert!(else_operations.is_empty());
}

/// The position of a decision records the branch, so a condition that
/// changes later is not read again. A branch can also discard at random.
#[test]
fn a_branch_can_hold_a_decision_or_a_random_discard() {
    for text in [
        "If you control an artifact, target player discards a card.",
        "If you control an artifact, target player discards a card at random.",
    ] {
        let audits = audit("Sorcery", text);
        assert!(audits[0].admitted(), "{audits:?}");
    }
}

/// A target player's shuffle reads the player from the announced target.
#[test]
fn a_target_player_shuffles_their_library() {
    use vizier_rules::{ActionKind, Operation};
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    for (type_line, text) in [
        ("Sorcery", "Target player shuffles their library."),
        ("Artifact", "{T}: Target player shuffles their library."),
    ] {
        let source = probe_source(type_line, text);
        let node = compiler.compile(&source, &ruleset).expect("node lowering");
        let ability = &node.abilities[0];
        assert!(ability.display.is_some(), "{text}: node lowered");
        let [
            Operation::ValidateTarget { target, .. },
            Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                inputs,
                ..
            },
            Operation::Return,
        ] = ability.program.operations.as_slice()
        else {
            panic!("{text}: {:?}", ability.program.operations);
        };
        assert_eq!(inputs, &[*target], "{text}");
    }
}

/// A search waits at its own instruction, but a program holds one found set
/// and an exiled set keeps its own shapes. A shuffle without a search stays
/// refused with the engine capability, and a search with a count, a quality
/// or a zone the shapes lack names its slot.
#[test]
fn searches_the_engine_cannot_resume_are_refused() {
    use super::NodeCapability::Engine;
    let refused = |type_line: &str, text: &str| {
        let audits = audit(type_line, text);
        audits
            .iter()
            .flat_map(|audit| audit.refusals.iter())
            .map(|refusal| (refusal.form.clone(), refusal.capability))
            .gather::<Vec<_>>()
    };
    for (capability, text) in [
        // A second found set.
        (
            Engine("decision within a sequence"),
            "Search your library for a basic land card, put it onto the battlefield tapped, then shuffle. Search your library for a Forest card, put it onto the battlefield tapped, then shuffle.",
        ),
        // A keyword action after the found card.
        (
            Engine("decision within a sequence"),
            "Search your library for a basic land card, put it onto the battlefield tapped, then shuffle. Bolster 1.",
        ),
    ] {
        let found = refused("Sorcery", text);
        assert!(
            found.iter().any(|(_, found)| *found == capability),
            "{text}: {found:?}"
        );
    }
    let found = refused("Sorcery", "Draw a card, then shuffle your library.");
    assert!(
        found.contains(&("Program".to_owned(), Engine("shuffle within a sequence"))),
        "{found:?}"
    );
}

/// This object choice (rule 608.2d) requires a trigger.
#[test]
fn a_trigger_can_select_a_creature_to_return() {
    use vizier_rules::{ActionKind, Operation};
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let text =
        "At the beginning of your upkeep, return a creature you control to its owner's hand.";
    let source = probe_source("Enchantment", text);
    let node = compiler.compile(&source, &ruleset).expect("node lowering");
    let node = &node.abilities[0];
    assert_eq!(node.mechanic_id, "oracle.triggered", "{text}");
    assert!(node.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ObjectSelection,
            ..
        }
    )));
    // A spell makes the same choice.
    let found = audit(
        "Sorcery",
        "Return a creature you control to its owner's hand.",
    );
    assert!(found[0].admitted(), "{found:?}");
}

/// A land that has just entered is eligible for the same choice as
/// another land. The resolution choice remains independent of targeting.
#[test]
fn source_entry_land_choice_binds_the_move_receipt_for_surveil() {
    use vizier_rules::{ActionKind, Operation, SELECTED_OBJECTS_CAPTURE};
    let text = "When this land enters, return a land you control to its owner's hand.";
    let found = audit("Land — Desert", text);
    let Some(super::NodeAbility::Triggered(triggered)) = &found[0].lowered else {
        panic!("{found:?}");
    };
    assert_eq!(
        triggered.trigger.spec.subject,
        crate::TriggerSubject::Source
    );
    assert!(triggered.body.targets.is_empty());
    let ops = &triggered.body.program.operations;
    let choice = ops
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::ObjectSelection,
                    ..
                }
            )
        })
        .unwrap();
    assert!(
        matches!(
            &ops[choice + 1..],
            [
                Operation::LoadCapture {
                    capture_tag: SELECTED_OBJECTS_CAPTURE,
                    ..
                },
                Operation::Simultaneous { .. },
                Operation::Return,
            ]
        ),
        "{ops:?}"
    );
    let rider = audit(
        "Land — Desert",
        &format!("{text} If another Desert was returned this way, surveil 1."),
    );
    assert!(rider[0].admitted(), "{rider:?}");
    let input = probe_source(
        "Land — Desert",
        &format!("{text} If another Desert was returned this way, surveil 3."),
    );
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&input, &rules);
    assert_eq!(path, super::CompilePath::Node);
    let compiled = result.unwrap();
    let returned = &compiled.abilities[0];
    assert_eq!(
        returned.spec.resolution_object_choice.as_ref(),
        Some(&crate::ResolutionObjectChoiceSpec {
            predicate: crate::TargetSpecPredicate::SourceControllerPermanentTypes(vec![
                crate::PermanentType::Land,
            ]),
            source_player: crate::TriggerPlayer::AbilityController,
            chooser: crate::TriggerPlayer::AbilityController,
            minimum: 1,
            maximum: 1,
            reveal: false,
        })
    );
    assert_eq!(
        returned.program,
        vizier_content_magic::land_entry_return::program(Some(("Desert", 3)))
    );
    assert_eq!(
        vizier_content_magic::land_entry_return::decode(&returned.program),
        Some(Some(("Desert", 3)))
    );
}

#[test]
fn damage_grouped_by_source_binds_the_controller_and_total() {
    use vizier_rules::{Operation, ProposalKind, ValueType};
    for (kind, text, subject) in [
        (
            "Creature — Human",
            "Whenever this creature deals damage, you gain that much life.",
            crate::TriggerSubject::Source,
        ),
        (
            "Enchantment — Aura",
            "Enchant creature\nWhenever enchanted creature deals damage, you gain that much life.",
            crate::TriggerSubject::AttachedObject,
        ),
    ] {
        let found = audit(kind, text);
        let Some(super::NodeAbility::Triggered(triggered)) = &found.last().unwrap().lowered else {
            panic!("{found:?}");
        };
        assert_eq!(triggered.trigger.spec.subject, subject);
        assert!(triggered.trigger.spec.object_filter.is_none());
        let program = &triggered.body.program;
        let [controller, total] = program.parameters.as_slice() else {
            panic!("{program:?}")
        };
        assert_eq!(controller.value_type, ValueType::Player);
        assert_eq!(total.value_type, ValueType::Int);
        assert!(matches!(program.operations.as_slice(), [
            Operation::ProposeEvent { kind: ProposalKind::LifeChange, inputs },
            Operation::Return,
        ] if inputs == &[*controller, *total]));
    }
    // A body that reads only its controller takes the total too.
    let unread = audit(
        "Creature — Human",
        "Whenever this creature deals damage, draw a card.",
    );
    let Some(super::NodeAbility::Triggered(triggered)) = &unread[0].lowered else {
        panic!("{unread:?}");
    };
    assert!(matches!(
        triggered.body.program.parameters.as_slice(),
        [controller, total]
            if controller.value_type == ValueType::Player && total.value_type == ValueType::Int
    ));
}

/// What the static frame cannot lower exactly is refused with the slot or
/// the form that names it.
#[test]
fn static_abilities_the_frame_cannot_lower_are_refused() {
    let granted = audit(
        "Creature — Elf",
        "Creatures you control have flying and vigilance.",
    );
    assert_eq!(granted.len(), 1);
    assert!(granted[0].refusals.is_empty());
    let tokens = audit("Creature — Elf", "Creature tokens get +1/+1.");
    assert_eq!(tokens.len(), 1);
    assert!(tokens[0].refusals.is_empty());
    let rules = audit(
        "Creature — Elf",
        "This creature can't block and can't be blocked.",
    );
    assert_eq!(rules.len(), 1);
    assert!(rules[0].admitted());
    let filtered = audit("Creature — Elf", "Creatures with flying get +1/+1.");
    assert_eq!(filtered.len(), 1);
    assert!(filtered[0].admitted());
    // "Elf Warrior" creatures have both subtypes: the selector states one
    // and the predicate the other.
    let (_, both) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(
            &probe_source(
                "Creature — Elf",
                "Elf Warrior creatures you control get +1/+1.",
            ),
            &crate::default_ruleset().unwrap(),
        );
    let both = both.unwrap();
    let selector = both.abilities[0].static_selector.as_ref().unwrap();
    let words: Vec<&str> = selector
        .subtypes
        .iter()
        .map(String::as_str)
        .chain(
            selector
                .predicate
                .iter()
                .flat_map(|predicate| predicate.subtypes()),
        )
        .gather();
    assert_eq!(words, ["Elf", "Warrior"]);
    for (type_line, text, form, capability) in [
        (
            "Artifact",
            "This artifact gets +1/+1.",
            "Ability::Static",
            NodeCapability::Engine("change that this source cannot hold"),
        ),
        (
            "Enchantment — Aura",
            "Enchant land\nEnchanted land gets +2/+2.",
            "Ability::Static",
            NodeCapability::Slot("attached noncreature pump"),
        ),
    ] {
        let audits = audit(type_line, text);
        let refusals: Vec<_> = audits
            .iter()
            .flat_map(|ability| &ability.refusals)
            .filter(|refusal| refusal.form != "Ability::Enchant")
            .gather();
        assert!(
            refusals
                .iter()
                .any(|refusal| refusal.form == form && refusal.capability == capability),
            "{text}: {refusals:?}"
        );
    }
}

/// A player who is not the controller never becomes "you".
#[test]
fn trigger_programs_retain_event_captures() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    for text in [
        "Whenever a creature you control dies, you gain 1 life.",
        "Whenever a creature you control dies, draw a card.",
        "Whenever a nontoken creature you control dies, you gain 1 life.",
        "Whenever a creature enters, you gain 1 life.",
        "Whenever you cast an instant or sorcery spell, you gain 1 life.",
        "Whenever you cast a noncreature spell, you gain 1 life. This ability triggers only once each turn.",
        "Whenever this creature deals combat damage to a player, you gain 1 life.",
        "Whenever an opponent casts a spell, you gain 1 life.",
        "Whenever you cast a noncreature spell, draw a card.",
        "At the beginning of each upkeep, you gain 1 life.",
        "Whenever you cast your second spell each turn, you gain 1 life.",
        "At the beginning of each opponent's upkeep, if this permanent is tapped, you gain 1 life.",
    ] {
        let source = probe_source("Enchantment", text);
        let card = compiler.compile(&source, &ruleset).expect("node lowering");
        assert!(
            card.abilities
                .iter()
                .all(|ability| ability.display.is_some()),
            "{text}"
        );
    }
    // The controller is captured where the engine observes another player.
    let source = probe_source(
        "Enchantment",
        "At the beginning of each upkeep, you gain 1 life.",
    );
    let card = compiler.compile(&source, &ruleset).expect("node lowering");
    let program = &card.abilities[0].program;
    assert!(
        program
            .captures
            .iter()
            .any(|capture| capture.kind == vizier_rules::CaptureKind::ControllerAtCreation)
    );
}

/// After another object's death the source is the same object, so a body
/// that reads it lowers (rule 400.7 concerns only an object that changed
/// zones).
#[test]
fn another_objects_death_lets_the_body_read_the_source() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    for text in [
        "Whenever another creature you control dies, put a +1/+1 counter on this creature.",
        "Whenever a creature dies, put a +1/+1 counter on this creature.",
        "Whenever a creature an opponent controls dies, put a +1/+1 counter on this creature.",
        "Whenever another creature you control leaves the battlefield, put a +1/+1 counter on this creature.",
    ] {
        let source = probe_source("Creature — Bird", text);
        let (path, node) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let node = node.unwrap();
        assert!(
            node.abilities[0]
                .program
                .operations
                .iter()
                .any(|op| matches!(
                    op,
                    vizier_rules::Operation::ValidateTarget {
                        target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
                        ..
                    }
                )),
            "{text}"
        );
    }
}

#[test]
fn all_graveyard_owners_preserve_the_named_event_subject() {
    let text = "When this artifact is put into a graveyard from the battlefield, draw a card.";
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = probe_source("Artifact", text);
    let (path, card) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, super::CompilePath::Node);
    let card = card.unwrap();
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
    assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Graveyard));
}

#[test]
fn an_intervening_comparison_owns_a_read_only_controller_program() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "When this creature enters, if you control an artifact, draw a card.",
        "When this creature enters, if you control two or more creatures, you gain 2 life.",
    ] {
        let source = creature_source(text);
        let (path, card) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let card = card.unwrap();
        let condition = card.abilities[0]
            .condition_program
            .as_ref()
            .expect("a guard");
        assert_eq!(condition.kind, vizier_rules::ProgramKind::TriggerCondition);
        assert_eq!(condition.parameters.len(), 1);
        assert_eq!(
            condition.parameters[0].value_type,
            vizier_rules::ValueType::Player
        );
        assert!(
            card.abilities[0]
                .spec
                .trigger
                .as_ref()
                .unwrap()
                .intervening_condition
                .is_none()
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        crate::build_catalog(vec![card], &linked).unwrap();
    }
}

#[test]
fn energy_reminder_leaves_one_final_period_on_the_display() {
    let ruleset = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Instant",
        "Draw a card. You get {E}{E} (two energy counters).",
    );
    let (path, compiled) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &ruleset);
    assert_eq!(path, super::CompilePath::Node);
    let bytes =
        crate::artifact::encode_structured_fixture_artifact(vec![compiled.unwrap()], &ruleset)
            .expect("artifact");
    let pack = crate::load_cardpack(&bytes).expect("loads");
    let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert_eq!(
        rendered.plain_text(&pack.catalog).unwrap(),
        "Draw a card. You get {E}{E}."
    );
}

#[test]
fn loyalty_costs_and_deck_rule_bind_distinct_printed_clauses() {
    use crate::CardDeckRestriction;
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let text = "+2: Create a 1/1 green Elf Druid creature token with \"{T}: Add {G}.\"\n−2: Destroy target artifact or enchantment.\n−6: Draw a card for each green creature you control.\nVerdant Envoy can be your commander.";
    let source = serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f617",
        "name":"Verdant Envoy", "layout":"normal", "mana_cost":"{3}{G}{G}",
        "type_line":"Legendary Planeswalker", "loyalty":"3", "oracle_text":text,
        "produced_mana":["G"],
    });
    let card: crate::CardSource = serde_json::from_value(source.clone()).unwrap();
    let (path, compiled) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, super::CompilePath::Node);
    let node = compiled.unwrap();
    assert!(
        node.card
            .deck_restrictions
            .contains(&CardDeckRestriction::CanBeCommander)
    );
    assert_eq!(node.abilities.len(), 3);
    let evidence = crate::draft_evidence(&[node]).unwrap();
    let bytes = crate::compile_cardpack_artifact(&source.to_string(), &evidence).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
    let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert_eq!(rendered.plain_text(&pack.catalog).unwrap(), text);
}

#[test]
fn temporary_control_captures_the_resolving_controller_as_a_player_target() {
    use vizier_rules::{CaptureKind, ContributionKind, Operation, ValueType};
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "Gain control of target creature until end of turn.";
    let source = probe_source("Instant", text);
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, super::CompilePath::Node);
    let card = result.unwrap();
    let contribution = &card.abilities[0].continuous_programs[0];
    assert!(
        contribution
            .captures
            .iter()
            .any(|capture| capture.kind == CaptureKind::ChosenValue
                && capture.value_type == ValueType::Target)
    );
    assert!(contribution.operations.iter().any(|operation| matches!(
        operation,
        Operation::EmitContribution {
            kind: ContributionKind::SetControllerToCapturedPlayer,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn self_death_returns_the_captured_graveyard_successor() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (type_line, text) in [
        (
            "Creature — Insect",
            "When this creature dies, return it to its owner's hand.",
        ),
        (
            "Enchantment — Aura",
            "Enchant creature\nWhen this Aura is put into a graveyard from the battlefield, return it to its owner's hand.",
        ),
    ] {
        let mut source = probe_source(type_line, text);
        if type_line.starts_with("Creature") {
            source.power = Some("1".into());
            source.toughness = Some("1".into());
        }
        let (path, result) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let card = result.unwrap();
        let ability = card.abilities.last().unwrap();
        assert_eq!(
            ability.trigger_captures.as_deref(),
            Some([crate::TriggerCapture::ZoneChangeSuccessor].as_slice())
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn static_selector_does_not_approximate_two_counters_as_one() {
    let text = "Creatures you control with two or more +1/+1 counters on them have flying.";
    let (_, card) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(
            &probe_source("Creature — Drake", text),
            &crate::default_ruleset().unwrap(),
        );
    let card = card.unwrap();
    let selector = card.abilities[0].static_selector.as_ref().unwrap();
    let predicate = &selector.predicate.as_ref().expect("predicate").predicate;
    let mut threshold = false;
    predicate.visit(&mut |part| {
        threshold |= matches!(
            part,
            vizier_rules::ObjectPredicate::CounterCount {
                comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
                value: 2,
                ..
            }
        );
    });
    assert!(threshold, "{predicate:?}");
}

#[test]
fn other_elf_condition_binds_source_identity_and_controller() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let mut card = probe_source(
        "Creature — Elf Warrior",
        "When this creature enters, if you control another Elf, create a 1/1 green Elf Warrior creature token.",
    );
    card.power = Some("1".into());
    card.toughness = Some("1".into());
    let (path, result) = compiler.compile_with_path(&card, &ruleset);
    assert_eq!(path, super::CompilePath::Node);
    let card = result.unwrap();
    let condition = card.abilities[0].condition_program.as_ref().unwrap();
    assert_eq!(
        condition
            .parameters
            .iter()
            .map(|parameter| parameter.value_type)
            .collect::<Vec<_>>(),
        [
            vizier_rules::ValueType::Object,
            vizier_rules::ValueType::Player
        ]
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn simultaneous_choices_keep_the_controller_across_trigger_events() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for event in ["When this creature dies", "At the beginning of your upkeep"] {
        for (effect, discard) in [
            ("each opponent discards a card", true),
            ("each opponent sacrifices a creature of their choice", false),
        ] {
            let text = format!("{event}, {effect}.");
            let mut card = probe_source("Creature — Rat", &text);
            card.power = Some("1".into());
            card.toughness = Some("1".into());
            let (path, node) = compiler.compile_with_path(&card, &rules);
            assert_eq!(path, super::CompilePath::Node, "{text}");
            let node = node.unwrap();
            let program = &node.abilities[0].program;
            assert_eq!(program.captures.len(), 1, "{text}");
            if discard {
                assert_eq!(program, &vizier_content_magic::opponent_discard_program(1));
            } else {
                use vizier_content_magic::simultaneous_sacrifice::{
                    SacrificeDomain, SacrificePair, SacrificeScope, trigger_program,
                };
                assert_eq!(
                    program,
                    &trigger_program(SacrificePair {
                        scope: SacrificeScope::Opponents,
                        domains: [SacrificeDomain::Creature, SacrificeDomain::Absent],
                        count: 1,
                    })
                );
            }
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
            let catalog = crate::build_catalog(vec![node], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        }
    }
}

#[test]
fn token_static_selectors_render_the_printed_subject() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Creature tokens you control get +1/+1.",
        "Creature tokens get -1/-1.",
        "Creature tokens you control get +1/+1 and have vigilance.",
        "Other creature tokens you control get +1/+1.",
        "Attacking tokens you control have flying.",
    ] {
        let source = probe_source("Enchantment", text);
        let (path, result) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(
            path,
            super::CompilePath::Node,
            "{text}: {:?}",
            audit("Enchantment", text)
        );
        let card = result.unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn one_controller_chooses_one_sacrifice_at_upkeep() {
    let card = probe_source(
        "Enchantment",
        "At the beginning of your upkeep, sacrifice a creature.",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, node) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, super::CompilePath::Node);
    let node = node.unwrap();
    let trigger = node.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    let choice = trigger.resolution_sacrifice.as_ref().unwrap();
    assert_eq!(choice.controller, crate::TriggerPlayer::AbilityController);
    assert_eq!(
        choice.chooser,
        crate::ResolutionSacrificeChooser::Controller
    );
    assert_eq!(choice.minimum, 1);
    assert_eq!(
        choice.predicate,
        crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
    );
}

#[test]
fn upkeep_condition_binds_the_observed_player_and_controller() {
    use vizier_rules::ValueType;
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "At the beginning of each opponent's upkeep, if that player has one or fewer cards in hand, they lose 3 life.",
        "At the beginning of each player's end step, if that player has 5 or less life, this artifact deals 2 damage to that player.",
    ] {
        let card = probe_source("Artifact", text);
        let (path, result) = compiler.compile_with_path(&card, &ruleset);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let card = result.unwrap();
        let condition = card.abilities[0].condition_program.as_ref().unwrap();
        assert_eq!(
            condition
                .parameters
                .iter()
                .map(|p| p.value_type)
                .collect::<Vec<_>>(),
            [ValueType::Player, ValueType::Player]
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn refusal_labels_distinguish_an_enum_tag_from_a_struct_field() {
    let mut lowering = super::context::Lowering::default();
    let target = serde_json::json!({"slot": 0, "kind": "Player"});
    let ability = serde_json::json!({"kind": "CostBranch", "args": {"paid": "Spell"}});
    lowering.refuse(
        "TargetSpec",
        &target,
        NodeCapability::Slot("target predicate"),
    );
    lowering.refuse("Ability", &ability, NodeCapability::Lowering);
    let issues = lowering.into_refusals();
    assert_eq!(issues[0].form, "TargetSpec");
    assert_eq!(issues[0].beneath, ["Player"]);
    assert_eq!(issues[1].form, "Ability::CostBranch");
    assert_eq!(issues[1].beneath, ["Spell"]);
}

#[test]
fn continuous_effects_keep_the_stated_endpoint() {
    use vizier_rules::{DurationKind, Operation};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    for (text, duration) in [
        (
            "Gain control of target creature until your next turn.",
            DurationKind::UntilNextTurn {
                player: vizier_rules::DurationPlayer::EffectController,
            },
        ),
        (
            "Target creature gets +2/+2 until your next turn.",
            DurationKind::UntilNextTurn {
                player: vizier_rules::DurationPlayer::EffectController,
            },
        ),
        (
            "Gain control of target creature until the end of your next turn.",
            DurationKind::UntilNextStep {
                player: vizier_rules::DurationPlayer::EffectController,
                step: vizier_rules::DurationStep::Cleanup,
            },
        ),
        ("Gain control of target creature.", DurationKind::Permanent),
        (
            "Target creature gets +2/+2 and gains horsemanship. (It can't be blocked except by creatures with horsemanship. This effect lasts indefinitely.)",
            DurationKind::Permanent,
        ),
        ("Target creature gets +2/+2.", DurationKind::Permanent),
    ] {
        let card = probe_source("Sorcery", text);
        let (path, result) = compiler.compile_with_path(&card, &ruleset);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let card = result.unwrap();
        let program = &card.abilities[0].program;
        assert!(
            program.operations.iter().any(|operation| matches!(
                operation,
                Operation::ConstDuration {
                    value,
                    ..
                } if value == &duration
            )),
            "{text}"
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn fixed_energy_activation_retains_tap_cost_and_printed_text() {
    let text = "{T}, Pay {E}{E}{E}: Draw a card.";
    let source = probe_source("Artifact", text);
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        audit("Artifact", text)
    );
    let card = result.unwrap();
    let crate::AbilityAst::ActivatedEffects {
        activation,
        additional_costs,
        ..
    } = &card.abilities[0].ast
    else {
        panic!("ordinary activated ability");
    };
    assert!(activation.taps_source);
    assert_eq!(
        additional_costs.as_slice(),
        &[crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::PayPlayerCounters {
                counter: crate::CounterKind::Energy,
                count: 3
            }
        )]
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
}

#[test]
fn energy_activation_refuses_invalid_and_dynamic_quantities() {
    use oracle_ir_grammar::model::ir::{Cost, CostPart, Expr};
    for part in [
        CostPart::Energy(Expr::Constant(0)),
        CostPart::Energy(Expr::Constant(-1)),
        CostPart::Energy(Expr::Constant(i64::from(u16::MAX) + 1)),
        CostPart::Energy(Expr::AnnouncedX),
        CostPart::EnergyOneOrMore,
        CostPart::EnergyEqualToOwnManaValue,
    ] {
        let mut lowering = super::context::Lowering::default();
        assert!(super::activation::lower_cost(&mut lowering, &Cost { parts: vec![part] }).is_err());
        assert!(!lowering.into_refusals().is_empty());
    }
}

#[test]
fn aura_return_follows_its_own_successor_and_still_creates_the_token() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (host, tail) in [
        ("creature", ""),
        (
            "creature an opponent controls",
            " and you create a 1/3 black Demon creature token named Plaguebearer of Nurgle",
        ),
    ] {
        let text = format!(
            "Enchant {host}\nWhen enchanted creature dies, return this card to its owner's hand{tail}."
        );
        let source = probe_source("Enchantment — Aura", &text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let card = result.unwrap();
        let ability = card.abilities.last().unwrap();
        assert_eq!(
            ability.trigger_captures.as_deref(),
            Some([crate::TriggerCapture::SourceZoneChangeSuccessor].as_slice())
        );
        assert_eq!(
            ability.spec.trigger.as_ref().unwrap().subject,
            crate::TriggerSubject::AttachedObject
        );
        let expected = if tail.is_empty() {
            vizier_content_magic::attached_source_return::program(false)
        } else {
            vizier_content_magic::attached_source_return::token_program()
        };
        assert_eq!(ability.program, expected);
        assert_eq!(card.tokens.len(), usize::from(!tail.is_empty()));
        assert!(ability.spec.effects.is_empty());
    }
}

#[test]
fn aura_death_subtype_condition_captures_source_successor() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let text = "Enchant creature\nWhen enchanted creature dies, if that creature was a Horror, return this card to its owner's hand.";
    let source = probe_source("Enchantment — Aura", text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node);
    let card = result.unwrap();
    let ability = card.abilities.last().unwrap();
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(
        trigger.subject,
        crate::TriggerSubject::AttachedObjectMatching
    );
    assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
    assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Graveyard));
    assert_eq!(
        trigger.object_filter,
        Some(crate::TargetSpecPredicate::PermanentSubtype(
            "Horror".into()
        ))
    );
    assert_eq!(
        ability.trigger_captures.as_deref(),
        Some([crate::TriggerCapture::SourceZoneChangeSuccessor].as_slice())
    );
    assert_eq!(
        ability.program,
        vizier_content_magic::attached_source_return::program(false)
    );
    assert!(ability.condition_program.is_none());
    assert!(ability.display.is_some());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    assert_eq!(
        crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .unwrap(),
        text
    );
}

#[test]
fn payment_and_selection_consumers_build_valid_catalogs() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut errors = Vec::new();
    for name in [
        "Grief",
        "Harmonized Trio // Brainstorm",
        "Crush Dissent",
        "Erosion",
        "Winter's Chill",
    ] {
        let line = crate::published_test_sources::SUPPORTED
            .lines()
            .find(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()["name"] == name)
            .unwrap_or_else(|| panic!("{name}"));
        let source = serde_json::from_str::<crate::CardSource>(line).unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        if path != super::CompilePath::Node {
            let audit = compiler.audit_nodes(&source).unwrap();
            let failures: Vec<_> = audit
                .iter()
                .flat_map(|a| &a.refusals)
                .map(|r| (&r.form, &r.capability))
                .gather();
            errors.push(format!("{name}: {path:?}, {failures:?}"));
            continue;
        }
        let node = card.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn repeated_investigations_reuse_one_clue_definition_in_separate_events() {
    use vizier_rules::{Operation, ProposalKind, ValueType};
    let audits = audit("Sorcery", "Investigate twice.");
    let Some(super::NodeAbility::Spell(spell)) = &audits[0].lowered else {
        panic!("{:?}", audits[0].refusals);
    };
    let events: Vec<_> = spell
        .program
        .operations
        .iter()
        .filter_map(|op| {
            if let Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs,
            } = op
            {
                Some(inputs)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0], events[1]);
    assert_eq!(events[0][0].value_type, ValueType::Definition);
    assert!(spell.program.operations.iter().any(|op| matches!(op,
        Operation::ConstInt { out, value: 1 } if *out == events[0][2])));
}
