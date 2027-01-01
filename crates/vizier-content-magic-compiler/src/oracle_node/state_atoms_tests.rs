//! State atoms of the shared predicate, of static selectors and of cast
//! triggers.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::{StaticObjectFilter, StaticSelectorDefinition};
use vizier_rules::{ObjectPredicate, ObjectStateFact};

use super::bindings::Scope;
use super::context::Lowering;
use super::tests::probe_source;
use super::{CompilePath, filter};

fn compiled(type_line: &str, text: &str) -> Option<crate::CompiledCard> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source(type_line, text), &rules);
    let card = result.ok()?;
    assert_eq!(path, CompilePath::Node, "{text}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Some(card)
}

fn selector(text: &str) -> StaticSelectorDefinition {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000cc02", "name": "State Selector",
        "layout": "normal", "type_line": "Creature — Wizard", "mana_cost": "{2}{G}",
        "power": "2", "toughness": "3", "oracle_text": text,
    })
    .to_string();
    let ruleset = crate::default_ruleset().unwrap();
    let card = crate::compile_json_line(&source, &ruleset).unwrap();
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&artifact).unwrap();
    loaded.catalog.abilities[0].static_contributions[0]
        .selector
        .clone()
}

#[test]
fn each_supported_state_is_one_atom() {
    use ir::ObjectState as S;
    for (state, fact) in [
        (S::Commander, ObjectStateFact::Commander),
        (S::Enchanted, ObjectStateFact::Enchanted),
        (S::Equipped, ObjectStateFact::Equipped),
        (S::FaceDown, ObjectStateFact::FaceDown),
        (S::Blocked, ObjectStateFact::Blocked),
        (S::Unblocked, ObjectStateFact::Unblocked),
        (S::PowerBelowToughness, ObjectStateFact::PowerBelowToughness),
        (
            S::PowerEqualsToughness,
            ObjectStateFact::PowerEqualsToughness,
        ),
        (S::Suspected, ObjectStateFact::Suspected),
        (S::Harnessed, ObjectStateFact::Harnessed),
        (S::Suspended, ObjectStateFact::Suspended),
        (S::Prepared, ObjectStateFact::Prepared),
        (S::Renowned, ObjectStateFact::Renowned),
        (S::Monstrous, ObjectStateFact::Monstrous),
        (S::Saddled, ObjectStateFact::Saddled),
        (S::Kicked, ObjectStateFact::Kicked),
        (S::KickedTwice, ObjectStateFact::KickedTwice),
        (S::Goaded, ObjectStateFact::Goaded),
        (S::PowerAboveBase, ObjectStateFact::PowerAboveBase),
        (
            S::PowerDiffersFromBase,
            ObjectStateFact::PowerDiffersFromBase,
        ),
    ] {
        let lowered = filter::lower_filter(
            &mut Lowering::default(),
            &mut Scope::default(),
            &ir::ObjectFilter::State(state),
        )
        .unwrap();
        assert_eq!(lowered.predicate, Some(ObjectPredicate::State(fact)));
        assert_eq!(ObjectStateFact::from_tag(fact.tag()), Some(fact));
    }
    // Which face is up is a fact of the card or token, so the card property
    // atom reads it.
    let lowered = filter::lower_filter(
        &mut Lowering::default(),
        &mut Scope::default(),
        &ir::ObjectFilter::State(S::Transformed),
    )
    .unwrap();
    assert_eq!(
        lowered.predicate,
        Some(ObjectPredicate::CardProperty(
            vizier_rules::CardProperty::Transformed
        ))
    );
    // The history of the turn holds each block (rule 509.1).
    let lowered = filter::lower_filter(
        &mut Lowering::default(),
        &mut Scope::default(),
        &ir::ObjectFilter::State(S::BlockedThisTurn),
    )
    .unwrap();
    assert!(
        !matches!(
            lowered.predicate,
            None | Some(ObjectPredicate::State(_) | ObjectPredicate::CardProperty(_))
        ),
        "{:?}",
        lowered.predicate
    );
    for state in [S::HasAdventure, S::Worthy] {
        assert!(
            filter::lower_filter(
                &mut Lowering::default(),
                &mut Scope::default(),
                &ir::ObjectFilter::State(state),
            )
            .is_err(),
            "{state:?}"
        );
    }
}

#[test]
fn a_selection_and_a_condition_read_the_state() {
    let card = compiled(
        "Sorcery",
        "Destroy all creatures and planeswalkers except for commanders.",
    )
    .expect("commander exclusion");
    let program = format!("{:?}", card.abilities[0].program);
    assert!(program.contains("Not(State(Commander))"), "{program}");

    let card = compiled(
        "Enchantment",
        "At the beginning of your upkeep, if you control a commander, you gain 1 life.",
    )
    .expect("commander count");
    let ability = format!("{:?}", card.abilities[0]);
    assert!(ability.contains("State(Commander)"), "{ability}");
}

#[test]
fn a_static_ability_selects_by_a_settled_state() {
    let typed = selector("Commander creatures you control get +2/+2 and have indestructible.");
    assert_eq!(
        typed.object_filter,
        Some(StaticObjectFilter::State(ObjectStateFact::Commander))
    );
    assert_eq!(typed.permanent_types.len(), 1);

    let untyped = selector("Commanders you control have menace and deathtouch.");
    assert_eq!(
        untyped.object_filter,
        Some(StaticObjectFilter::State(ObjectStateFact::Commander))
    );
    assert!(untyped.permanent_types.is_empty());

    let face_down = selector("Face-down creatures get +1/+1.");
    assert_eq!(
        face_down.object_filter,
        Some(StaticObjectFilter::State(ObjectStateFact::FaceDown))
    );
    for fact in [
        ObjectStateFact::Commander,
        ObjectStateFact::FaceDown,
        ObjectStateFact::Renowned,
    ] {
        let tag = StaticObjectFilter::State(fact).runtime_tag();
        assert_eq!(
            StaticObjectFilter::from_runtime_tag(tag),
            Some(StaticObjectFilter::State(fact))
        );
    }
    // A rule compares power with toughness after the layers.
    let compared = StaticObjectFilter::State(ObjectStateFact::PowerBelowToughness);
    assert_eq!(
        StaticObjectFilter::from_runtime_tag(compared.runtime_tag()),
        Some(compared)
    );
    let unsettled = StaticObjectFilter::State(ObjectStateFact::Damaged);
    assert_eq!(
        StaticObjectFilter::from_runtime_tag(unsettled.runtime_tag()),
        None
    );
}

#[test]
fn a_cast_trigger_reads_that_the_spell_was_kicked() {
    let card = compiled(
        "Creature — Beast",
        "Whenever you cast a kicked spell, you gain 2 life.",
    )
    .expect("kicked spell trigger");
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(
        trigger.observation_condition,
        Some(crate::TriggerObservationCondition::SpellCardProperty(
            vizier_rules::CardProperty::WasKicked
        ))
    );
}

/// The permanent keeps how often its spell was kicked (rules 400.7d and
/// 702.33d), so its own ability can read it.
#[test]
fn a_permanent_reads_that_its_spell_was_kicked() {
    let text = "At the beginning of the end step, if this creature wasn't kicked, sacrifice it.";
    let card = compiled("Creature — Elemental", text).expect(text);
    let ability = format!("{:?}", card.abilities[0]);
    assert!(ability.contains("Kicked"), "{ability}");
}

/// The engine prices a face-down cast by the cost rules of permanents
/// (rules 601.2f and 702.37c), and the rule reads that the spell is face down.
#[test]
fn a_cost_rule_reads_that_a_spell_is_cast_face_down() {
    use vizier_content_magic::{SpellCostPayer, StaticCostModifier, decode_static_cost_modifier};
    let text = "Face-down creature spells you cast cost {1} less to cast.";
    let card = compiled("Enchantment", text).expect(text);
    let [ability] = card.abilities.as_slice() else {
        panic!("{text}: one ability");
    };
    let Ok(StaticCostModifier::FilteredSpellAdjustment {
        payer,
        predicate: Some(predicate),
        generic,
        increase,
        count,
        ..
    }) = decode_static_cost_modifier(&ability.program)
    else {
        panic!("{text}: {:?}", ability.program);
    };
    assert_eq!(payer, SpellCostPayer::SourceController);
    assert_eq!((generic, increase, count), (1, false, None));
    let mut face_down = false;
    predicate.visit(&mut |part| {
        face_down |= matches!(part, ObjectPredicate::State(ObjectStateFact::FaceDown));
    });
    assert!(face_down, "{predicate:?}");
}

#[test]
fn a_reader_that_cannot_answer_the_state_refuses() {
    for (type_line, text) in [
        // Last known information keeps no combat role.
        (
            "Creature — Kor Artificer",
            "Whenever a blocked creature you control dies, draw a card.",
        ),
        // The source can have left when the trigger checks its condition again.
        (
            "Creature — Human Druid",
            "At the beginning of each upkeep, if this creature is blocked, create a 1/1 green Saproling creature token.",
        ),
    ] {
        assert!(compiled(type_line, text).is_none(), "{text}");
    }
}

/// Rule 603.10a: last known information keeps what was attached.
#[test]
fn a_departed_object_answers_what_was_attached_to_it() {
    for (type_line, text) in [
        (
            "Creature — Kor Artificer",
            "Whenever an equipped creature you control dies, draw a card.",
        ),
        (
            "Creature — Human Druid",
            "At the beginning of each upkeep, if this creature is enchanted, create a 1/1 green Saproling creature token.",
        ),
    ] {
        assert!(compiled(type_line, text).is_some(), "{text}");
    }
}
