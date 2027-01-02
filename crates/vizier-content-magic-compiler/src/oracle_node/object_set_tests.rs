use super::tests::{audit, probe_source};

/// A target filter the catalog's fixed forms cannot express reads the
/// object predicate. The announcing frame supplies its inputs, and the
/// ability prints its display template.
#[test]
fn a_target_filter_lowers_to_the_object_predicate() {
    use crate::PermanentType;
    use vizier_content_magic::{TargetPredicate, TargetPredicateInput};
    use vizier_rules::ObjectPredicate as P;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let creature = P::CardTypes(PermanentType::Creature.runtime_bit());
    let not = |predicate| P::Not(Box::new(predicate));
    for (text, predicate, controller) in [
        (
            "Destroy target creature you don't control.",
            P::All(vec![creature.clone(), not(P::ControlledBy(0))]),
            true,
        ),
        (
            "Destroy target nonblack creature.",
            P::All(vec![creature.clone(), not(P::Colors(0b00100))]),
            false,
        ),
        (
            "Destroy target tapped creature.",
            P::All(vec![creature.clone(), P::Tapped]),
            false,
        ),
    ] {
        let compiled = crate::OracleGrammarCompiler::shared()
            .expect("grammar")
            .compile(&probe_source("Instant", text), &ruleset)
            .unwrap_or_else(|error| panic!("{text}: {error:?}"));
        let bytes = crate::artifact::encode_structured_fixture_artifact(vec![compiled], &ruleset)
            .expect("artifact");
        let pack = crate::load_cardpack(&bytes).expect("loads");
        let ability = pack.catalog.abilities.iter().next().expect("one ability");
        let inputs = if controller {
            vec![TargetPredicateInput::Controller]
        } else {
            Vec::new()
        };
        assert_eq!(
            ability
                .targets
                .iter()
                .map(|target| &target.predicate)
                .collect::<Vec<_>>(),
            [&TargetPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate,
                inputs
            }],
            "{text}"
        );
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert_eq!(rendered.plain_text(&pack.catalog).expect("text"), text);
    }
}

/// "Destroy all" selects the battlefield's permanents that satisfy the
/// filter and destroys them in one batch.
#[test]
fn a_board_wipe_destroys_the_matching_permanents_in_one_batch() {
    use crate::PermanentType;
    use vizier_rules::{
        ActionKind, MAXIMUM_BOUNDED_ITEMS, ObjectPredicate as P, Operation, RegionKind,
        SelectorKind,
    };
    let creature = P::CardTypes(PermanentType::Creature.runtime_bit());
    let not = |predicate| P::Not(Box::new(predicate));
    for (text, predicate, inputs, regenerates) in [
        ("Destroy all creatures.", creature.clone(), 0, true),
        (
            "Destroy all creatures. They can't be regenerated.",
            creature.clone(),
            0,
            false,
        ),
        (
            "Destroy all artifacts and enchantments.",
            P::CardTypes(
                PermanentType::Artifact.runtime_bit() | PermanentType::Enchantment.runtime_bit(),
            ),
            0,
            true,
        ),
        (
            "Destroy all nonland permanents.",
            not(P::CardTypes(PermanentType::Land.runtime_bit())),
            0,
            true,
        ),
        (
            "Destroy all creatures you don't control.",
            P::All(vec![creature.clone(), not(P::ControlledBy(0))]),
            1,
            true,
        ),
        (
            "Destroy all creatures your opponents control.",
            P::All(vec![creature.clone(), P::ControlledByOpponentOf(0)]),
            1,
            true,
        ),
        (
            "Destroy all creatures with flying.",
            P::All(vec![creature.clone(), P::Keyword(1)]),
            0,
            true,
        ),
    ] {
        let audits = audit("Sorcery", text);
        let Some(super::NodeAbility::Spell(spell)) = &audits[0].lowered else {
            panic!("{text}: {:?}", audits[0].refusals);
        };
        let operations = &spell.program.operations;
        let [
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::Select {
                out: permanents,
                selector: SelectorKind::ObjectsInRegion,
                inputs: region_inputs,
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::SelectMatching {
                out: matching,
                objects,
                predicate: selected,
                inputs: predicate_inputs,
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstBool {
                out: allowed,
                value: regeneration,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObjects,
                inputs: destroyed,
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ] = operations.as_slice()
        else {
            panic!("{text}: {operations:?}");
        };
        assert_eq!(region_inputs, &[*region], "{text}");
        assert_eq!(objects, permanents, "{text}");
        assert_eq!(selected, &predicate, "{text}");
        assert_eq!(predicate_inputs.len(), inputs, "{text}");
        assert_eq!(*regeneration, regenerates, "{text}");
        assert_eq!(destroyed, &[*matching, *allowed], "{text}");
    }
}

/// One action takes the whole tap set. A set that moves into libraries
/// first asks each owner for the order of its cards (rule 401.4).
#[test]
fn a_tap_set_is_bounded_and_a_library_set_is_ordered_by_its_owners() {
    for (text, bound) in [
        (
            "Tap all creatures your opponents control.",
            vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        ),
        ("Untap up to two target creatures.", 2),
    ] {
        let audits = audit("Sorcery", text);
        let Some(super::NodeAbility::Spell(spell)) = &audits[0].lowered else {
            panic!("{text} {audits:?}");
        };
        assert!(spell.program.operations.iter().any(|op| matches!(op,
            vizier_rules::Operation::ApplyAction { kind: vizier_rules::ActionKind::SetObjectTapped, item_bound, inputs, .. }
            if *item_bound == bound && inputs[0].value_type == vizier_rules::ValueType::ObjectSet)));
    }
    let audits = audit(
        "Sorcery",
        "Put all creatures on the bottom of their owners' libraries.",
    );
    let Some(super::NodeAbility::Spell(spell)) = &audits[0].lowered else {
        panic!("{audits:?}");
    };
    let actions = spell
        .program
        .operations
        .iter()
        .filter_map(|op| {
            if let vizier_rules::Operation::ApplyAction { kind, .. } = op {
                Some(*kind)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        actions,
        [
            vizier_rules::ActionKind::PlayersObjectSelection,
            vizier_rules::ActionKind::ObjectSetZoneChange,
        ]
    );
}

/// A move, damage or counter placement on a set is one simultaneous batch
/// of the single-object proposal over the matching permanents. A card that
/// goes to a hand goes to its owner's.
#[test]
fn an_effect_on_a_set_is_one_simultaneous_batch() {
    use vizier_rules::{Operation, ProposalKind, QueryKind};
    for (text, kind, owned) in [
        ("Exile all creatures.", ProposalKind::ZoneMove, false),
        (
            "Return all nonland permanents to their owners' hands.",
            ProposalKind::ZoneMove,
            true,
        ),
        (
            "Node Probe deals 1 damage to each creature without flying.",
            ProposalKind::Damage,
            false,
        ),
        (
            "Put a +1/+1 counter on each creature you control.",
            ProposalKind::CounterChange,
            false,
        ),
    ] {
        let audits = audit("Sorcery", text);
        let Some(super::NodeAbility::Spell(spell)) = &audits[0].lowered else {
            panic!("{text}: {:?}", audits[0].refusals);
        };
        let operations = &spell.program.operations;
        let selected = operations
            .iter()
            .find_map(|operation| {
                if let Operation::SelectMatching { out, .. } = operation {
                    Some(*out)
                } else {
                    None
                }
            })
            .unwrap_or_else(|| panic!("{text}: {operations:?}"));
        let [
            ..,
            Operation::Simultaneous {
                operations: batch, ..
            },
            Operation::Return,
        ] = operations.as_slice()
        else {
            panic!("{text}: {operations:?}");
        };
        let [
            Operation::ForEach {
                collection,
                operations: body,
                ..
            },
        ] = batch.as_slice()
        else {
            panic!("{text}: {batch:?}");
        };
        assert_eq!(*collection, selected, "{text}");
        assert!(
            matches!(body.first(), Some(Operation::AsTarget { .. })),
            "{text}"
        );
        assert!(
            matches!(body.last(), Some(Operation::ProposeEvent { kind: proposed, .. }) if *proposed == kind),
            "{text}: {body:?}"
        );
        let queried = body.iter().any(|operation| {
            matches!(
                operation,
                Operation::Query {
                    kind: QueryKind::Owner,
                    ..
                }
            )
        });
        assert_eq!(queried, owned, "{text}");
    }
}

/// A slot that announces up to or exactly several targets is one target
/// group. The body reads the group's still-legal targets as one object set
/// (rule 608.2b), and an effect on it is one batch.
#[test]
fn a_target_group_is_read_as_the_set_of_its_legal_targets() {
    use crate::{PermanentType, TargetSpecPredicate};
    use vizier_rules::{ActionKind, Operation, SelectorKind};
    for (text, minimum, maximum, action) in [
        ("Destroy up to two target creatures.", 0, 2, true),
        (
            "Return one or two target creatures to their owners' hands.",
            1,
            2,
            false,
        ),
        (
            "Return two target creatures to their owners' hands.",
            2,
            2,
            false,
        ),
        (
            "Put a +1/+1 counter on each of up to three target creatures.",
            0,
            3,
            false,
        ),
    ] {
        let audits = audit("Sorcery", text);
        let Some(super::NodeAbility::Spell(spell)) = &audits[0].lowered else {
            panic!("{text}: {:?}", audits[0].refusals);
        };
        let [target] = spell.targets.as_slice() else {
            panic!("{text}: {:?}", spell.targets);
        };
        assert_eq!(
            (target.minimum, target.maximum),
            (minimum, maximum),
            "{text}"
        );
        assert_eq!(
            target.predicate,
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
            "{text}"
        );
        let operations = &spell.program.operations;
        let selectors: Vec<_> = operations
            .iter()
            .filter_map(|operation| {
                if let Operation::Select {
                    selector, maximum, ..
                } = operation
                {
                    Some((*selector, *maximum))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            selectors,
            [
                (SelectorKind::LegalTargetsInGroup, maximum),
                (SelectorKind::ObjectsFromTargets, maximum),
            ],
            "{text}"
        );
        assert!(
            !operations
                .iter()
                .any(|operation| matches!(operation, Operation::ValidateTarget { .. })),
            "{text}"
        );
        let destroys = operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::DestroyObjects,
                    ..
                }
            )
        });
        let batches = operations
            .iter()
            .any(|operation| matches!(operation, Operation::Simultaneous { .. }));
        assert_eq!((destroys, batches), (action, !action), "{text}");
    }
}

/// A union of targets takes the group of each slot, whether the slot is bound
/// as a group or on its own (rules 601.2c and 608.2b).
#[test]
fn a_union_of_targets_takes_each_slot() {
    let text = "Destroy up to one target artifact and up to one target creature.";
    let audits = audit("Sorcery", text);
    assert!(
        audits[0].lowered.is_some(),
        "{text}: {:?}",
        audits[0].refusals
    );
    let text = "Destroy up to one target artifact and target creature.";
    let audits = audit("Sorcery", text);
    assert!(
        audits[0].lowered.is_some(),
        "{text}: {:?}",
        audits[0].refusals
    );
}

/// The loop visits each player of an announced group, so the group binds no
/// controller parameter.
#[test]
fn each_player_of_a_target_group_mills() {
    let text = "Up to two target players each mill three cards.";
    let audits = audit("Sorcery", text);
    assert!(
        audits[0].lowered.is_some(),
        "{text}: {:?}",
        audits[0].refusals
    );
}

#[test]
fn library_prefix_is_bounded_and_owned_by_the_event_player() {
    use vizier_rules::{Operation, SelectorKind};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Creature — Human",
        "Whenever this creature deals combat damage to a player, that player exiles the top ten cards of their library.",
    );
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, super::CompilePath::Node);
    let card = result.unwrap();
    let program = &card.abilities[0].program;
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Select {
            selector: SelectorKind::TopObjectsInRegion,
            maximum: 10,
            ..
        }
    )));
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::Simultaneous { maximum: 10, .. }))
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn library_prefix_refuses_other_selections_and_uncommitted_sequences() {
    use super::bindings::{Extent, Scope};
    use oracle_ir_grammar::model::ir::{
        EventZone, Expr, ObjectFilter, ObjectKind, ObjectSet, PlayerRef, PlayerSet, SequenceEnd,
        ZoneScope,
    };
    let top = |from, zone, filter, count| ObjectSet::Take {
        objects: Box::new(ObjectSet::Zone {
            scope: ZoneScope::Players {
                zone,
                players: PlayerSet::One(PlayerRef::AbilityController),
            },
            kind: ObjectKind::Card,
            filter,
        }),
        count,
        from,
    };
    let library = |count| {
        top(
            SequenceEnd::Top,
            EventZone::Library,
            ObjectFilter::Any,
            count,
        )
    };
    for (set, extent) in [
        (library(Expr::Constant(0)), Extent::Whole),
        (
            library(Expr::Constant(
                i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) + 1,
            )),
            Extent::Whole,
        ),
        (library(Expr::AnnouncedX), Extent::Whole),
        (
            top(
                SequenceEnd::Bottom,
                EventZone::Library,
                ObjectFilter::Any,
                Expr::Constant(1),
            ),
            Extent::Whole,
        ),
        (
            top(
                SequenceEnd::Top,
                EventZone::Graveyard,
                ObjectFilter::Any,
                Expr::Constant(1),
            ),
            Extent::Whole,
        ),
        (
            top(
                SequenceEnd::Top,
                EventZone::Library,
                ObjectFilter::Token,
                Expr::Constant(1),
            ),
            Extent::Whole,
        ),
        (library(Expr::Constant(1)), Extent::Step),
    ] {
        // No cursor commits the parts of a cost, so a later part of one cannot
        // read the library again.
        let mut scope = Scope {
            extent,
            paying_cost: extent == Extent::Step,
            ..Scope::default()
        };
        let mut lowering = super::context::Lowering::default();
        assert!(super::objects::take_library_top(&mut lowering, &mut scope, &set).is_err());
        assert_eq!(lowering.into_refusals().len(), 1);
    }
    let mut later = Scope {
        extent: Extent::Step,
        ..Scope::default()
    };
    let mut lowering = super::context::Lowering::default();
    let read =
        super::objects::take_library_top(&mut lowering, &mut later, &library(Expr::Constant(1)));
    assert!(read.is_ok());
}

#[test]
fn target_counts_keep_the_announced_variable_and_the_legal_set_separate() {
    use crate::{AbilityTrait, TargetCountBinding};
    use vizier_rules::{Operation, SelectorKind};
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (kind, cost, text) in [
        ("Sorcery", "{X}{U}", "Tap X target creatures."),
        (
            "Sorcery",
            "{X}{G}",
            "Tap X target creatures. Node Probe deals 2 damage to each of those creatures with flying.",
        ),
        ("Artifact", "{1}", "{X}, {T}: Untap X target lands."),
        ("Artifact", "{3}", "{X}{X}{1}, {T}: Tap X target lands."),
        (
            "Instant",
            "{X}{U}{U}",
            "Choose one —\n• Tap X target permanents.\n• Untap X target permanents.",
        ),
    ] {
        let mut source = probe_source(kind, text);
        source.mana_cost = Some(cost.to_owned());
        let (path, node) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(
            path,
            super::CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&source)
        );
        let node = node.unwrap();
        let ability = &node.abilities[0];
        let [target] = ability.spec.targets.as_slice() else {
            panic!("{text}");
        };
        assert_eq!(target.count_binding, TargetCountBinding::ExactlyChosenX);
        assert_eq!(
            (target.minimum, target.maximum),
            (0, vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        );
        assert!(target.distinct);
        assert!(
            ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::Select {
                    selector: SelectorKind::LegalTargets,
                    ..
                }
            )),
            "{text}"
        );
        if kind == "Artifact" {
            let mana = ability
                .spec
                .activation
                .as_ref()
                .unwrap()
                .mana_cost
                .as_ref()
                .unwrap();
            assert_eq!(
                mana.symbols
                    .iter()
                    .filter(|s| **s == crate::ManaSymbol::Variable)
                    .count(),
                text.matches("{X}").count()
            );
        }
        if text.contains("flying") {
            let mut legal = None;
            let mut present = None;
            let mut filtered = false;
            for op in &ability.program.operations {
                if let Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsFromTargets,
                    ..
                } = op
                {
                    legal = Some(*out);
                }
                if let Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInSetInRegion,
                    inputs,
                    ..
                } = op
                    && inputs.first().copied() == legal
                {
                    present = Some(*out);
                }
                if let Operation::SelectMatching { objects, .. } = op
                    && Some(*objects) == present
                {
                    filtered = true;
                }
            }
            assert!(legal.is_some() && present.is_some() && filtered);
        }
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        assert!(
            catalog.abilities[0]
                .traits
                .contains(&AbilityTrait::TargetsEqualChosenX)
        );
    }
    for text in [
        "Tap X target creatures.",
        "Choose one —\n• Tap X target creatures.\n• Draw a card.",
    ] {
        let mut card = probe_source("Sorcery", text);
        if text.starts_with("Choose") {
            card.mana_cost = Some("{X}{U}".to_owned());
        }
        assert!(
            compiler.audit_nodes(&card).unwrap()[0].lowered.is_none(),
            "{text}"
        );
    }
}

#[test]
fn target_divisions_preserve_the_announced_total_and_recipient_slots() {
    use crate::{NumberExpr, NumberVariable};
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let x = NumberExpr::Variable(NumberVariable::ChosenX);
    for (cost, text, expected) in [
        (
            "{3}{R}",
            "Node Probe deals 4 damage divided as you choose among any number of targets.",
            NumberExpr::Constant(4),
        ),
        (
            "{3}{R}",
            "Node Probe deals 6 damage divided as you choose among any number of target creatures.",
            NumberExpr::Constant(6),
        ),
        (
            "{X}{R}",
            "Node Probe deals X damage divided as you choose among any number of targets.",
            x.clone(),
        ),
        (
            "{X}{X}{R}",
            "Node Probe deals X plus 3 damage divided as you choose among any number of targets.",
            NumberExpr::Add(Box::new(x), Box::new(NumberExpr::Constant(3))),
        ),
        (
            "{R}{G}{W}",
            "Node Probe deals 4 damage divided as you choose among any number of targets. Target opponent gains 2 life.",
            NumberExpr::Constant(4),
        ),
    ] {
        let mut source = probe_source("Sorcery", text);
        source.mana_cost = Some(cost.to_owned());
        let (path, node) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(
            path,
            super::CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&source)
        );
        let node = node.unwrap();
        let ability = &node.abilities[0];
        assert_eq!(
            vizier_content_magic::chosen_damage_division(&ability.program),
            Some((1, expected)),
            "{text}"
        );
        assert!(ability.spec.effects.is_empty());
    }
}

#[test]
fn a_damage_share_needs_its_own_division_and_exactly_one_consumer() {
    use ir::{Expr, TargetSlot};
    use oracle_ir_grammar::model::ir;
    let lower = |bound, total, slot, recipients, uses| {
        let announcement = ir::Announcement {
            modes: None,
            targets: vec![ir::TargetSpec {
                slot: TargetSlot(0),
                kind: ir::TargetKind::DamageRecipient,
                count: ir::Count::UpTo(Expr::Constant(bound)),
                filter: ir::ObjectFilter::Any,
                players: None,
                distribute: Some(Expr::Constant(total)),
                constraints: Vec::new(),
                chooser: None,
            }],
        };
        let instructions = (0..uses)
            .map(|index| ir::Instruction::Effect {
                result: ir::ResultId(index),
                operation: ir::Operation::DealDamage {
                    source: ir::ObjectRef::Source,
                    amount: Expr::DistributedShare(TargetSlot(slot)),
                    recipients: ir::Recipients::Targets(TargetSlot(recipients)),
                    additional: Vec::new(),
                    rider: None,
                    preventable: true,
                },
            })
            .collect();
        super::lower(
            0,
            &ir::Ability::Spell {
                announcement,
                body: ir::Program { instructions },
            },
            &[],
        )
    };
    assert!(lower(4, 4, 0, 0, 1).is_ok());
    // The group can be larger than its total: each chosen target takes at
    // least one (rule 601.2d). A total of zero has no division.
    assert!(lower(4, 3, 0, 0, 1).is_ok());
    assert!(lower(4, 0, 0, 0, 1).is_err());
    assert!(lower(0, 0, 0, 0, 1).is_err());
    assert!(lower(4, 4, 1, 0, 1).is_err());
    assert!(lower(4, 4, 0, 1, 1).is_err());
    assert!(lower(4, 4, 0, 0, 0).is_err());
    assert!(lower(4, 4, 0, 0, 2).is_err());
}

#[test]
fn two_any_targets_compile_as_one_legal_simultaneous_damage_batch() {
    use vizier_rules::{Operation, ProposalKind, SelectorKind, ValueType};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (name, oracle_id, mana, amount) in [
        (
            "Furious Reprisal",
            "38e1ab26-95f9-43dd-9bda-13c7d8ba47ea",
            "{3}{R}",
            2,
        ),
        (
            "Pinnacle of Rage",
            "6ca999d7-48c9-4517-8e63-82ddccdb430e",
            "{4}{R}{R}",
            3,
        ),
    ] {
        let oracle_text = format!("{name} deals {amount} damage to each of two targets.");
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": oracle_id, "name": name, "layout": "normal", "mana_cost": mana,
            "type_line": "Sorcery", "oracle_text": oracle_text, "keywords": [],
        }))
        .unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, super::CompilePath::Node, "{name}");
        let card = card.unwrap();
        let ability = &card.abilities[0];
        let [target] = ability.spec.targets.as_slice() else {
            panic!("one group")
        };
        assert_eq!(
            (target.minimum, target.maximum, target.distinct),
            (2, 2, true)
        );
        assert_eq!(target.predicate, crate::TargetSpecPredicate::Any);
        let program = &ability.program;
        assert_eq!(program.parameters.len(), 1);
        assert_eq!(program.parameters[0].value_type, ValueType::Ability);
        assert!(program.captures.is_empty());
        let targets = program
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::Select {
                    out,
                    selector: SelectorKind::LegalTargetsInGroup,
                    inputs,
                    maximum: 2,
                } = op
                {
                    assert_eq!(inputs[0], program.parameters[0]);
                    Some(*out)
                } else {
                    None
                }
            })
            .expect("legal target group");
        assert!(!program.operations.iter().any(|op| matches!(
            op,
            Operation::Select {
                selector: SelectorKind::ObjectsFromTargets,
                ..
            }
        )));
        let batch = program
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::Simultaneous {
                    maximum: 2,
                    operations,
                } = op
                {
                    Some(operations)
                } else {
                    None
                }
            })
            .expect("simultaneous damage");
        let [
            Operation::ForEach {
                collection,
                item,
                maximum: 2,
                operations,
                ..
            },
        ] = batch.as_slice()
        else {
            panic!("bounded loop")
        };
        assert_eq!(*collection, targets);
        let [
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs,
            },
        ] = operations.as_slice()
        else {
            panic!("damage proposal")
        };
        assert_eq!(inputs[0], *item);
        assert!(program.operations.iter().any(|op| matches!(op, Operation::ConstInt { out, value } if *out == inputs[1] && *value == amount)));
        assert!(ability.display.is_some());
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle_text);
    }
}

#[test]
fn any_targets_refuse_other_group_shapes_and_unbound_recipients() {
    use oracle_ir_grammar::model::ir;
    let target = ir::TargetSpec {
        slot: ir::TargetSlot(0),
        kind: ir::TargetKind::DamageRecipient,
        count: ir::Count::Exactly(ir::Expr::Constant(2)),
        filter: ir::ObjectFilter::Any,
        players: None,
        distribute: None,
        constraints: Vec::new(),
        chooser: None,
    };
    let lower = |targets, recipients| {
        super::lower(
            0,
            &ir::Ability::Spell {
                announcement: ir::Announcement {
                    modes: None,
                    targets,
                },
                body: ir::Program {
                    instructions: vec![ir::Instruction::Effect {
                        result: ir::ResultId(u32::MAX),
                        operation: ir::Operation::DealDamage {
                            source: ir::ObjectRef::Source,
                            recipients,
                            amount: ir::Expr::Constant(2),
                            preventable: true,
                            rider: None,
                            additional: Vec::new(),
                        },
                    }],
                },
            },
            &[],
        )
    };
    assert!(
        lower(
            vec![target.clone()],
            ir::Recipients::Targets(ir::TargetSlot(0))
        )
        .is_ok()
    );
    for count in [
        ir::Count::Exactly(ir::Expr::Constant(3)),
        ir::Count::UpTo(ir::Expr::Constant(2)),
    ] {
        let mut other = target.clone();
        other.count = count;
        assert!(lower(vec![other], ir::Recipients::Targets(ir::TargetSlot(0))).is_ok());
    }
    let mut filtered = target.clone();
    filtered.filter =
        ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature);
    assert!(lower(vec![filtered], ir::Recipients::Targets(ir::TargetSlot(0))).is_err());
    let mut player_restriction = target.clone();
    player_restriction.players = Some(ir::PlayerSet::All);
    assert!(
        lower(
            vec![player_restriction],
            ir::Recipients::Targets(ir::TargetSlot(0))
        )
        .is_err()
    );
    let mut constrained = target.clone();
    constrained
        .constraints
        .push(ir::SelectionConstraint::NoCommonProperty(
            ir::DistinctProperty::CreatureTypes,
        ));
    assert!(
        lower(
            vec![constrained],
            ir::Recipients::Targets(ir::TargetSlot(0))
        )
        .is_err()
    );
    assert!(
        lower(
            vec![target.clone()],
            ir::Recipients::Targets(ir::TargetSlot(1))
        )
        .is_err()
    );
    let mut second = target.clone();
    second.slot = ir::TargetSlot(1);
    second.count = ir::Count::Exactly(ir::Expr::Constant(1));
    // Each slot is a group of its own.
    assert!(
        lower(
            vec![target.clone(), second],
            ir::Recipients::Targets(ir::TargetSlot(0))
        )
        .is_ok()
    );
    assert!(
        lower(
            vec![target],
            ir::Recipients::Objects(ir::ObjectSet::Targets(ir::TargetSlot(0)))
        )
        .is_err()
    );
}
