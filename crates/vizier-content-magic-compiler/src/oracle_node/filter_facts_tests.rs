//! Facts about an object that the shared predicate states.

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::{CardType, CreatureType};
use vizier_rules::{
    AttackedKind, BlockRole, IntegerComparison, KeywordFamilyFact, ObjectNumber, ObjectPredicate,
    ObjectQuality, ObjectStateFact, SharedQuality, SharedWith,
};

use super::bindings::Scope;
use super::context::Lowering;
use super::filter::{self, Input, Reads};

fn lowered(reads: Reads, filter: &ir::ObjectFilter) -> Option<filter::Filter> {
    filter::lower_reading(
        &mut Lowering::default(),
        &mut Scope::default(),
        reads,
        filter,
    )
    .ok()
}

fn announced() -> Reads {
    Reads {
        source: true,
        ..Reads::default()
    }
}

fn performed() -> Reads {
    Reads {
        source: true,
        computed: true,
        ..Reads::default()
    }
}

fn your_creatures() -> ir::ObjectSet {
    ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::CardType(CardType::Creature),
    }
}

fn shares(property: ir::DistinctProperty) -> ir::ObjectFilter {
    ir::ObjectFilter::Shares {
        property,
        with: ir::ObjectRef::Source,
    }
}

#[test]
fn a_quality_shared_with_the_source_is_one_atom_with_an_object_input() {
    let creature_type = lowered(announced(), &shares(ir::DistinctProperty::CreatureTypes))
        .expect("a target can read its source");
    assert_eq!(
        creature_type.predicate,
        Some(ObjectPredicate::Shares {
            quality: SharedQuality::Of(ObjectQuality::CreatureType),
            with: SharedWith::Object,
            input: 0,
        })
    );
    assert_eq!(creature_type.inputs, [Input::Source]);

    let color = lowered(
        performed(),
        &ir::ObjectFilter::SharesColorWith(ir::ObjectRef::Source),
    )
    .expect("a shared color");
    assert!(matches!(
        color.predicate,
        Some(ObjectPredicate::Shares {
            quality: SharedQuality::Of(ObjectQuality::Color),
            ..
        })
    ));

    // A number is not a quality, and a reader without a source cannot name it.
    assert!(lowered(announced(), &shares(ir::DistinctProperty::Powers)).is_none());
    assert!(lowered(Reads::default(), &shares(ir::DistinctProperty::Colors)).is_none());
}

#[test]
fn a_shared_type_names_only_the_listed_card_types() {
    let filter = ir::ObjectFilter::SharesTypeFrom {
        types: vec![CardType::Artifact, CardType::Land],
        with: ir::ObjectRef::Source,
    };
    let mask = vizier_content_magic::RegionCardType::Permanent(
        vizier_content_magic::PermanentType::Artifact,
    )
    .runtime_bit()
        | vizier_content_magic::RegionCardType::Permanent(
            vizier_content_magic::PermanentType::Land,
        )
        .runtime_bit();
    assert!(matches!(
        lowered(performed(), &filter).expect("card types").predicate,
        Some(ObjectPredicate::Shares {
            quality: SharedQuality::CardTypeAmong(found),
            ..
        }) if found == mask
    ));
    let none = ir::ObjectFilter::SharesTypeFrom {
        types: Vec::new(),
        with: ir::ObjectRef::Source,
    };
    assert!(lowered(performed(), &none).is_none());
}

#[test]
fn a_compared_set_is_one_input_of_a_performed_predicate() {
    let another = ir::ObjectFilter::SharesNameWithAnother(Box::new(your_creatures()));
    let selection = lowered(performed(), &another).expect("a set input");
    assert!(matches!(
        selection.predicate,
        Some(ObjectPredicate::Shares {
            quality: SharedQuality::Of(ObjectQuality::Name),
            with: SharedWith::AnotherOf,
            input: 0,
        })
    ));
    assert!(matches!(selection.inputs.as_slice(), [Input::Register(_)]));
    // A target has no program that computes the set, so its test finds it.
    let target = lowered(announced(), &another).expect("a set that is present");
    assert!(target.inputs.is_empty());
    assert!(matches!(
        target.predicate,
        Some(ObjectPredicate::SharesWithPresent {
            quality: SharedQuality::Of(ObjectQuality::Name),
            with: SharedWith::AnotherOf,
            ..
        })
    ));

    let common = ir::ObjectFilter::SharesMostCommonColor(Box::new(your_creatures()));
    assert!(matches!(
        lowered(performed(), &common)
            .expect("a count of colors")
            .predicate,
        Some(ObjectPredicate::Shares {
            with: SharedWith::MostCommonOf,
            ..
        })
    ));
}

#[test]
fn the_objects_of_a_cost_are_not_read_as_any_of_them() {
    let filter = ir::ObjectFilter::SharesWithAny {
        property: ir::DistinctProperty::CreatureTypes,
        with: Box::new(ir::ObjectSet::CostObjects {
            payment: ir::PaymentRef::Activation,
            component: vec![0],
            view: ir::CostObjectView::Performed,
            phase: ir::ObjectPhase::Before,
        }),
    };
    assert!(lowered(performed(), &filter).is_none());
}

#[test]
fn a_list_of_creature_types_is_a_union_of_subtype_atoms() {
    let filter = ir::ObjectFilter::MatchesAnyCreatureType {
        allowed: vec![CreatureType::Crab, CreatureType::Whale],
    };
    let lowered_list = lowered(Reads::default(), &filter).expect("listed types");
    assert_eq!(
        lowered_list.predicate,
        Some(ObjectPredicate::Any(vec![
            ObjectPredicate::Subtype(0),
            ObjectPredicate::Subtype(1),
        ]))
    );
    assert_eq!(
        lowered_list.inputs,
        [
            Input::Subtype("Crab".to_owned()),
            Input::Subtype("Whale".to_owned()),
        ]
    );
    let empty = ir::ObjectFilter::MatchesAnyCreatureType {
        allowed: Vec::new(),
    };
    assert!(lowered(Reads::default(), &empty).is_none());
}

fn cards() -> Reads {
    Reads {
        card_subtypes: true,
        ..Reads::default()
    }
}

fn family(family: ir::KeywordFamily) -> ir::ObjectFilter {
    ir::ObjectFilter::HasKeywordFamily(family)
}

#[test]
fn a_printed_keyword_cost_is_asked_of_cards_only() {
    let flashback = family(ir::KeywordFamily::Flashback);
    assert_eq!(
        lowered(cards(), &flashback).expect("a card").predicate,
        Some(ObjectPredicate::KeywordFamily(KeywordFamilyFact::Flashback))
    );
    // A permanent that copies another does not record the printed cost.
    assert!(lowered(performed(), &flashback).is_none());
}

#[test]
fn an_ability_keyword_is_asked_of_any_object() {
    for (name, fact) in [
        (ir::KeywordFamily::Toxic, KeywordFamilyFact::Toxic),
        (ir::KeywordFamily::Morph, KeywordFamilyFact::Morph),
        (ir::KeywordFamily::Cycling, KeywordFamilyFact::Cycling),
        (ir::KeywordFamily::Decayed, KeywordFamilyFact::Decayed),
    ] {
        assert_eq!(
            lowered(performed(), &family(name))
                .expect("abilities")
                .predicate,
            Some(ObjectPredicate::KeywordFamily(fact))
        );
    }
    // Every quality of hexproof is one marker.
    assert!(matches!(
        lowered(performed(), &family(ir::KeywordFamily::Hexproof))
            .expect("markers")
            .predicate,
        Some(ObjectPredicate::Any(members))
            if members.len() == 2 + vizier_content_magic::HexproofFromQuality::ALL.len()
    ));
    assert!(lowered(cards(), &family(ir::KeywordFamily::Ward)).is_none());
}

fn attacking(defenders: ir::AttackDefenders) -> ir::ObjectFilter {
    ir::ObjectFilter::AttackingDefender(Box::new(defenders))
}

#[test]
fn an_attacked_player_is_an_input_of_the_attack_atom() {
    let you = || ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    for (defenders, kind) in [
        (ir::AttackDefenders::Players(you()), AttackedKind::Player),
        (
            ir::AttackDefenders::PlayersAndPlaneswalkers(you()),
            AttackedKind::PlayerOrPlaneswalker,
        ),
        (
            ir::AttackDefenders::DefendingPlayers(you()),
            AttackedKind::DefendingPlayer,
        ),
        // The kind says that any player is meant.
        (
            ir::AttackDefenders::Players(ir::PlayerSet::All),
            AttackedKind::AnyPlayer,
        ),
    ] {
        let found = lowered(announced(), &attacking(defenders)).expect("a player input");
        assert_eq!(
            found.predicate,
            Some(ObjectPredicate::AttackingPlayer {
                defender: kind,
                input: 0,
            })
        );
        assert_eq!(found.inputs, [Input::Controller]);
    }
    // The atom names no object.
    let walker = attacking(ir::AttackDefenders::Objects(ir::ObjectFilter::Any));
    assert!(lowered(announced(), &walker).is_none());
}

#[test]
fn a_name_is_an_atom_where_the_reader_collects_names() {
    let name = ir::ObjectFilter::Name("Grizzly Bears".to_owned());
    let reads = Reads {
        names: true,
        ..Reads::default()
    };
    assert!(matches!(
        lowered(reads, &name).expect("a catalog name").predicate,
        Some(ObjectPredicate::CardName(_))
    ));
    assert!(lowered(Reads::default(), &name).is_none());
    assert!(lowered(reads, &ir::ObjectFilter::Name(" ".to_owned())).is_none());
}

fn this_turn(event: ir::ObjectHistory) -> ir::ObjectFilter {
    ir::ObjectFilter::History {
        event,
        window: ir::ObjectWindow::ThisTurn,
    }
}

#[test]
fn a_history_is_the_fact_that_the_engine_records_for_it() {
    let graveyard = Reads {
        arrivals: true,
        ..Reads::default()
    };
    let died = this_turn(ir::ObjectHistory::DiedOrPutFromBattlefield);
    assert_eq!(
        lowered(graveyard, &died)
            .expect("a graveyard card")
            .predicate,
        Some(ObjectPredicate::State(
            ObjectStateFact::PutIntoGraveyardFromBattlefieldThisTurn
        ))
    );
    // No other reader has cards whose arrival is this move.
    assert!(lowered(performed(), &died).is_none());
    assert!(lowered(performed(), &this_turn(ir::ObjectHistory::Attacked)).is_some());
    assert_eq!(
        lowered(graveyard, &this_turn(ir::ObjectHistory::Milled))
            .expect("a graveyard card")
            .predicate,
        Some(ObjectPredicate::State(ObjectStateFact::MilledThisTurn))
    );
    // No record of another turn.
    let since = ir::ObjectFilter::History {
        event: ir::ObjectHistory::Entered,
        window: ir::ObjectWindow::SinceLastTurnOf(ir::PlayerRef::AbilityController),
    };
    assert!(lowered(performed(), &since).is_none());
}

#[test]
fn a_block_is_asked_of_present_candidates_only() {
    let blocking = ir::ObjectFilter::BlockingObject(ir::ObjectRef::Source);
    let selection = lowered(performed(), &blocking).expect("a performed selection");
    assert_eq!(
        selection.predicate,
        Some(ObjectPredicate::BlockRelation {
            role: BlockRole::Blocker,
            input: 0,
        })
    );
    assert_eq!(selection.inputs, [Input::Source]);
    // A trigger subject can have left the battlefield.
    assert!(lowered(announced(), &blocking).is_none());
    let target = filter::lower_target_reading(
        &mut Lowering::default(),
        &mut Scope::default(),
        announced(),
        &ir::ObjectFilter::BlockedByObject(ir::ObjectRef::Source),
    )
    .expect("a target is present");
    assert_eq!(
        target.predicate,
        Some(ObjectPredicate::BlockRelation {
            role: BlockRole::Blocked,
            input: 0,
        })
    );
}

#[test]
fn a_compared_set_and_its_extreme_value_are_computed_before_the_test() {
    let one_of_them = ir::ObjectFilter::InSet(Box::new(your_creatures()));
    let member = lowered(performed(), &one_of_them).expect("a set input");
    assert_eq!(member.predicate, Some(ObjectPredicate::InSet { input: 0 }));
    assert!(matches!(member.inputs.as_slice(), [Input::Register(_)]));
    assert!(lowered(announced(), &one_of_them).is_none());

    let greatest = ir::ObjectFilter::Extreme {
        among: Box::new(your_creatures()),
        property: ir::Property::Power,
        highest: true,
    };
    let extreme = lowered(performed(), &greatest).expect("an aggregate");
    assert!(matches!(
        extreme.predicate,
        Some(ObjectPredicate::All(parts)) if matches!(
            parts.as_slice(),
            [
                ObjectPredicate::InSet { input: 0 },
                ObjectPredicate::CompareInput {
                    number: ObjectNumber::Power,
                    comparison: IntegerComparison::Equal,
                    input: 1,
                },
            ]
        )
    ));
    let target = lowered(announced(), &greatest).expect("a set that is present");
    assert!(target.inputs.is_empty());
    assert!(matches!(
        target.predicate,
        Some(ObjectPredicate::ExtremeAmongPresent {
            number: ObjectNumber::Power,
            highest: true,
            ..
        })
    ));
}

#[test]
fn attachments_are_asked_of_present_candidates() {
    let player = ir::ObjectFilter::AttachedToPlayer(ir::PlayerRef::AbilityController);
    let curse = lowered(performed(), &player).expect("a player input");
    assert_eq!(
        curse.predicate,
        Some(ObjectPredicate::AttachedToPlayer { input: 0 })
    );
    assert_eq!(curse.inputs, [Input::Controller]);
    let enchanted =
        ir::ObjectFilter::HasAttached(Box::new(ir::ObjectFilter::CardType(CardType::Enchantment)));
    assert!(matches!(
        lowered(performed(), &enchanted).expect("a test").predicate,
        Some(ObjectPredicate::HasAttached(_))
    ));
    // A trigger subject can have left, and "anything attached" has no test.
    assert!(lowered(announced(), &enchanted).is_none());
    assert!(lowered(announced(), &player).is_none());
    let anything = ir::ObjectFilter::HasAttached(Box::new(ir::ObjectFilter::Any));
    assert!(lowered(performed(), &anything).is_none());
}

#[test]
fn level_up_family_requires_live_battlefield_permanents() {
    let level_up = family(ir::KeywordFamily::LevelUp);
    let live = Reads {
        live_permanents: true,
        ..performed()
    };
    assert_eq!(
        lowered(live, &level_up).expect("live permanent").predicate,
        Some(ObjectPredicate::KeywordFamily(KeywordFamilyFact::LevelUp))
    );
    assert!(lowered(cards(), &level_up).is_none());
    assert!(lowered(performed(), &level_up).is_none());
    assert!(
        lowered(
            Reads {
                stack: true,
                ..Reads::default()
            },
            &level_up
        )
        .is_none()
    );
}

#[test]
fn venerated_teacher_lowers_the_v248_battlefield_filter() {
    use super::bindings::Bindings;
    use super::objects;
    use vizier_rules::Operation;

    fn contains(operations: &[Operation], predicate: &ObjectPredicate) -> bool {
        operations.iter().any(|operation| {
            matches!(operation, Operation::SelectMatching { predicate: found, .. } if found == predicate)
                || vizier_rules::register_flow::blocks(operation).into_iter().any(|block| contains(block, predicate))
        })
    }

    // This is the filter of the v248 production in the supplied grammar audit.
    let filter: ir::ObjectFilter = serde_json::from_value(serde_json::json!({
        "kind": "AllOf", "args": [
            {"kind": "CardType", "args": "Creature"},
            {"kind": "HasKeywordFamily", "args": "LevelUp"},
            {"kind": "ControlledBy", "args": {"kind": "One", "args": {"kind": "AbilityController"}}}
        ]
    }))
    .unwrap();
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    let expected = objects::zone_filter(
        &mut Lowering::default(),
        &mut scope,
        &ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        &ir::ObjectKind::Permanent,
        &filter,
    )
    .expect("v248 battlefield filter");
    let creature = vizier_content_magic::RegionCardType::Permanent(
        vizier_content_magic::PermanentType::Creature,
    )
    .runtime_bit();
    assert_eq!(
        expected.predicate,
        Some(ObjectPredicate::All(vec![
            ObjectPredicate::CardTypes(creature),
            ObjectPredicate::KeywordFamily(KeywordFamilyFact::LevelUp),
            ObjectPredicate::ControlledBy(0),
        ]))
    );
    assert_eq!(expected.inputs, [Input::Controller]);

    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "be118a2d-a27e-4174-86db-d9a2d304da2f",
        "name": "Venerated Teacher", "layout": "normal", "mana_cost": "{2}{U}",
        "type_line": "Creature — Human Wizard", "power": "2", "toughness": "2",
        "oracle_text": "When this creature enters, put two level counters on each creature you control with level up.",
        "keywords": []
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert_eq!(card.abilities.len(), 1);
    assert!(contains(
        &card.abilities[0].program.operations,
        expected.predicate.as_ref().unwrap()
    ));
}

#[test]
fn turned_face_up_requires_the_candidate_and_one_occurrence_this_turn() {
    let mut condition = serde_json::json!({
        "kind": "Condition", "args": {
            "kind": "Compare", "args": {
                "left": {"kind": "EventHistory", "args": {
                    "event": {"Object": {
                        "event": "TurnsFaceUp",
                        "objects": {"kind": "SameObject", "args": {"kind": "Candidate"}}
                    }},
                    "measure": "Occurrences", "window": "ThisTurn"
                }},
                "test": {"kind": "Compare", "args": {
                    "comparison": "GreaterOrEqual", "value": {"kind": "Constant", "args": 1}
                }}
            }
        }
    });
    let read = |value: &serde_json::Value| {
        let filter: ir::ObjectFilter = serde_json::from_value(value.clone()).unwrap();
        lowered(announced(), &filter).and_then(|result| result.predicate)
    };
    assert_eq!(
        read(&condition),
        Some(ObjectPredicate::State(
            ObjectStateFact::TurnedFaceUpThisTurn
        ))
    );
    let compare = &mut condition["args"]["args"];
    compare["test"]["args"]["value"]["args"] = 2.into();
    assert!(read(&condition).is_none());
    let compare = &mut condition["args"]["args"];
    compare["test"]["args"]["value"]["args"] = 1.into();
    compare["left"]["args"]["window"] = "ThisGame".into();
    assert!(read(&condition).is_none());
    let history = &mut condition["args"]["args"]["left"]["args"];
    history["window"] = "ThisTurn".into();
    history["event"]["Object"]["objects"]["args"]["kind"] = "Source".into();
    assert!(read(&condition).is_none());
}
