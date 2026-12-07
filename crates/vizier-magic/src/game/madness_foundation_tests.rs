//! A madness cast retains its caster while a different player's pass starts resolution.
use super::test_support::{Driver, object_in};
use crate::state::{CastMethod, ObjectRole, RuleTag, ZoneKind};
use crate::{CardPack, MagicCommand, MagicEngine, MagicOutcome, Target, VariableSelection};
use vizier_core::{MatchId, PlayerId};

const DISCARD: &str = "00000000-0000-4000-8000-000000007239";
const MAD: &str = "00000000-0000-4000-8000-000000007240";
const TARGET: &str = "00000000-0000-4000-8000-000000007241";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007239","name":"Generic Discard Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target player discards a card."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007240","name":"Generic Madness Counter","layout":"normal","mana_cost":"{5}","type_line":"Instant","oracle_text":"Counter target spell.\nMadness {0}"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007241","name":"Generic Counter Target","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"You gain 2 life."}"#,
);

fn advance_to_choice(engine: &mut MagicEngine, driver: &mut Driver) {
    for _ in 0..8 {
        if engine.pending_object_choice_decision().is_some()
            || engine.pending_object_group_decision().is_some()
        {
            return;
        }
        let outcome = driver.pass_holder(engine);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_)
                    | MagicOutcome::SuspendedObjectChoice(_)
                    | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "{outcome:?}"
        );
    }
    panic!("discard or madness choice must arrive");
}

pub(super) fn madness_target_choice_preserves_caster_after_checkpoint() {
    for cost in ["0", "X"] {
        assert_targeted_cast(cost);
    }
}

fn assert_targeted_cast(cost: &str) {
    let source = CARDS.replace("Madness {0}", &format!("Madness {{{cost}}}"));
    let pack = CardPack::from_json_lines(&source).unwrap();
    let setup = crate::PuzzleSetup {
        life: [20, 20],
        cards: [
            (DISCARD, PlayerId(1)),
            (MAD, PlayerId(1)),
            (TARGET, PlayerId(2)),
        ]
        .map(|(oracle, owner)| crate::PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone: ZoneKind::Hand,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .into(),
    };
    let mut engine = MagicEngine::new_puzzle(MatchId([236; 16]), [236; 32], pack, &setup).unwrap();
    let mut driver = Driver::new();
    let discard = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, DISCARD);
    let mad = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, MAD);
    let target = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, TARGET);
    driver.pass_holder(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::CastSpell { object: target },
    );
    driver.pass_holder(&mut engine);
    driver.cast_target(
        &mut engine,
        PlayerId(1),
        discard,
        Target::Player(PlayerId(1)),
    );
    advance_to_choice(&mut engine, &mut driver);
    driver.checkpoint(&engine);
    driver.next_command = engine.pending_command_id().unwrap().0;
    let command = if let Some(choice) = engine.pending_object_group_decision() {
        MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: vec![mad],
        }
    } else {
        let choice = engine.pending_object_choice_decision().unwrap();
        MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object: mad,
        }
    };
    driver.commit(&mut engine, PlayerId(1), command);
    let _exiled = object_in(&engine, None, ZoneKind::Exile, MAD);
    advance_to_choice(&mut engine, &mut driver);
    let choice = engine.pending_object_choice_decision().unwrap();
    driver.next_command = engine.pending_command_id().unwrap().0;
    let mut outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object: choice.candidates[0],
        },
        String::new(),
    );
    if let MagicOutcome::SuspendedVariables(variables) = outcome {
        assert_eq!(cost, "X");
        assert_eq!(variables.variables[0].maximum.get(), 0);
        driver.checkpoint(&engine);
        outcome = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChooseVariables {
                decision_id: variables.id,
                decision_revision: variables.expected_revision,
                variables: vec![VariableSelection {
                    variable: crate::state::VariableId(0),
                    value: 0_i64.into(),
                }],
            },
            String::new(),
        );
    } else {
        assert_eq!(cost, "0");
    }
    let MagicOutcome::Suspended(targets) = outcome else {
        panic!("madness targets: {outcome:?}")
    };
    assert_eq!(targets.player, PlayerId(1));
    assert_eq!(engine.in_flight.as_ref().unwrap().meta.player, PlayerId(2));
    driver.checkpoint(&engine);
    let target = object_in(&engine, None, ZoneKind::Stack, TARGET);
    driver.commit(
        &mut engine,
        PlayerId(1),
        targets.choose_single(Target::Object(target)).unwrap(),
    );
    let spell = object_in(&engine, None, ZoneKind::Stack, MAD);
    let state = engine.state.objects().get(spell).unwrap();
    assert_eq!(
        state.representation.card_like().unwrap().face.cast_method,
        Some(super::madness::MADNESS_CAST),
        "the paid Madness marker accompanies the stack incarnation"
    );
    let copy = super::copy_spell_object::card_copy(
        &engine,
        &crate::state::ObjectReference::Live(spell),
        PlayerId(1),
        spell,
    )
    .expect("printed cost choice is copied");
    assert_eq!(
        copy.representation.card_like().unwrap().face.cast_method,
        Some(super::madness::MADNESS_CAST),
        "a spell copy retains the paid cost marker"
    );
    let ObjectRole::Spell(spell) = &engine.state.objects().get(spell).unwrap().role else {
        panic!("madness stack spell");
    };
    assert_eq!(spell.controller, PlayerId(1));
    assert_eq!(spell.cast_via, CastMethod::Alternative(RuleTag(70_235)));
    driver.resolve(&mut engine);
    assert!(engine.stack_objects().is_empty());
    assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 20);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .len(),
        2
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(2))))
            .len(),
        1
    );
}
