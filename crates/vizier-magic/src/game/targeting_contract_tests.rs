use super::{committed, meta};
use crate::state::{EffectKind, ObjectReference, ObjectRole, TargetRef, ZoneKind};
use crate::{AbilityActivation, CardPack, MagicCommand, MagicEngine, MagicOutcome, Target};
use vizier_content_magic::{PermanentType, TargetControllerRelation, TargetPredicate};
use vizier_content_magic_compiler::{
    AbilityAst, CardCompilerInput, CardSource, CatalogRulesTextPolicy, EffectRecipient, EffectSpec,
    StructuredAbility, TargetSpecPredicate, compile_catalog, default_ruleset,
};
use vizier_core::CheckedI64;
use vizier_core::{MatchId, ObjectId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn source(index: u32, name: &str, types: &str, text: &str) -> CardSource {
    CardSource {
        id: None,
        local_id: None,
        oracle_id: format!("00000000-0000-4000-8000-{index:012}"),
        name: name.into(),
        original_set_codes: Vec::new(),
        layout: "normal".into(),
        mana_cost: Some("{0}".into()),
        type_line: Some(types.into()),
        oracle_text: Some(text.into()),
        power: types.contains("Creature").then(|| "1".into()),
        toughness: types.contains("Creature").then(|| "4".into()),
        loyalty: None,
        defense: None,
        keywords: Vec::new(),
        produced_mana: None,
        colors: None,
        color_identity: None,
        color_indicator: None,
        games: Vec::new(),
        set: None,
        collector_number: None,
        scryfall_uri: None,
        all_parts: Vec::new(),
        card_faces: Vec::new(),
        audit_sidecar: std::collections::BTreeMap::new(),
    }
}

fn fixture_sources(subtype: &str) -> Vec<CardCompilerInput> {
    let mut inputs: Vec<_> = [
        source(
            9802,
            "Kindred Relic",
            &format!("Kindred Enchantment — {subtype}"),
            "",
        ),
        source(9803, "Other Creature", "Creature — Bear", ""),
        source(
            9804,
            "Medic",
            "Creature — Cleric",
            "{0}: Prevent the next 1 damage that would be dealt to any target this turn.",
        ),
        source(
            9807,
            "Pinger",
            "Artifact",
            "{0}: This artifact deals 1 damage to any target.",
        ),
        source(9808, "Wall Relic", "Kindred Enchantment — Wall", ""),
        source(
            9809,
            "Wall Breaker",
            "Artifact",
            "{0}: Destroy target Wall.",
        ),
        source(9812, "Land Shift", "Instant",
            "Change the text of target spell or permanent by replacing all instances of one basic land type with another."),
        source(9813, "Forest Creature", "Creature — Forest", ""),
        source(
            9810,
            "Return",
            "Instant",
            "Return target creature to its owner's hand.",
        ),
        source(
            9814,
            "Color Guide",
            "Artifact",
            "{0}: Target green creature gains first strike until end of turn.",
        ),
        source(
            9820,
            "Limit Wall",
            "Artifact Creature — Wall",
            concat!(
                "{0}: This creature gets +3/-1 until end of turn and can attack ",
                "this turn as though it didn't have defender. Activate only once each turn."
            ),
        ),
        source(
            9821,
            "Bounded Pump",
            "Artifact",
            concat!(
                "{0}: Target green creature gains first strike until end of turn. ",
                "Activate no more than three times each turn."
            ),
        ),
    ]
    .into_iter()
    .map(|source| {
        if source.oracle_text.as_deref() == Some("") {
            CardCompilerInput::Structured {
                source,
                abilities: Vec::new(),
            }
        } else {
            CardCompilerInput::Oracle(source)
        }
    })
    .collect();
    inputs.insert(0, instructor_input(subtype));
    for (index, name, color) in [(9815, "Green Creature", "G"), (9816, "Red Creature", "R")] {
        let mut colored = source(index, name, "Creature — Bear", "");
        colored.colors = Some(vec![color.into()]);
        inputs.push(CardCompilerInput::Structured {
            source: colored,
            abilities: Vec::new(),
        });
    }
    let mut changing = source(
        9811,
        "Changing Creature",
        &format!("Kindred Creature — {subtype}"),
        "{0}: This creature becomes a 1/4 artifact creature until end of turn.",
    );
    let ruleset = default_ruleset().unwrap();
    let compiled = CardCompilerInput::Oracle(changing.clone())
        .compile(&ruleset)
        .unwrap();
    let mut ast = compiled.abilities[0].ast.clone();
    let AbilityAst::ActivatedEffects {
        effects, duration, ..
    } = &mut ast
    else {
        panic!("activation")
    };
    *duration = Some(vizier_content_magic_compiler::EffectDuration::UntilEndOfTurn);
    // Exercise loss of the creature type independently of the printed
    // animation, which retains creature in its type change. Kindred keeps
    // the creature subtype (rule 205.1a).
    *effects = vec![EffectSpec::ChangeCardTypes {
        recipient: EffectRecipient::Source,
        card_types: vec![PermanentType::Creature],
        subtype: None,
        type_change: vizier_content_magic::CardTypeChangeMode::RemoveCardTypes,
    }];
    changing.oracle_text = None;
    inputs.push(CardCompilerInput::Structured {
        source: changing,
        abilities: vec![StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast,
        }],
    });
    inputs
}

fn instructor_input(subtype: &str) -> CardCompilerInput {
    let mut source = source(
        9801,
        "Instructor",
        "Creature — Cleric",
        "{0}: Target Soldier creature gets +1/+0 until end of turn.",
    );
    let compiled = CardCompilerInput::Oracle(source.clone())
        .compile(&default_ruleset().unwrap())
        .unwrap();
    // Node lowering compiles the activation and the target; this fixture
    // restates the effect and names the subtype in the characteristics form.
    // Runtime text changes also cover land subtypes outside the Oracle grammar.
    let mut ast = compiled.abilities[0].ast.clone();
    let AbilityAst::ActivatedEffects {
        targets,
        effects,
        duration,
        ..
    } = &mut ast
    else {
        panic!("activation")
    };
    targets[0].predicate = TargetSpecPredicate::PermanentCharacteristics {
        required_types: vec![vizier_content_magic_compiler::PermanentType::Creature],
        required_supertypes: Vec::new(),
        required_subtypes: vec![subtype.into()],
        required_keywords: Vec::new(),
        required_colors: Vec::new(),
        excluded_types: Vec::new(),
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: vizier_content_magic_compiler::TargetSpecControllerRelation::Any,
        owner: vizier_content_magic_compiler::TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons: Vec::new(),
    };
    *effects = vec![EffectSpec::Pump {
        power: vizier_content_magic_compiler::NumberExpr::Constant(1),
        toughness: vizier_content_magic_compiler::NumberExpr::Constant(0),
        recipient: EffectRecipient::Target,
    }];
    *duration = Some(vizier_content_magic_compiler::EffectDuration::UntilEndOfTurn);
    source.oracle_text = None;
    CardCompilerInput::Structured {
        source,
        abilities: vec![StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast,
        }],
    }
}

fn engine(subtype: &str) -> MagicEngine {
    let ruleset = default_ruleset().unwrap();
    let cards = fixture_sources(subtype)
        .into_iter()
        .map(|input| input.compile(&ruleset).unwrap())
        .collect();
    let compiled = compile_catalog(
        &ruleset,
        cards,
        None,
        CatalogRulesTextPolicy::AllowSyntheticOverlay,
    )
    .unwrap();
    let pack = CardPack::from_compiled_catalog(
        compiled.catalog,
        compiled.ruleset,
        compiled.canonical_hash,
    )
    .unwrap();
    let deck: Vec<_> = pack.catalog().cards.iter().map(|card| card.id).collect();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"target-contract!"),
        [29; 32],
        pack,
        [(A, deck.clone()), (B, deck.clone())],
        deck.len(),
    )
    .unwrap();
    for player in engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .players
        .values_mut()
    {
        player.unlimited_mana = true;
    }
    engine.initial_state = crate::game::share_state(engine.state.clone());
    engine
}

fn object(engine: &MagicEngine, name: &str, zone: ZoneKind) -> ObjectId {
    let id = engine.pack.id_for_name(name).unwrap();
    engine
        .objects_in(engine.location(zone, (zone != ZoneKind::Battlefield).then_some(A)))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(id))
        .unwrap()
}

fn send(engine: &mut MagicEngine, command: MagicCommand) -> MagicOutcome {
    let player = engine.priority_holder().unwrap();
    let id = engine.state.revision.0 + 1;
    engine.submit(meta(engine, player, id), command)
}

fn resolve(engine: &mut MagicEngine) {
    committed(&send(engine, MagicCommand::PassPriority));
    committed(&send(engine, MagicCommand::PassPriority));
}

fn deploy(engine: &mut MagicEngine, name: &str) -> ObjectId {
    let card = object(engine, name, ZoneKind::Hand);
    committed(&send(engine, MagicCommand::CastSpell { object: card }));
    resolve(engine);
    object(engine, name, ZoneKind::Battlefield)
}

fn choose(engine: &mut MagicEngine, command: MagicCommand, target: Target, illegal: &[Target]) {
    let player = engine.priority_holder().unwrap();
    let id = engine.state.revision.0 + 1;
    let MagicOutcome::Suspended(decision) = engine.submit(meta(engine, player, id), command) else {
        panic!("target choice")
    };
    for target in illegal {
        assert!(
            decision.choose_single(*target).is_none(),
            "illegal candidate {target:?}"
        );
    }
    let answer = decision.choose_single(target).expect("legal target");
    committed(&engine.submit(meta(engine, player, id), answer));
}

fn activate(source: ObjectId) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    }
}

fn replay(engine: &MagicEngine) {
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

fn assert_player_attacked_target_uses_turn_history_after_attackers_leave() {
    let mut engine = engine("Soldier");
    // The battlefield contains no object controlled by B. This models the
    // relevant post-combat state after B's attacking creatures have left play.
    let player = engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&B)
        .expect("attacking player");
    player.turn_usage.attacks_declared = 1_i64.into();
    let source = object(&engine, "Pinger", ZoneKind::Hand);
    assert!(super::super::query::target_matches(
        &engine,
        &TargetPredicate::PlayerAttackedThisTurn,
        A,
        &ObjectReference::Live(source),
        None,
        &TargetRef::Player(B),
    ));
}

fn assert_tapped_creature_target_requires_the_requested_controller_relation() {
    let mut engine = engine("Soldier");
    let source = deploy(&mut engine, "Changing Creature");
    let opponent_creature = deploy(&mut engine, "Other Creature");
    let own_creature = deploy(&mut engine, "Forest Creature");

    for object in [opponent_creature, own_creature] {
        let ObjectRole::Permanent(permanent) = &mut engine
            .state
            .objects_mut()
            .get_mut(object)
            .expect("fixture permanent")
            .role
        else {
            panic!("fixture permanent")
        };
        permanent.tapped = true;
    }
    let ObjectRole::Permanent(permanent) = &mut engine
        .state
        .objects_mut()
        .get_mut(opponent_creature)
        .expect("opponent creature")
        .role
    else {
        panic!("opponent creature")
    };
    permanent.base_controller = B;

    let predicate = TargetPredicate::TappedCreatureControlledBy(
        TargetControllerRelation::OpponentOfSourceController,
    );
    assert!(super::super::query::target_matches(
        &engine,
        &predicate,
        A,
        &ObjectReference::Live(source),
        None,
        &TargetRef::Object(opponent_creature),
    ));
    assert!(!super::super::query::target_matches(
        &engine,
        &predicate,
        A,
        &ObjectReference::Live(source),
        None,
        &TargetRef::Object(own_creature),
    ));
}

#[test]
fn entry_fight_can_target_a_creature_controlled_by_a_teammate() {
    use crate::state::{
        DamageState, PermanentState, PlayerTopology, RegionPlacement, RulesSource, SeatId, TeamId,
        TeamTopology, TopologyDescriptor, ZoneChangeRequest,
    };
    const C: PlayerId = PlayerId(3);
    const D: PlayerId = PlayerId(4);
    let sources = [
        source(
            9830,
            "Entry Fighter",
            "Creature — Beast",
            "When this creature enters, you may have it fight target creature you don't control.",
        ),
        source(9831, "Fight Target", "Creature — Bear", ""),
        source(
            9832,
            "Opponent Fighter",
            "Creature — Beast",
            "When this creature enters, you may have it fight target creature an opponent controls.",
        ),
    ];
    let json = sources
        .iter()
        .map(|source| serde_json::to_string(source).expect("fixture source"))
        .collect::<Vec<_>>()
        .join("\n");
    let pack = CardPack::from_json_lines(&json).expect("fight pack");
    let fighter = pack.id_for_name("Entry Fighter").expect("fighter");
    let creature = pack.id_for_name("Fight Target").expect("target");
    let predicate = pack.abilities(fighter)[0].targets[0].predicate.clone();
    let mut topology = TopologyDescriptor::standard_two_player([A, B], 20.into());
    topology
        .players
        .extend([(C, 3), (D, 4)].map(|(player, seat)| PlayerTopology {
            player,
            seat: SeatId(seat),
            starting_life: 20.into(),
        }));
    topology.teams = vec![
        TeamTopology {
            team: TeamId(1),
            members: vec![A, B],
            shared_life: None,
        },
        TeamTopology {
            team: TeamId(2),
            members: vec![C, D],
            shared_life: None,
        },
    ];
    let mut engine = MagicEngine::new_with_topology(
        MatchId([49; 16]),
        [50; 32],
        pack,
        &topology,
        [A, B, C, D].map(|player| (player, vec![creature])).to_vec(),
        1,
    )
    .expect("team topology");
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let timestamp = engine.state.next_timestamp;
    let requests = [A, B, C].map(|player| {
        let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(player)))[0];
        ZoneChangeRequest::move_to(
            object,
            engine.state.root_game,
            battlefield,
            RegionPlacement::Top,
            ObjectRole::Permanent(PermanentState {
                base_controller: player,
                controlled_since: timestamp,
                tapped: false,
                tap_state_epoch: timestamp,
                phased_out: false,
                damage: DamageState {
                    marked: CheckedI64::ZERO,
                    deathtouch_sources: Vec::new(),
                    last_marked_at: None,
                },
                battlefield_timestamp: timestamp,
                last_declared_attacker_turn: None,
            }),
        )
    });
    let batch = engine.zone_batch(&requests).expect("battlefield setup");
    committed(&engine.commit(
        crate::MagicCommandMeta {
            origin: crate::CommandOrigin::System,
            ..meta(&engine, A, 1)
        },
        RulesSource::Rule(crate::state::RuleTag(998)),
        vec![crate::state::MagicEventKind::ZoneChanged(batch)],
    ));
    let [own, teammate, opponent] = [A, B, C].map(|player| {
        engine
            .objects_in(battlefield)
            .iter()
            .copied()
            .find(|object| engine.controller(*object) == Some(player))
            .expect("player's battlefield creature")
    });
    let legal = |predicate, object| {
        super::super::query::target_matches(
            &engine,
            predicate,
            A,
            &ObjectReference::Live(own),
            None,
            &TargetRef::Object(object),
        )
    };
    assert!(!legal(&predicate, own));
    assert!(legal(&predicate, teammate));
    assert!(legal(&predicate, opponent));
    let other = engine.card_pack().id_for_name("Opponent Fighter").unwrap();
    let opponent_only = engine.card_pack().abilities(other)[0].targets[0]
        .predicate
        .clone();
    assert!(!legal(&opponent_only, teammate));
    assert!(legal(&opponent_only, opponent));
}

#[test]
fn required_subtype_targets_revalidate() {
    super::super::cost_increase_targeting::assert_targeted_cost_modifier_matches_only_the_selected_source_object();
    assert_player_attacked_target_uses_turn_history_after_attackers_leave();
    assert_required_color_targets_reject_other_colors_and_repeat();
    assert_tapped_creature_target_requires_the_requested_controller_relation();
    required_target_survives_source_departure();
    required_subtype_text_changes();
    for subtype in ["Dwarf", "Soldier"] {
        let mut engine = engine(subtype);
        let instructor = deploy(&mut engine, "Instructor");
        let relic = deploy(&mut engine, "Kindred Relic");
        let other = deploy(&mut engine, "Other Creature");
        let patient = deploy(&mut engine, "Changing Creature");
        choose(
            &mut engine,
            activate(instructor),
            Target::Object(patient),
            &[Target::Object(relic), Target::Object(other)],
        );
        resolve(&mut engine);
        assert_eq!(
            engine.current_characteristics(patient).unwrap().power,
            Some(2.into())
        );
        choose(
            &mut engine,
            activate(instructor),
            Target::Object(patient),
            &[],
        );
        committed(&send(&mut engine, activate(patient)));
        resolve(&mut engine);
        let current = engine.current_characteristics(patient).unwrap();
        let subtype_id = engine
            .pack
            .catalog()
            .registries
            .subtypes
            .id_for(subtype)
            .unwrap();
        assert!(current.type_line.subtypes.contains(&subtype_id));
        assert!(
            !current
                .type_line
                .card_types
                .contains(&engine.pack.creature_type().unwrap())
        );
        assert!(
            !super::super::query::target_matches(
                &engine,
                &TargetPredicate::Any,
                A,
                &ObjectReference::Live(instructor),
                None,
                &TargetRef::Object(patient),
            ),
            "Any uses current card types too"
        );
        let effects_before = engine.rules_query().effects().count();
        resolve(&mut engine);
        assert_eq!(
            engine.rules_query().effects().count(),
            effects_before,
            "illegal target creates no pump"
        );
        let predicate = &engine.pack.catalog().abilities.iter().find(|ability| matches!(
            &ability.targets.first().map(|target| &target.predicate),
            Some(TargetPredicate::PermanentCharacteristics { required_subtypes, .. }) if !required_subtypes.is_empty()
        )).unwrap().targets[0].predicate;
        assert!(!super::super::query::target_matches(
            &engine,
            predicate,
            A,
            &ObjectReference::Live(instructor),
            None,
            &TargetRef::Object(patient)
        ));
        let wall = deploy(&mut engine, "Wall Relic");
        let breaker = deploy(&mut engine, "Wall Breaker");
        choose(&mut engine, activate(breaker), Target::Object(wall), &[]);
        resolve(&mut engine);
        assert!(
            engine.rules_query().object(wall).is_none(),
            "unrestricted Wall consumer accepts noncreatures"
        );
        replay(&engine);
    }
}

fn assert_required_color_targets_reject_other_colors_and_repeat() {
    let mut engine = engine("Soldier");
    let guide = deploy(&mut engine, "Color Guide");
    let green = deploy(&mut engine, "Green Creature");
    let red = deploy(&mut engine, "Red Creature");
    choose(
        &mut engine,
        activate(guide),
        Target::Object(green),
        &[Target::Object(red)],
    );
    resolve(&mut engine);
    let first_strike = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("First strike")
        .unwrap();
    assert!(
        engine
            .current_characteristics(green)
            .unwrap()
            .keywords
            .contains(&first_strike)
    );
    let effects = engine.rules_query().effects().count();
    choose(
        &mut engine,
        activate(guide),
        Target::Object(green),
        &[Target::Object(red)],
    );
    resolve(&mut engine);
    assert_eq!(engine.rules_query().effects().count(), effects + 1);
    replay(&engine);
}

/// A refused activation keeps its own client command id, so the committed
/// sequence can continue at the revision the engine still holds.
fn refuse(engine: &mut MagicEngine, command: MagicCommand, id: u64) {
    let player = engine.priority_holder().unwrap();
    let outcome = engine.submit(meta(engine, player, id), command);
    assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
}

#[test]
fn activation_limits_bound_repeats_beside_their_retained_effects() {
    let mut engine = engine("Soldier");
    let wall = deploy(&mut engine, "Limit Wall");
    let bounded = deploy(&mut engine, "Bounded Pump");
    let green = deploy(&mut engine, "Green Creature");

    // "Activate only once each turn" refuses the repeat, and the one activation
    // keeps both its characteristic part and its separate attack exception.
    committed(&send(&mut engine, activate(wall)));
    resolve(&mut engine);
    let characteristics = engine.current_characteristics(wall).unwrap();
    assert_eq!(characteristics.power.map(CheckedI64::get), Some(4));
    assert_eq!(characteristics.toughness.map(CheckedI64::get), Some(3));
    assert!(super::super::unblockable::can_attack_as_though_no_defender(
        &engine, wall
    ));
    refuse(&mut engine, activate(wall), 9_000_001);

    // A bounded limit admits exactly its count in the same turn.
    for _ in 0..3 {
        choose(
            &mut engine,
            activate(bounded),
            Target::Object(green),
            &[Target::Object(wall)],
        );
        resolve(&mut engine);
    }
    refuse(&mut engine, activate(bounded), 9_000_002);
    replay(&engine);
}

#[test]
fn any_target_domain_and_prevention() {
    shield_does_not_follow_a_new_incarnation();
    let mut engine = engine("Soldier");
    let medic = deploy(&mut engine, "Medic");
    let pinger = deploy(&mut engine, "Pinger");
    let creature = deploy(&mut engine, "Other Creature");
    let relic = deploy(&mut engine, "Kindred Relic");
    let hidden = object(&engine, "Changing Creature", ZoneKind::Hand);
    let illegal = [
        Target::Object(pinger),
        Target::Object(relic),
        Target::Object(hidden),
    ];
    for target in [
        Target::Object(creature),
        Target::Player(A),
        Target::Player(B),
    ] {
        choose(&mut engine, activate(medic), target, &illegal);
        resolve(&mut engine);
        let shield = engine
            .rules_query()
            .effects()
            .find(|(_, effect)| matches!(effect.kind, EffectKind::Prevention(_)))
            .unwrap()
            .0;
        choose(&mut engine, activate(pinger), target, &[]);
        resolve(&mut engine);
        assert!(
            engine.rules_query().effect(shield).is_none(),
            "one damage consumes the shield for {target:?}"
        );
    }
    let query = engine.rules_query();
    let ObjectRole::Permanent(permanent) = &query.object(creature).unwrap().role else {
        panic!("creature permanent")
    };
    assert_eq!(permanent.damage.marked.get(), 0);
    assert_eq!(engine.player(A).unwrap().life.get(), 20);
    assert_eq!(engine.player(B).unwrap().life.get(), 20);
    choose(&mut engine, activate(pinger), Target::Object(creature), &[]);
    resolve(&mut engine);
    let query = engine.rules_query();
    let ObjectRole::Permanent(permanent) = &query.object(creature).unwrap().role else {
        panic!("creature permanent")
    };
    assert_eq!(permanent.damage.marked.get(), 1, "depleted creature shield");
    let card = object(&engine, "Changing Creature", ZoneKind::Hand);
    committed(&send(&mut engine, MagicCommand::CastSpell { object: card }));
    let spell = *engine.stack_objects().last().unwrap();
    assert!(!super::super::query::target_matches(
        &engine,
        &TargetPredicate::Any,
        A,
        &ObjectReference::Live(medic),
        None,
        &TargetRef::Object(spell)
    ));
    resolve(&mut engine);
    choose(&mut engine, activate(pinger), Target::Player(B), &[]);
    resolve(&mut engine);
    assert_eq!(
        engine.player(B).unwrap().life.get(),
        19,
        "depleted shield no longer prevents damage"
    );
    replay(&engine);
    let id = engine.state.revision.0 + 1;
    committed(&engine.submit(meta(&engine, B, id), MagicCommand::Concede));
    assert!(!super::super::query::target_matches(
        &engine,
        &TargetPredicate::Any,
        B,
        &ObjectReference::Live(pinger),
        None,
        &TargetRef::Player(B)
    ));
    replay(&engine);
}

fn bounce(engine: &mut MagicEngine, target: ObjectId) {
    let card = object(engine, "Return", ZoneKind::Hand);
    choose(
        engine,
        MagicCommand::CastSpell { object: card },
        Target::Object(target),
        &[],
    );
    resolve(engine);
    assert!(engine.rules_query().object(target).is_none());
}

fn admission_source(types: &str, text: &str) -> String {
    let mut characteristics = String::new();
    if types.contains("Creature") {
        characteristics.push_str(r#", "power":"1", "toughness":"4""#);
    }
    if types.contains("Planeswalker") {
        characteristics.push_str(r#", "loyalty":"3""#);
    }
    if types.contains("Battle") {
        characteristics.push_str(r#", "defense":"4""#);
    }
    format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-000000009820","name":"Generic Admission Subject","layout":"normal","mana_cost":"{{0}}","type_line":"{types}","oracle_text":"{text}"{characteristics}}}"#
    )
}

fn admission_artifact(source: &str) -> Vec<u8> {
    crate::game::test_support::oracle_fixture_artifact(source)
}

const PREVENT: &str = "{0}: Prevent the next 1 damage that would be dealt to any target this turn.";

/// An artifact without a battle. Its second ability names permanent cards, so
/// the pack registers the Battle type.
fn battleless_artifact() -> Vec<u8> {
    let text = format!(
        "{PREVENT}\\n{{T}}: You may put a Goblin permanent card from your hand onto the battlefield."
    );
    admission_artifact(&admission_source("Artifact", &text))
}

/// The compiler refuses a printed battle. The engine refuses a catalog that
/// holds one, so no other producer of a pack can bring one in.
#[test]
fn unsupported_permanent_types_fail_shared_cardpack_admission() {
    for types in ["Battle", "Artifact Battle"] {
        let source = admission_source(types, PREVENT);
        let Err(crate::CardPackError::Compilation(coverage)) = CardPack::from_json_lines(&source)
        else {
            panic!("a printed battle compiles: {types}");
        };
        let details = coverage
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.detail.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            details,
            ["the engine has no defense counters, protector or Siege defeat for a battle"]
        );
    }
    let bytes = battleless_artifact();
    CardPack::from_artifact(&bytes).expect("a registered battle type without a battle");
    // A battle alone, and an artifact that is also a battle.
    for keeps_artifact in [false, true] {
        let mut loaded = vizier_content_magic::load_cardpack(&bytes).unwrap();
        let card_type = loaded
            .catalog
            .registries
            .card_types
            .id_for("Battle")
            .unwrap();
        let types = &mut loaded.catalog.faces[0].type_line.card_types;
        if !keeps_artifact {
            types.clear();
        }
        types.push(card_type);
        types.sort_by_key(|id| id.index());
        let expected = crate::CardPackError::UnsupportedPermanentType(card_type);
        assert_eq!(
            CardPack::from_compiled_catalog(
                loaded.catalog.clone(),
                loaded.ruleset.clone(),
                loaded.artifact_hash,
            ),
            Err(expected.clone())
        );
        // Recompute only this in-memory fixture's manifest, never publications.
        loaded.manifest.catalog_hash = loaded.catalog.canonical_hash();
        let changed = vizier_content_magic::encode_cardpack(&loaded).unwrap();
        assert_eq!(CardPack::from_artifact(&changed), Err(expected));
    }
    for types in ["Planeswalker", "Artifact Creature Planeswalker"] {
        let source = admission_source(types, PREVENT);
        let bytes = admission_artifact(&source);
        let loaded = vizier_content_magic::load_cardpack(&bytes).unwrap();
        CardPack::from_json_lines(&source).expect("printed planeswalker admitted");
        CardPack::from_compiled_catalog(loaded.catalog, loaded.ruleset, loaded.artifact_hash)
            .expect("compiled planeswalker admitted");
        CardPack::from_artifact(&bytes).expect("serialized planeswalker admitted");
    }
}

#[test]
fn unsupported_token_types_fail_shared_cardpack_admission() {
    let mut loaded = vizier_content_magic::load_cardpack(&battleless_artifact()).unwrap();
    let card_type = loaded
        .catalog
        .registries
        .card_types
        .id_for("Battle")
        .unwrap();
    let face = &mut loaded.catalog.faces[0];
    let token = vizier_content_magic::TokenDefinition {
        transform_into: None,
        id: vizier_content_magic::TokenDefId::from_index(0),
        name: face.name,
        mana_cost: face.mana_cost,
        colors: face.colors,
        printed_colors: Vec::new(),
        type_line: {
            let mut type_line = face.type_line.clone();
            type_line.card_types.push(card_type);
            type_line.card_types.sort_by_key(|id| id.index());
            type_line
        },
        power: None,
        toughness: None,
        loyalty: None,
        abilities: Vec::new(),
        keywords: Vec::new(),
        abilities_as_sentence: false,
        self_reference_is_creature: false,
        copy_changes: Vec::new(),
    };
    face.loyalty = None;
    face.defense = None;
    loaded.catalog.tokens.push(token);
    // Recompute only this in-memory fixture's manifest, never publications.
    loaded.manifest.catalog_hash = loaded.catalog.canonical_hash();
    let bytes = vizier_content_magic::encode_cardpack(&loaded).unwrap();
    let expected = crate::CardPackError::UnsupportedPermanentType(card_type);
    assert_eq!(
        CardPack::from_compiled_catalog(
            loaded.catalog.clone(),
            loaded.ruleset.clone(),
            loaded.artifact_hash,
        ),
        Err(expected.clone())
    );
    assert_eq!(CardPack::from_artifact(&bytes), Err(expected));
    loaded.catalog.tokens[0]
        .type_line
        .card_types
        .retain(|id| *id != card_type);
    loaded.manifest.catalog_hash = loaded.catalog.canonical_hash();
    let bytes = vizier_content_magic::encode_cardpack(&loaded).unwrap();
    CardPack::from_compiled_catalog(loaded.catalog, loaded.ruleset, loaded.artifact_hash)
        .expect("supported artifact token with an unused registered type");
    CardPack::from_artifact(&bytes).expect("supported serialized artifact token");
}

#[test]
fn supported_any_target_cards_pass_shared_cardpack_admission() {
    for types in ["Creature", "Artifact", "Artifact Creature", "Instant"] {
        let text = if types == "Instant" {
            "Generic Admission Subject deals 1 damage to any target."
        } else {
            "{0}: Prevent the next 1 damage that would be dealt to any target this turn."
        };
        let source = admission_source(types, text);
        let bytes = admission_artifact(&source);
        let loaded = vizier_content_magic::load_cardpack(&bytes).unwrap();
        CardPack::from_json_lines(&source).unwrap();
        CardPack::from_compiled_catalog(loaded.catalog, loaded.ruleset, loaded.artifact_hash)
            .unwrap();
        CardPack::from_artifact(&bytes).unwrap();
    }
}

fn required_target_survives_source_departure() {
    let mut engine = engine("Soldier");
    let instructor = deploy(&mut engine, "Instructor");
    let patient = deploy(&mut engine, "Changing Creature");
    choose(
        &mut engine,
        activate(instructor),
        Target::Object(patient),
        &[],
    );
    bounce(&mut engine, instructor);
    resolve(&mut engine);
    assert_eq!(
        engine.current_characteristics(patient).unwrap().power,
        Some(2.into())
    );
    replay(&engine);
}

fn shield_does_not_follow_a_new_incarnation() {
    let mut engine = engine("Soldier");
    let medic = deploy(&mut engine, "Medic");
    let pinger = deploy(&mut engine, "Pinger");
    let patient = deploy(&mut engine, "Other Creature");
    choose(&mut engine, activate(medic), Target::Object(patient), &[]);
    resolve(&mut engine);
    bounce(&mut engine, patient);
    let returned = deploy(&mut engine, "Other Creature");
    assert_ne!(patient, returned);
    choose(
        &mut engine,
        activate(pinger),
        Target::Object(returned),
        &[Target::Object(patient)],
    );
    resolve(&mut engine);
    let query = engine.rules_query();
    let ObjectRole::Permanent(permanent) = &query.object(returned).unwrap().role else {
        panic!("returned permanent")
    };
    assert_eq!(
        permanent.damage.marked.get(),
        1,
        "old shield cannot protect a new incarnation"
    );
    replay(&engine);
}

fn required_subtype_text_changes() {
    use crate::state::TextWordSubstitution;
    use vizier_content_magic::BasicLandType;
    let mut engine = engine("Island");
    let instructor = deploy(&mut engine, "Instructor");
    let island = deploy(&mut engine, "Changing Creature");
    let forest = deploy(&mut engine, "Forest Creature");
    let shift = object(&engine, "Land Shift", ZoneKind::Hand);
    choose(
        &mut engine,
        MagicCommand::CastSpell { object: shift },
        Target::Object(instructor),
        &[],
    );
    committed(&send(&mut engine, MagicCommand::PassPriority));
    let id = engine.state.revision.0 + 1;
    let MagicOutcome::SuspendedTextWord(decision) = send(&mut engine, MagicCommand::PassPriority)
    else {
        panic!("text word choice")
    };
    let answer = decision
        .choose(TextWordSubstitution::BasicLandType {
            from: BasicLandType::Island,
            to: BasicLandType::Forest,
        })
        .unwrap();
    committed(&engine.submit(meta(&engine, A, id), answer));
    choose(
        &mut engine,
        activate(instructor),
        Target::Object(forest),
        &[Target::Object(island)],
    );
    bounce(&mut engine, instructor);
    resolve(&mut engine);
    assert_eq!(
        engine.current_characteristics(forest).unwrap().power,
        Some(2.into())
    );
    assert_eq!(
        engine.current_characteristics(island).unwrap().power,
        Some(1.into())
    );
    replay(&engine);
}
