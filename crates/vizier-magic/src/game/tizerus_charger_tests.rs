use crate::game::test_support::{Driver, floating_step, node_fixture_pack, object_in};
use crate::game::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, ManaPaymentChoice,
    VariableSelection,
};
use crate::state::{GameInt, VariableId, ZoneKind};
use crate::{PuzzleCard, PuzzleSetup};
use vizier_content_magic::CounterKind;
use vizier_core::{MatchId, PlayerId};

const CHARGER: &str = "8f94754d-fb2a-4634-a1de-049c82fa6f30";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const SOURCES: &str = concat!(
    r#"{"oracle_id":"8f94754d-fb2a-4634-a1de-049c82fa6f30","name":"Tizerus Charger","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Pegasus","oracle_text":"Escape—{4}{B}, Exile five other cards from your graveyard. (You may cast this card from your graveyard for its escape cost.)\nThis creature escapes with your choice of a +1/+1 counter or a flying counter on it.","keywords":["Escape"],"power":"3","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"56719f6a-1a6c-4c0a-8d21-18f7d7350b68","name":"Swamp","layout":"normal","mana_cost":"","type_line":"Basic Land — Swamp","oracle_text":"({T}: Add {B}.)","keywords":[],"produced_mana":["B"]}"#,
);

fn fixture(escape: bool) -> (MagicEngine, Driver) {
    let pack = node_fixture_pack(SOURCES);
    let mut cards = Vec::new();
    let mut add = |oracle, owner, zone| {
        cards.push(PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        });
    };
    let player = PlayerId(1);
    add(
        CHARGER,
        player,
        if escape {
            ZoneKind::Graveyard
        } else {
            ZoneKind::Hand
        },
    );
    for _ in 0..5 {
        add(SWAMP, player, ZoneKind::Battlefield);
        add(SWAMP, player, ZoneKind::Graveyard);
    }
    for owner in [player, PlayerId(2)] {
        for _ in 0..4 {
            add(SWAMP, owner, ZoneKind::Library);
        }
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([143; 16]),
        [143; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    (engine, driver)
}

fn float_mana(engine: &mut MagicEngine, driver: &mut Driver, count: usize) {
    let swamps = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    assert_eq!(swamps.len(), 5);
    for source in swamps.into_iter().take(count) {
        driver.commit(
            engine,
            PlayerId(1),
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source,
                    ability_ordinal: 0,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        );
    }
}

fn count(engine: &MagicEngine, object: vizier_core::ObjectId, kind: CounterKind) -> i64 {
    engine
        .state
        .active_object(object)
        .unwrap()
        .counters
        .get(&super::source_counter::kind_id(kind))
        .copied()
        .unwrap_or(GameInt::ZERO)
        .get()
}

#[test]
fn tizerus_charger_escape_choices_and_ordinary_cast() {
    for answer in [Some(0), Some(1), None] {
        let escape = answer.is_some();
        let (mut engine, mut driver) = fixture(escape);
        let player = PlayerId(1);
        float_mana(&mut engine, &mut driver, if escape { 5 } else { 3 });
        let source = object_in(
            &engine,
            Some(player),
            if escape {
                ZoneKind::Graveyard
            } else {
                ZoneKind::Hand
            },
            CHARGER,
        );
        if escape {
            let outcome = driver.submit(
                &mut engine,
                player,
                MagicCommand::CastSpell { object: source },
                String::new(),
            );
            let MagicOutcome::SuspendedPayment(pending) = outcome else {
                panic!("escape payment: {outcome:?}");
            };
            let selected = engine.plan_object_payment_for_fixture(&pending).unwrap();
            assert_eq!(selected.len(), 5);
            assert!(!selected.contains(&source));
            let Some(MagicCommand::ChoosePayment {
                decision_id,
                decision_revision,
                choice: ManaPaymentChoice::Pay(mut payment),
            }) = floating_step(&engine, &pending)
            else {
                panic!("escape needs a floating mana payment");
            };
            payment.sacrifices = selected;
            driver.commit(
                &mut engine,
                player,
                MagicCommand::ChoosePayment {
                    decision_id,
                    decision_revision,
                    choice: ManaPaymentChoice::Pay(payment),
                },
            );
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Exile, None))
                    .len(),
                5
            );
        } else {
            driver.commit(
                &mut engine,
                player,
                MagicCommand::CastSpell { object: source },
            );
        }
        driver.pass_holder(&mut engine);
        let outcome = driver.pass_holder(&mut engine);
        if let Some(answer) = answer {
            assert!(
                matches!(outcome, MagicOutcome::SuspendedVariables(_)),
                "{outcome:?}"
            );
            let choice = engine.pending_variable_decision().unwrap();
            assert_eq!(choice.player, player);
            assert_eq!(choice.variables.len(), 1);
            assert_eq!(choice.variables[0].minimum.get(), 0);
            assert_eq!(choice.variables[0].maximum.get(), 1);
            driver.commit(
                &mut engine,
                player,
                MagicCommand::ChooseVariables {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    variables: vec![VariableSelection {
                        variable: VariableId(0),
                        value: GameInt::new(answer),
                    }],
                },
            );
        } else {
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "ordinary cast must not ask for an entry choice: {outcome:?}"
            );
            assert!(engine.pending_variable_decision().is_none());
        }
        let entered = object_in(&engine, None, ZoneKind::Battlefield, CHARGER);
        assert_eq!(
            count(&engine, entered, CounterKind::PlusOnePlusOne),
            i64::from(answer == Some(0))
        );
        assert_eq!(
            count(&engine, entered, CounterKind::Flying),
            i64::from(answer == Some(1))
        );
        let current = engine.current_characteristics(entered).unwrap();
        assert_eq!(
            current.power,
            Some(GameInt::new(if answer == Some(0) { 4 } else { 3 }))
        );
        assert_eq!(
            current.toughness,
            Some(GameInt::new(if answer == Some(0) { 3 } else { 2 }))
        );
        let flying = engine
            .pack
            .catalog()
            .registries
            .keywords
            .id_for("Flying")
            .unwrap();
        assert_eq!(current.keywords.contains(&flying), answer == Some(1));
    }
}

#[test]
fn escaped_charger_spell_copy_enters_without_escape_choice() {
    use crate::game::PositionEdit;
    use crate::state::{CastMethod, ObjectRole};

    let (mut engine, mut driver) = fixture(true);
    let player = PlayerId(1);
    float_mana(&mut engine, &mut driver, 5);
    let source = object_in(&engine, Some(player), ZoneKind::Graveyard, CHARGER);
    let outcome = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object: source },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(pending) = outcome else {
        panic!("escape payment: {outcome:?}");
    };
    let selected = engine.plan_object_payment_for_fixture(&pending).unwrap();
    assert_eq!(selected.len(), 5);
    let Some(MagicCommand::ChoosePayment {
        decision_id,
        decision_revision,
        choice: ManaPaymentChoice::Pay(mut payment),
    }) = floating_step(&engine, &pending)
    else {
        panic!("escape needs a floating mana payment");
    };
    payment.sacrifices = selected;
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id,
            decision_revision,
            choice: ManaPaymentChoice::Pay(payment),
        },
    );
    let original = *engine.stack_objects().last().unwrap();
    let ObjectRole::Spell(spell) = &engine.state.active_object(original).unwrap().role else {
        panic!("original spell");
    };
    assert_eq!(
        spell.cast_via,
        CastMethod::Alternative(super::escape::ESCAPE_CAST)
    );
    let mut draft = engine.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::CopyStackSpell {
                object: original,
                controller: player,
            }],
        )
        .unwrap();
    let copy = *draft.engine().stack_objects().last().unwrap();
    assert_ne!(copy, original);
    let ObjectRole::Spell(spell) = &draft.engine().state.active_object(copy).unwrap().role else {
        panic!("copied spell");
    };
    assert_eq!(spell.cast_via, CastMethod::Copy);
    let mut engine = draft.fork(1, MatchId([144; 16])).unwrap();

    driver.pass_holder(&mut engine);
    let outcome = driver.pass_holder(&mut engine);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "copy entry: {outcome:?}"
    );
    assert!(engine.pending_variable_decision().is_none());
    assert_eq!(engine.stack_objects(), [original]);
    let copied_permanent = object_in(&engine, None, ZoneKind::Battlefield, CHARGER);
    assert_eq!(
        count(&engine, copied_permanent, CounterKind::PlusOnePlusOne),
        0
    );
    assert_eq!(count(&engine, copied_permanent, CounterKind::Flying), 0);

    driver.pass_holder(&mut engine);
    let outcome = driver.pass_holder(&mut engine);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedVariables(_)),
        "escaped entry: {outcome:?}"
    );
    let choice = engine.pending_variable_decision().unwrap();
    assert_eq!(choice.spell, original);
    assert_eq!(choice.player, player);
    assert_eq!(choice.variables.len(), 1);
    assert_eq!(
        (
            choice.variables[0].minimum.get(),
            choice.variables[0].maximum.get()
        ),
        (0, 1)
    );
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ChooseVariables {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            variables: vec![VariableSelection {
                variable: VariableId(0),
                value: GameInt::new(1),
            }],
        },
    );
    let permanents = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let original_permanent = *permanents
        .iter()
        .find(|&&object| {
            object != copied_permanent
                && engine.state.active_object(object).is_some_and(|state| {
                    state
                        .counters
                        .contains_key(&super::source_counter::kind_id(CounterKind::Flying))
                })
        })
        .unwrap();
    assert_eq!(
        count(&engine, original_permanent, CounterKind::PlusOnePlusOne),
        0
    );
    assert_eq!(count(&engine, original_permanent, CounterKind::Flying), 1);
    assert_eq!(
        count(&engine, copied_permanent, CounterKind::PlusOnePlusOne),
        0
    );
    assert_eq!(count(&engine, copied_permanent, CounterKind::Flying), 0);
}
