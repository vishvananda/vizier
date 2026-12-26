use super::spell::spell_filter;
use super::*;

#[test]
fn cast_mana_value_parity_preserves_the_observed_spell() {
    let event = |comparison, value| ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        spells: ir::ObjectFilter::Property {
            property: ir::Property::ManaValue,
            test: ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::Constant(value),
            },
        },
    };
    for (value, odd) in [(0, false), (1, true)] {
        let lowered = lower_event(
            &mut Lowering::default(),
            &event(ir::Comparison::SameParity, value),
        )
        .unwrap();
        assert_eq!(lowered.spec.event, TriggerEventKind::SpellCast);
        assert_eq!(
            lowered.spec.controller_scope,
            TriggerControllerScope::SourceController
        );
        assert_eq!(lowered.spec.object_filter, Some(TargetSpecPredicate::Spell));
        assert_eq!(
            lowered.spec.observation_condition,
            Some(TriggerObservationCondition::SpellManaValueParity { odd })
        );
    }
    // An exact value has no fixed form. The shared predicate tests it.
    let exact = lower_event(&mut Lowering::default(), &event(ir::Comparison::Equal, 1)).unwrap();
    assert_eq!(exact.spec.observation_condition, None);
    assert!(matches!(
        exact.spec.object_filter,
        Some(TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Spell,
            ..
        })
    ));
    for (comparison, value) in [
        (ir::Comparison::SameParity, 2),
        (ir::Comparison::SameParity, -1),
    ] {
        assert!(lower_event(&mut Lowering::default(), &event(comparison, value)).is_err());
    }
}

#[test]
fn cast_mana_value_parity_compiles_with_a_draw_consumer() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{Operation, ProposalKind};

    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (word, odd) in [("odd", true), ("even", false)] {
        let text = format!("Whenever you cast a spell with an {word} mana value, draw a card.");
        let source = crate::oracle_node::tests::probe_source("Enchantment", &text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert_eq!(
            ability.spec.trigger.as_ref().unwrap().observation_condition,
            Some(TriggerObservationCondition::SpellManaValueParity { odd })
        );
        assert!(matches!(ability.program.operations.as_slice(), [
            Operation::ConstInt { out: amount, value: 1 },
            Operation::ProposeEvent { kind: ProposalKind::Draw, inputs },
            Operation::Return,
        ] if matches!(ability.program.parameters.as_slice(), [player]
            if inputs.as_slice() == [*player, *amount])));
        let program = ability.program.clone();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let ability = &catalog.abilities[0];
        assert_eq!(
            ability.trigger.as_ref().unwrap().observation_condition,
            Some(vizier_content_magic::TriggerObservationCondition::SpellManaValueParity { odd })
        );
        assert_eq!(
            ability
                .programs
                .resolution
                .and_then(|id| catalog.program(id)),
            Some(&program)
        );
    }
}

#[test]
fn cast_mana_value_parity_compiles_conversion_success_token() {
    use crate::oracle_node::CompilePath;

    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = crate::oracle_node::tests::probe_source(
        "Artifact",
        "Whenever you cast a spell with an odd mana value, convert Node Probe. If you do, create a 1/1 black Robot artifact creature token.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(
        card.abilities[0].program,
        vizier_content_magic::convert_program::then_token()
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let ability = &catalog.abilities[0];
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id));
    assert_eq!(
        program,
        Some(&vizier_content_magic::convert_program::then_token())
    );
    assert_eq!(
        ability.trigger.as_ref().unwrap().observation_condition,
        Some(vizier_content_magic::TriggerObservationCondition::SpellManaValueParity { odd: true })
    );
}

#[test]
fn graveyard_cast_captures_the_caster_for_damage() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{Operation, ProposalKind, ValueType};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"ab9f03b4-eb67-4709-904d-abf4d491f0ee", "name":"Ash Zealot",
        "layout":"normal", "mana_cost":"{R}{R}", "type_line":"Creature — Human Warrior",
        "power":"2", "toughness":"2", "keywords":["First strike", "Haste"],
        "oracle_text":"First strike, haste\nWhenever a player casts a spell from a graveyard, this creature deals 3 damage to that player."
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| ability.spec.trigger.is_some())
        .unwrap();
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.from_zone, Some(AbilityZone::Graveyard));
    assert_eq!(trigger.controller_scope, TriggerControllerScope::Any);
    assert_eq!(
        ability.trigger_captures.as_deref(),
        Some([crate::TriggerCapture::SpellCaster].as_slice())
    );
    assert!(matches!(ability.program.operations.as_slice(), [
        Operation::ConstInt { out: amount, value: 3 },
        Operation::ProposeEvent { kind: ProposalKind::Damage, inputs },
        Operation::Return,
    ] if matches!(ability.program.parameters.as_slice(), [player]
        if player.value_type == ValueType::Player && inputs.as_slice() == [*player, *amount])));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn cast_origin_refuses_other_scopes_and_casters() {
    use ir::{EventSpec, EventZone, ObjectFilter, PlayerRef, PlayerSet, SpellEvent, ZoneScope};
    let event = |players, zone, by| EventSpec::Spell {
        event: SpellEvent::Cast,
        players: PlayerSet::All,
        spells: ObjectFilter::Cast {
            by,
            from: Some(ZoneScope::Players { players, zone }),
        },
    };
    let good = event(PlayerSet::All, EventZone::Graveyard, None);
    assert_eq!(
        lower_event(&mut Lowering::default(), &good)
            .unwrap()
            .spec
            .from_zone,
        Some(AbilityZone::Graveyard)
    );
    assert!(
        lower_event(
            &mut Lowering::default(),
            &event(PlayerSet::All, EventZone::Hand, None)
        )
        .is_err()
    );
    // Another owner or a stated caster is a test of the cast record.
    for event in [
        event(
            PlayerSet::One(PlayerRef::AbilityController),
            EventZone::Graveyard,
            None,
        ),
        event(
            PlayerSet::All,
            EventZone::Graveyard,
            Some(PlayerSet::One(PlayerRef::AbilityController)),
        ),
    ] {
        let spec = lower_event(&mut Lowering::default(), &event).unwrap().spec;
        assert_eq!(spec.from_zone, None);
        assert!(
            matches!(
                &spec.object_filter,
                Some(TargetSpecPredicate::ObjectMatching {
                    predicate: vizier_rules::ObjectPredicate::CastFrom {
                        zone: vizier_rules::CastZone::Graveyard,
                        ..
                    },
                    ..
                })
            ),
            "{spec:?}"
        );
    }
}

#[test]
fn cast_target_filter_preserves_the_caster_and_requires_the_live_source() {
    let targeting = |event, recipients| ir::EventSpec::Spell {
        event,
        players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
        spells: ir::ObjectFilter::TargetsAny(Box::new(recipients)),
    };
    let source = ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source));
    let event = targeting(ir::SpellEvent::Cast, source.clone());
    let mut lowering = Lowering::default();
    let trigger = lower_event(&mut lowering, &event).unwrap();
    assert_eq!(trigger.spec.event, TriggerEventKind::SpellCast);
    assert_eq!(
        trigger.spec.controller_scope,
        TriggerControllerScope::OpponentOfSourceController
    );
    assert_eq!(
        trigger.spec.object_filter,
        Some(TargetSpecPredicate::SpellTargetingSource)
    );
    let players = ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    let targeted = lower_event(&mut lowering, &targeting(ir::SpellEvent::Cast, players))
        .unwrap()
        .spec
        .object_filter;
    assert!(
        matches!(
            &targeted,
            Some(TargetSpecPredicate::ObjectMatching {
                predicate: vizier_rules::ObjectPredicate::TargetsPlayer(
                    vizier_rules::TargetedPlayers::Player(_)
                ),
                ..
            })
        ),
        "{targeted:?}"
    );
    let copied = lower_event(&mut lowering, &targeting(ir::SpellEvent::Copy, source)).unwrap();
    assert_eq!(copied.spec.event, TriggerEventKind::SpellCopied);
    lowering.zones = Some(vec![AbilityZone::Graveyard]);
    assert!(lower_event(&mut lowering, &event).is_err());
}

#[test]
fn cast_filter_accepts_only_homogeneous_type_alternatives_and_fixed_colors() {
    use ir::ObjectFilter as Filter;
    use oracle_ir_grammar::model::mtg_types::SubType;
    let mut lowering = Lowering::default();
    let mut lower = |filter| spell_filter(&mut lowering, &filter);
    assert_eq!(
        lower(Filter::AnyOf(vec![
            Filter::Subtype(SubType::Arcane),
            Filter::Subtype(SubType::Spirit),
        ]))
        .unwrap(),
        TargetSpecPredicate::SpellSubtypes(vec!["Arcane".into(), "Spirit".into()])
    );
    assert_eq!(
        lower(Filter::AnyOf(vec![
            Filter::CardType(CardType::Artifact),
            Filter::CardType(CardType::Creature),
        ]))
        .unwrap(),
        TargetSpecPredicate::SpellCardTypes(vec!["Artifact".into(), "Creature".into()])
    );
    assert_eq!(
        lower(Filter::Color(ir::ManaColor::Red)).unwrap(),
        TargetSpecPredicate::spell_color(crate::ManaColor::Red)
    );
    assert!(lower(Filter::AnyOf(Vec::new())).is_err());
    assert!(lower(Filter::Color(ir::ManaColor::Chosen)).is_err());
    // Mixed alternatives have no named form. The shared predicate tests them.
    for mixed in [
        Filter::AnyOf(vec![
            Filter::Subtype(SubType::Spirit),
            Filter::CardType(CardType::Artifact),
        ]),
        Filter::Color(ir::ManaColor::Colorless),
    ] {
        assert!(tests_spell(&lower(mixed).unwrap()));
    }
}

#[test]
fn historic_cast_requires_all_three_alternatives() {
    use ir::ObjectFilter as Filter;
    use oracle_ir_grammar::model::mtg_types::{SubType, SuperType};

    let mut terms = vec![
        Filter::Subtype(SubType::Saga),
        Filter::Supertype(SuperType::Legendary),
        Filter::CardType(CardType::Artifact),
    ];
    for _ in 0..3 {
        assert_eq!(
            spell_alternatives(&terms),
            Some(TargetSpecPredicate::Historic)
        );
        assert_eq!(spell_alternatives(&terms[..2]), None);
        terms.rotate_left(1);
    }
    terms.push(Filter::CardType(CardType::Land));
    assert_eq!(spell_alternatives(&terms), None);
}

#[test]
fn cast_color_alternatives_bind_one_predicate_in_catalog_order() {
    use ir::{ManaColor as C, ObjectFilter as F};
    let lower = |colors| spell_filter(&mut Lowering::default(), &F::AnyOf(colors));
    assert_eq!(
        lower(vec![
            F::Color(C::Black),
            F::Color(C::Red),
            F::Color(C::Blue),
            F::Color(C::Black)
        ])
        .unwrap(),
        TargetSpecPredicate::SpellColors(vec![
            crate::ManaColor::Blue,
            crate::ManaColor::Black,
            crate::ManaColor::Red
        ])
    );
    assert!(lower(vec![F::Color(C::Blue), F::Color(C::Chosen)]).is_err());
    for other in [
        F::Color(C::Colorless),
        F::CardType(CardType::Artifact),
        F::Not(Box::new(F::Color(C::Blue))),
    ] {
        assert!(tests_spell(&lower(vec![F::Color(C::Blue), other]).unwrap()));
    }
}

fn tests_spell(filter: &TargetSpecPredicate) -> bool {
    matches!(
        filter,
        TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Spell,
            ..
        }
    )
}

#[cfg(test)]
mod participation_tests {
    use super::*;

    fn condition() -> ir::Condition {
        let history = |event| {
            serde_json::json!({"kind":"Condition","args":{"kind":"Compare","args":{
                "left":{"kind":"EventHistory","args":{"event":{"Object":{"event":event,"objects":{"kind":"SameObject","args":{"kind":"Candidate"}}}},"window":"ThisCombat","measure":"Occurrences"}},
                "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}
            }}})
        };
        serde_json::from_value(serde_json::json!({"kind":"ObjectMatches","args":{
            "object":{"kind":"Source"},"filter":{"kind":"AnyOf","args":[history("Attacks"),history("Blocks")]}
        }})).unwrap()
    }

    #[test]
    fn combat_participation_condition_requires_both_candidate_histories() {
        let original = condition();
        assert!(source_attacked_or_blocked(&original));
        let ir::Condition::ObjectMatches { object, filter } = original else {
            panic!()
        };
        assert!(!source_attacked_or_blocked(&ir::Condition::ObjectMatches {
            object: ir::ObjectRef::EventSubject,
            filter: filter.clone(),
        }));
        let ir::ObjectFilter::AnyOf(mut alternatives) = filter else {
            panic!()
        };
        alternatives[1] = alternatives[0].clone();
        assert!(!source_attacked_or_blocked(&ir::Condition::ObjectMatches {
            object,
            filter: ir::ObjectFilter::AnyOf(alternatives),
        }));
    }

    #[test]
    fn combat_participation_refuses_other_step_triggers() {
        let mut lowering = Lowering::default();
        let mut trigger = turn(
            &mut lowering,
            &ir::TurnPoint::UpkeepBegins,
            &ir::PlayerSet::All,
        )
        .unwrap();
        assert!(intervening(&mut lowering, &condition(), Some(&mut trigger)).is_err());
        assert_eq!(trigger.spec.intervening_condition, None);
    }

    #[test]
    fn combat_participation_lowers_trigger_and_counter_program() {
        let rules = crate::default_ruleset().unwrap();
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let card = crate::oracle_node::tests::probe_source(
            "Artifact Creature — Beast",
            "At end of combat, if this creature attacked or blocked this combat, remove a +1/+0 counter from it.",
        );
        let (path, result) = grammar.compile_with_path(&card, &rules);
        assert_eq!(path, crate::oracle_node::CompilePath::Node, "{result:?}");
        let compiled = result.unwrap();
        let ability = &compiled.abilities[0];
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.step, Some(TriggerStep::EndOfCombat));
        assert_eq!(
            trigger.intervening_condition,
            Some(TriggerConditionSpec::SourceAttackedOrBlockedThisCombat)
        );
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::CounterChange,
                ..
            }
        )));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn cast_or_copy_requires_matching_controller_and_spell_predicates() {
    use ir::{EventSpec, ObjectFilter as F, PlayerRef, PlayerSet, SpellEvent};
    let spells = F::AnyOf(vec![
        F::CardType(CardType::Instant),
        F::CardType(CardType::Sorcery),
    ]);
    let spell = |event, players, spells| EventSpec::Spell {
        event,
        players,
        spells,
    };
    let you = PlayerSet::One(PlayerRef::AbilityController);
    let cast = spell(SpellEvent::Cast, you.clone(), spells.clone());
    let copy = spell(SpellEvent::Copy, you.clone(), spells.clone());
    for events in [
        vec![cast.clone(), copy.clone()],
        vec![copy.clone(), cast.clone()],
    ] {
        let trigger = lower_event(&mut Lowering::default(), &EventSpec::AnyOf(events)).unwrap();
        assert_eq!(trigger.spec.event, TriggerEventKind::SpellCast);
        assert_eq!(
            trigger.spec.additional_events,
            [TriggerEventKind::SpellCopied]
        );
        assert_eq!(
            trigger.spec.controller_scope,
            TriggerControllerScope::SourceController
        );
        assert_eq!(
            trigger.spec.object_filter,
            Some(TargetSpecPredicate::SpellCardTypes(vec![
                "Instant".into(),
                "Sorcery".into()
            ]))
        );
        assert!(trigger.alternatives.is_empty());
    }
    for copy in [
        spell(SpellEvent::Copy, PlayerSet::All, spells.clone()),
        spell(
            SpellEvent::Copy,
            you.clone(),
            F::CardType(CardType::Instant),
        ),
        spell(
            SpellEvent::Copy,
            you,
            F::AnyOf(vec![
                F::CardType(CardType::Instant),
                F::CardType(CardType::Instant),
            ]),
        ),
    ] {
        // Two different events do not share one observer.
        let events = EventSpec::AnyOf(vec![cast.clone(), copy]);
        assert!(
            !lower_event(&mut Lowering::default(), &events)
                .is_ok_and(|trigger| !trigger.spec.additional_events.is_empty())
        );
    }
    let mut graveyard = Lowering::default();
    graveyard.zones = Some(vec![AbilityZone::Graveyard]);
    assert!(lower_event(&mut graveyard, &EventSpec::AnyOf(vec![cast, copy])).is_err());
}

#[test]
fn cast_mana_value_property_refuses_unrepresented_tests() {
    let filter = |comparison, value| ir::ObjectFilter::Property {
        property: ir::Property::ManaValue,
        test: ir::NumberTest::Compare { comparison, value },
    };
    let mut lowering = Lowering::default();
    let minimum = filter(ir::Comparison::GreaterOrEqual, ir::Expr::Constant(3));
    assert_eq!(
        spell_observation(&mut lowering, &minimum).unwrap().1,
        Some(crate::TriggerObservationCondition::SpellManaValueAtLeast(3))
    );
    for invalid in [
        filter(ir::Comparison::GreaterOrEqual, ir::Expr::AnnouncedX),
        filter(ir::Comparison::LessOrEqual, ir::Expr::AnnouncedX),
        ir::ObjectFilter::Tapped,
        ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::Token)),
        ir::ObjectFilter::Attacking,
    ] {
        assert!(
            spell_observation(&mut lowering, &invalid).is_err(),
            "{invalid:?}"
        );
    }
    // Tests without a fixed form read the spell through the predicate.
    let power = ir::ObjectFilter::Property {
        property: ir::Property::Power,
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::LessOrEqual,
            value: ir::Expr::Constant(3),
        },
    };
    let bound = filter(ir::Comparison::LessOrEqual, ir::Expr::Constant(3));
    for valid in [
        filter(ir::Comparison::Greater, ir::Expr::Constant(3)),
        power.clone(),
        ir::ObjectFilter::AllOf(vec![bound, power]),
    ] {
        let (predicate, condition) = spell_observation(&mut lowering, &valid).unwrap();
        assert_eq!(condition, None);
        assert!(matches!(
            predicate,
            TargetSpecPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Spell,
                ..
            }
        ));
    }
    let copy = ir::EventSpec::Spell {
        event: ir::SpellEvent::Copy,
        players: ir::PlayerSet::All,
        spells: ir::ObjectFilter::Any,
    };
    let copied = lower_event(&mut lowering, &copy).unwrap();
    assert_eq!(copied.spec.event, TriggerEventKind::SpellCopied);
    assert!(
        crate::oracle_node::players::lower_player(
            &mut lowering,
            &mut crate::oracle_node::bindings::Scope::default(),
            &ir::PlayerRef::EventSubject,
        )
        .is_err()
    );
}

#[test]
fn cast_with_x_preserves_the_spell_property_and_source_restriction() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"94688e25-28cb-45aa-95ea-0d6f547cae57","name":"Matterbending Mage","layout":"normal","mana_cost":"{2}{U}","type_line":"Creature — Human Wizard","oracle_text":"When this creature enters, return up to one other target creature to its owner's hand.\nWhenever you cast a spell with {X} in its mana cost, this creature can't be blocked this turn.","power":"2","toughness":"2","keywords":[]}"#).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[1];
    assert!(ability.continuous_programs.iter().any(|program| matches!(
        vizier_content_magic::decode_static_operation(program),
        Ok(vizier_content_magic::StaticOperation::CantBeBlocked { .. })
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let trigger = catalog.abilities[1].trigger.as_ref().unwrap();
    assert_eq!(
        trigger.controller_scope,
        TriggerControllerScope::SourceController
    );
    assert_eq!(
        trigger.observation_condition,
        Some(
            vizier_content_magic::TriggerObservationCondition::SpellCardProperty(
                vizier_rules::CardProperty::ManaCostContainsX
            )
        )
    );
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn cast_with_x_does_not_accept_a_different_state_or_spell_event() {
    let filter = ir::ObjectFilter::State(ir::ObjectState::HasX);
    let copy = ir::EventSpec::Spell {
        event: ir::SpellEvent::Copy,
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        spells: filter,
    };
    assert!(lower_event(&mut Lowering::default(), &copy).is_err());
    // A bargained spell is read on the stack as itself, not as an X spell.
    let (predicate, condition) = spell_observation(
        &mut Lowering::default(),
        &ir::ObjectFilter::State(ir::ObjectState::Bargained),
    )
    .unwrap();
    assert_eq!(condition, None);
    assert!(
        matches!(
            &predicate,
            TargetSpecPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Spell,
                predicate: vizier_rules::ObjectPredicate::State(
                    vizier_rules::ObjectStateFact::Bargained
                ),
                ..
            }
        ),
        "{predicate:?}"
    );
}
