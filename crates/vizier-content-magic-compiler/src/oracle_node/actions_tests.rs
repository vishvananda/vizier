use crate::oracle_node::CompilePath;
use crate::{CardSource, OracleGrammarCompiler};

fn source(kind: &str, text: &str, keywords: &[&str]) -> CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000af01", "name": "Action Probe",
        "layout": "normal", "mana_cost": "{0}", "type_line": kind,
        "power": "2", "toughness": "2", "oracle_text": text, "keywords": keywords,
    }))
    .unwrap()
}

fn assert_action(kind: &str, text: &str, keywords: &[&str]) {
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let source = source(kind, text, keywords);
    let (path, card) = compiler.compile_with_path(&source, &ruleset);
    let card = card.unwrap_or_else(|e| panic!("{text}: {e:?}"));
    assert_eq!(path, CompilePath::Node, "{text}");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked).unwrap_or_else(|e| panic!("catalog {text}: {e:?}"));
}
macro_rules! action_test {
    ($name:ident, $kind:literal, $text:literal, $keyword:literal) => {
        #[test]
        fn $name() {
            assert_action($kind, $text, &[$keyword]);
        }
    };
}
action_test!(discover, "Sorcery", "Discover 3.", "Discover");
action_test!(bolster, "Sorcery", "Bolster 2.", "Bolster");
action_test!(
    venture,
    "Sorcery",
    "Venture into the dungeon.",
    "Venture into the dungeon"
);
action_test!(
    manifest_dread,
    "Sorcery",
    "Manifest dread.",
    "Manifest dread"
);
action_test!(incubate, "Sorcery", "Incubate 3.", "Incubate");
action_test!(connive, "Instant", "Target creature connives.", "Connive");
action_test!(recruit, "Sorcery", "Recruit.", "Recruit");
action_test!(goad, "Sorcery", "Goad target creature.", "Goad");

#[test]
fn goad_target_compiles_in_activated_and_triggered_frames() {
    for (kind, text) in [
        ("Creature — Wizard", "{1}: Goad target creature."),
        (
            "Creature — Kobold",
            "Whenever this creature attacks, goad target creature an opponent controls.",
        ),
    ] {
        let audits = super::tests::audit(kind, text);
        assert!(!audits.is_empty());
        assert!(
            audits.iter().all(super::AbilityAudit::admitted),
            "{text}: {audits:?}"
        );
    }
}

#[test]
fn goad_distinguishes_a_set_from_multiple_announced_targets() {
    for (text, targeted) in [
        ("Goad all creatures.", false),
        ("Goad up to two target creatures.", true),
    ] {
        let audits = super::tests::audit("Sorcery", text);
        let [audit] = audits.as_slice() else {
            panic!("{text}: {audits:?}")
        };
        let Some(super::NodeAbility::Spell(spell)) = &audit.lowered else {
            panic!("{text}: {audit:?}")
        };
        if targeted {
            let [target] = spell.targets.as_slice() else {
                panic!("one target group")
            };
            assert_eq!((target.minimum, target.maximum), (0, 2));
            assert!(target.distinct);
        } else {
            assert!(spell.targets.is_empty());
        }
        assert_eq!(
            spell.program.operations.iter().any(|op| matches!(
                op,
                vizier_rules::Operation::Select {
                    selector: vizier_rules::SelectorKind::LegalTargetsInGroup,
                    maximum: 2,
                    ..
                }
            )),
            targeted
        );
    }
}

#[test]
fn choose_target_tapped_state_uses_the_existing_public_decision() {
    assert_action(
        "Instant",
        "You may tap or untap target artifact, creature, or land.",
        &[],
    );
    assert_action(
        "Creature — Wizard",
        "{1}: You may tap or untap target artifact, creature, or land.",
        &[],
    );
    let trigger = super::tests::audit(
        "Creature — Wizard",
        "When this creature enters, you may tap or untap target creature.",
    );
    assert!(!trigger.is_empty());
    assert!(
        trigger.iter().all(super::AbilityAudit::admitted),
        "{trigger:?}"
    );
}

#[test]
fn tap_state_decision_stands_beside_other_instructions() {
    let choice = "You may tap or untap target artifact, creature, or land.";
    for text in [
        format!("{choice}\nDraw a card."),
        format!("{choice}\nDraw two cards."),
        format!("{choice}\nYou gain 1 life."),
        format!("Draw a card.\n{choice}"),
    ] {
        let audits = super::tests::audit("Instant", &text);
        assert!(
            audits.iter().all(super::AbilityAudit::admitted),
            "{text} {audits:?}"
        );
    }
}

#[test]
fn activated_counter_then_optional_tap_state_uses_node_lowering() {
    for text in [
        "{2}{U}, {T}: Put a -1/-1 counter on target creature. You may tap or untap that creature.",
        "{1}: Put a +1/+1 counter on target creature. You may tap or untap that creature.",
    ] {
        assert_action("Creature — Wizard", text, &[]);
    }
}

#[test]
fn staged_optional_tap_state_keeps_target_and_decline_paths() {
    use super::{bindings::Scope, context::Lowering, keyword_action};
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ActionKind, DecisionKind, Operation, ProgramKind, ValueType};

    let mut scope = Scope::default();
    let target = scope.emitter.target(ValueType::Target);
    scope.bindings.bind_target(0, 0, target, true);
    let object = ir::ObjectRef::Target {
        slot: ir::TargetSlot(0),
        index: 0,
    };
    keyword_action::lower_staged_optional_tap_state(
        &mut Lowering::default(),
        &mut scope,
        &ir::PlayerRef::AbilityController,
        &object,
    )
    .expect("supported target");
    let program = scope.emitter.finish(ProgramKind::Resolution);
    let [
        Operation::ConstBool {
            out: tapped,
            value: true,
        },
        Operation::ConstBool {
            out: untapped,
            value: false,
        },
        Operation::Select { .. },
        Operation::Choose {
            out: first,
            kind: DecisionKind::Boolean,
            ..
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        panic!("unexpected staged program: {:?}", program.operations)
    };
    assert_eq!(condition, first);
    assert!(matches!(then_operations.as_slice(),
        [Operation::ApplyAction { kind: ActionKind::SetObjectTapped, inputs, .. }]
        if inputs.as_slice() == [target, *tapped]));
    assert!(matches!(else_operations.as_slice(),
        [Operation::Select { .. },
         Operation::Choose { out: second, kind: DecisionKind::Boolean, .. },
         Operation::If { condition, then_operations, else_operations }]
        if condition == second && else_operations.is_empty()
        && matches!(then_operations.as_slice(),
            [Operation::ApplyAction { kind: ActionKind::SetObjectTapped, inputs, .. }]
            if inputs.as_slice() == [target, *untapped])));
}

#[test]
fn staged_tap_state_rejects_an_unbound_or_nonpermanent_target() {
    use super::{bindings::Scope, context::Lowering, keyword_action};
    use oracle_ir_grammar::model::ir;
    use vizier_rules::ValueType;

    for permanent in [None, Some(false)] {
        let mut scope = Scope::default();
        if let Some(permanent) = permanent {
            let target = scope.emitter.target(ValueType::Target);
            scope.bindings.bind_target(0, 0, target, permanent);
        }
        let object = ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0,
        };
        assert!(
            keyword_action::lower_staged_optional_tap_state(
                &mut Lowering::default(),
                &mut scope,
                &ir::PlayerRef::AbilityController,
                &object,
            )
            .is_err()
        );
    }
}

#[test]
fn mandatory_tap_state_is_refused_because_the_continuation_allows_decline() {
    let audits = super::tests::audit(
        "Instant",
        "Tap or untap target artifact, creature, or land.",
    );
    assert!(!audits.is_empty());
    assert!(audits.iter().all(|audit| !audit.admitted()), "{audits:?}");
}

#[test]
fn unbound_action_amounts_are_refused_at_the_expression() {
    let audits = super::tests::audit("Sorcery", "Discover X.");
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.form == "Expr::AnnouncedX"
                && refusal.capability
                    == super::NodeCapability::Engine("an X that this program does not hold")),
        "{audits:?}"
    );
}

#[test]
fn source_counter_actions_use_the_original_permanent() {
    assert_action("Creature — Beast", "{1}: Adapt 2.", &["Adapt"]);
    assert_action("Creature — Beast", "{1}: Monstrosity 3.", &["Monstrosity"]);
}

#[test]
fn keyword_metadata_includes_token_transform_and_manifest() {
    assert_action("Sorcery", "Incubate 3.", &["Incubate", "Transform"]);
    assert_action(
        "Sorcery",
        "Manifest dread.",
        &["Manifest", "Manifest dread"],
    );
}

#[test]
fn manifest_dread_links_the_implicit_face_down_creature_type() {
    let source = source(
        "Sorcery",
        "Manifest dread.",
        &["Manifest", "Manifest dread"],
    );
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let card = card.unwrap();
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    assert!(catalog.registries.card_types.id_for("Creature").is_some());
}

#[test]
fn printed_bolster_and_manifest_cards_take_the_node_route() {
    let cards = [
        serde_json::json!({"oracle_id":"74333718-2a05-4643-9a37-013df39b32e0","name":"Dromoka Captain","layout":"normal","mana_cost":"{2}{W}","type_line":"Creature — Human Soldier","oracle_text":"First strike\nWhenever this creature attacks, bolster 1. (Choose a creature with the least toughness among creatures you control and put a +1/+1 counter on it.)","power":"1","toughness":"1","keywords":["First strike","Bolster"]}),
        serde_json::json!({"oracle_id":"df5a66d1-61f6-44d9-b464-3ee739e78dce","name":"Manifest Dread","layout":"normal","mana_cost":"{1}{G}","type_line":"Sorcery","oracle_text":"Manifest dread. (Look at the top two cards of your library. Put one onto the battlefield face down as a 2/2 creature and the other into your graveyard. Turn it face up any time for its mana cost if it's a creature card.)","keywords":["Manifest","Manifest dread"],"all_parts":[{"id":"a649265b-6c32-49e7-b6cb-6086c40d26e8","component":"combo_piece","name":"Manifest Dread","type_line":"Sorcery","uri":"https://api.scryfall.com/cards/a649265b-6c32-49e7-b6cb-6086c40d26e8"},{"id":"01104ab1-84e1-4c78-853d-637c6554bdf9","component":"combo_piece","name":"Manifest","type_line":"Creature","uri":"https://api.scryfall.com/cards/01104ab1-84e1-4c78-853d-637c6554bdf9"}]}),
    ];
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    for value in cards {
        let source: CardSource = serde_json::from_value(value).unwrap();
        let (path, card) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, CompilePath::Node, "{}", source.name);
        let card = card.unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        crate::build_catalog(vec![card], &linked).unwrap();
    }
}

#[test]
fn private_inspection_keeps_owner_and_viewer_in_separate_registers() {
    for (kind, text) in [
        ("Artifact", "{T}: Look at target player's hand."),
        ("Instant", "Look at target player's hand.\nDraw a card."),
        (
            "Creature — Human",
            "When this creature enters, look at target opponent's hand.",
        ),
        (
            "Creature — Scout",
            "{T}: Look at the top three cards of target player's library.",
        ),
        (
            "Creature — Scout",
            "When this creature enters, look at the top card of target player's library.",
        ),
    ] {
        assert_action(kind, text, &[]);
    }
}

#[test]
fn private_inspection_reads_a_changed_zone_and_refuses_another_viewer() {
    use super::{bindings::Scope, context::Lowering, operation::lower_operation};
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ActionKind, Operation};
    let look = |player| ir::Operation::LookAt {
        player,
        objects: ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                zone: ir::EventZone::Hand,
            },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        },
    };
    let mut scope = Scope::default();
    let mut lowering = Lowering::default();
    assert!(lower_operation(&mut lowering, &mut scope, &look(ir::PlayerRef::Active)).is_err());
    let draw = ir::Operation::Draw {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        amount: ir::Expr::Constant(1),
    };
    lower_operation(&mut lowering, &mut scope, &draw).unwrap();
    let drawn = scope.emitter.current_block().len();
    // The look reads the hand as the draw left it (rule 608.2c).
    let own = look(ir::PlayerRef::AbilityController);
    lower_operation(&mut lowering, &mut scope, &own).unwrap();
    assert!(matches!(
        &scope.emitter.current_block()[drawn..],
        [
            Operation::ConstBool { value: false, .. },
            Operation::ApplyAction {
                kind: ActionKind::InspectHand,
                ..
            },
        ]
    ));
    // A look as a payment has no test of whether it can be done, so it
    // stays the first thing that the program does.
    scope.paying_cost = true;
    assert!(lower_operation(&mut lowering, &mut scope, &own).is_err());
}

#[test]
fn private_inspection_requires_the_qualified_target_it_reads() {
    use super::{bindings::Scope, context::Lowering, operation::lower_operation};
    use oracle_ir_grammar::model::ir;
    use vizier_rules::ValueType;
    let mut scope = Scope::default();
    let ordinary = scope.emitter.target(ValueType::Target);
    let hidden = scope.emitter.target(ValueType::Target);
    scope.bindings.bind_target(0, 0, ordinary, true);
    scope.bindings.bind_target(1, 0, hidden, true);
    scope.bindings.face_down_targets.insert(hidden);
    let look = |slot| ir::Operation::LookAt {
        player: ir::PlayerRef::AbilityController,
        objects: ir::ObjectSet::One(ir::ObjectRef::Target {
            slot: ir::TargetSlot(slot),
            index: 0,
        }),
    };
    scope.emitter.begin_body();
    assert!(lower_operation(&mut Lowering::default(), &mut scope, &look(0)).is_err());
    lower_operation(&mut Lowering::default(), &mut scope, &look(1)).unwrap();
}

#[test]
fn token_copy_keeps_a_nonintrinsic_companion_ability() {
    let text = "{T}: Create a token that's a copy of this creature, except it has haste. Exile that token at the beginning of the next end step.";
    let card = source("Creature — Shapeshifter", text, &[]);
    let rules = crate::default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    let (path, compiled) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node);
    let result = compiled.unwrap();
    assert_eq!(result.abilities.len(), 2);
    assert!(result.abilities[0].spec.effects.is_empty());
    assert!(!result.abilities[1].intrinsic);
}

#[test]
fn attached_creation_binds_the_host_before_the_fight_target() {
    let text = "Create a Monster Role token attached to target creature you control. When you do, that creature fights up to one target creature you don't control.";
    let card = source("Sorcery", text, &["Role token", "Fight"]);
    let rules = crate::default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    let (path, compiled) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node);
    let result = compiled.unwrap();
    assert_eq!(result.abilities.len(), 2);
    let creation = &result.abilities[0];
    let fight = &result.abilities[1];
    assert!(creation.spec.effects.is_empty());
    assert_eq!(creation.spec.targets[0].minimum, 1);
    assert_eq!(fight.spec.targets[0].minimum, 0);
    assert!(!fight.intrinsic);
    assert_eq!(
        vizier_content_magic::decode_attached_creation_reflexive(&creation.program),
        Some(fight.ordinal)
    );
}

#[test]
fn optional_fight_needs_a_single_permanent_group_in_the_right_slot() {
    use super::{
        bindings::{Scope, TargetGroup},
        context::Lowering,
        keyword_action,
    };
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{
        ActionKind, Capability, IterationAuthority, Operation, ProgramKind, ValueType,
    };

    for (slot, index, maximum, permanent, accepted) in [
        (1, 0, 1, true, true),
        (2, 0, 1, true, false),
        (1, 1, 1, true, false),
        (1, 0, 2, true, false),
        (1, 0, 1, false, false),
    ] {
        let mut scope = Scope::default();
        let first = scope.emitter.parameter(ValueType::Target);
        let targets = scope.emitter.parameter(ValueType::TargetSet);
        let objects = scope.emitter.parameter(ValueType::ObjectSet);
        scope.bindings.bind_target(0, 0, first, true);
        scope.bindings.bind_group(
            1,
            TargetGroup {
                targets,
                objects,
                maximum,
                permanent,
            },
        );
        let operation = ir::Operation::Keyword {
            actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            action: ir::KeywordAction::Fight {
                first: ir::ObjectRef::Target {
                    slot: ir::TargetSlot(0),
                    index: 0,
                },
                second: ir::ObjectRef::Target {
                    slot: ir::TargetSlot(slot),
                    index,
                },
            },
        };
        let ir::Operation::Keyword { actor, action } = &operation else {
            unreachable!()
        };
        let result = keyword_action::lower_keyword(
            &mut Lowering::default(),
            &mut scope,
            &operation,
            actor,
            action,
        );
        assert_eq!(
            result.is_ok(),
            accepted,
            "{slot} {index} {maximum} {permanent}"
        );
        if accepted {
            let program = scope.emitter.finish(ProgramKind::Resolution);
            assert!(
                program
                    .required_capabilities
                    .contains(&Capability::DamageProposal)
            );
            assert!(matches!(program.operations.as_slice(), [
                Operation::ForEach { collection, item, maximum: 1, authority: IterationAuthority::FiniteCollection, operations },
                Operation::Return,
            ] if *collection == targets && matches!(operations.as_slice(), [
                Operation::ApplyAction {kind: ActionKind::Fight, inputs, item_bound: 2, ..},
            ] if inputs.as_slice() == [first,*item])));
        }
    }
}

#[test]
fn a_tap_or_untap_beside_other_work_takes_two_questions() {
    for (kind, text) in [
        (
            "Instant",
            "You may tap or untap target creature. Then that creature's controller may pay {2}{U}. If the player does, they may copy this spell and may choose a new target for that copy.",
        ),
        (
            "Enchantment",
            "Whenever a player discards a card, you may pay {1}{U}. If you do, you may tap or untap target permanent.",
        ),
        (
            "Artifact — Equipment",
            "{3}: You may tap or untap equipped creature.\nEquip {3}",
        ),
        (
            "Artifact — Equipment",
            "As long as equipped creature is tapped, tapped creatures you control get +2/+0.\nEquip {3}",
        ),
        (
            "Enchantment — Aura Curse",
            "Enchant player\nWhenever a player attacks enchanted player with one or more creatures, that attacking player may tap or untap target permanent of their choice.",
        ),
    ] {
        let audits = super::tests::audit(kind, text);
        assert!(
            audits.iter().all(super::AbilityAudit::admitted),
            "{text}: {audits:?}"
        );
    }
}
