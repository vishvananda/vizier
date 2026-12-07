use super::*;

const CHILL: &str = "ae78d498-11c7-427f-9d13-3f1b7096f803";
const FROST: &str = "56ed6af3-8f85-4907-9364-eca71f21bb11";
const RAPID: &str = "63c7248e-a7a2-4e32-b4d2-55dbc63e51e5";
const SNOW: &str = "00000000-0000-4000-8000-000000008902";
const UNLIMITED: &str = include_str!("../../../../fixtures/cards/unlimited-candidates.jsonl");
const ICE: &str = include_str!("../../../../fixtures/cards/sets/ICE/candidates.jsonl");
const LEG: &str = include_str!("../../../../fixtures/cards/sets/LEG/candidates.jsonl");

fn cards() -> String {
    let mut lines = [BEARS, CHILL, FROST, RAPID]
        .iter()
        .map(|id| {
            UNLIMITED
                .lines()
                .chain(ICE.lines())
                .chain(LEG.lines())
                .find(|line| line.contains(id))
                .unwrap()
                .to_owned()
        })
        .collect::<Vec<_>>();
    lines.push(format!(r#"{{"oracle_id":"{SNOW}","name":"Snow Forest","layout":"normal","type_line":"Basic Snow Land — Forest","oracle_text":"{{T}}: Add {{G}}."}}"#));
    lines.join("\n")
}

#[test]
fn snow_maximum_requires_an_explicit_spell_contract() {
    let source = cards();
    for (capped, snow, expected) in [(false, false, 2), (true, false, 0), (true, true, 1)] {
        let source = if capped {
            source.clone()
        } else {
            source.replace(
                "X can't be greater than the number of snow lands you control.\\n",
                "",
            )
        };
        let lands = if snow {
            vec![BEARS, BEARS, SNOW]
        } else {
            vec![BEARS, BEARS]
        };
        let (mut engine, _, mut driver, objects, _) = setup_objects_with_source(
            MatchId(*b"explicit-x-cap!!"),
            &source,
            &[BEARS, BEARS, CHILL, SNOW],
            &[BEARS],
            &lands,
            &[],
        );
        driver.enter_attack_declaration(&mut engine);
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::DeclareAttackers {
                attacker_defenders: Vec::new(),
                attackers: objects[..2].to_vec(),
                defender: PlayerId(2),
                bands: Vec::new(),
            },
        );
        let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, CHILL);
        let range = engine.payable_x_range(PlayerId(1), spell).unwrap().unwrap();
        assert_eq!(range.minimum.get(), 0);
        assert_eq!(
            range.maximum.get(),
            expected,
            "capped={capped}, snow={snow}"
        );
    }
}

#[test]
fn unconditional_rampage_grants_stack_on_existing_rampage() {
    let source = cards();
    for (conditional, expected) in [(true, 1), (false, 2)] {
        let source = if conditional {
            source.clone()
        } else {
            source.replace(
                "Target creature gains first strike until end of turn. If it doesn't have rampage, that creature gains rampage 2 until end of turn. (Whenever the creature becomes blocked, it gets +2/+2 until end of turn for each creature blocking it beyond the first.)",
                "Target creature gains first strike and rampage 2 until end of turn.",
            )
        };
        let (mut engine, _, mut driver, objects, _) = setup_objects_with_source(
            MatchId(*b"explicit-grants!"),
            &source,
            &[FROST, RAPID],
            &[BEARS],
            &[FROST],
            &[],
        );
        driver.enter_main(&mut engine);
        let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, RAPID);
        driver.cast_target(&mut engine, PlayerId(1), spell, Target::Object(objects[0]));
        driver.pass_window(&mut engine);
        let current = engine.current_characteristics(objects[0]).unwrap();
        let count = current
            .abilities
            .iter()
            .filter(|id| {
                engine.pack.catalog().ability(**id).is_some_and(|a| {
                    a.traits
                        .contains(&vizier_content_magic::AbilityTrait::Rampage)
                })
            })
            .count();
        assert_eq!(count, expected, "conditional={conditional}");
    }
}

#[test]
fn redirected_target_legality_uses_the_original_spell_controller() {
    const SIMULACRUM: &str = "20d69989-7250-40c7-a064-8ed78ccbe556";
    const DEFLECTION: &str = "ec7ae9ed-dc5b-47ed-a4ad-086f3c7c377c";
    counter_draw_restrictions_reject_an_instant_without_drawing();
    counter_draw_fizzles_as_a_whole_when_its_only_target_leaves();
    destroy_draw_removes_draw_replacements_before_drawing();
    let source = [BEARS, SIMULACRUM, DEFLECTION]
        .iter()
        .map(|id| {
            UNLIMITED
                .lines()
                .chain(ICE.lines())
                .find(|line| line.contains(id))
                .unwrap()
        })
        .collect::<Vec<_>>()
        .join("\n");
    for opponent_has_creature in [false, true] {
        let opponent_battlefield = if opponent_has_creature {
            &[BEARS][..]
        } else {
            &[]
        };
        let (mut engine, initial, mut driver, creatures, _) = setup_objects_with_source(
            MatchId(*b"redirect-source!"),
            &source,
            &[BEARS, BEARS, SIMULACRUM],
            &[BEARS, DEFLECTION],
            &[BEARS, BEARS],
            opponent_battlefield,
        );
        driver.enter_main(&mut engine);
        let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SIMULACRUM);
        driver.cast_target(
            &mut engine,
            PlayerId(1),
            spell,
            Target::Object(creatures[0]),
        );
        let original = *engine.stack_objects().last().unwrap();
        driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
        let redirect = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, DEFLECTION);
        driver.cast_target(&mut engine, PlayerId(2), redirect, Target::Object(original));
        driver.commit(&mut engine, PlayerId(2), MagicCommand::PassPriority);
        let outcome = pass_once(&mut engine, &mut driver, PlayerId(1));
        let MagicOutcome::Suspended(decision) = outcome else {
            panic!("redirected target choice: {outcome:?}");
        };
        assert_eq!(decision.player, PlayerId(2));
        assert!(engine.project(PlayerId(1)).decision.is_none());
        assert!(engine.project(PlayerId(2)).decision.is_some());
        assert_eq!(decision.groups.len(), 1);
        assert_eq!(
            (decision.groups[0].minimum, decision.groups[0].maximum),
            (1, 1)
        );
        assert_eq!(
            decision.groups[0].legal_targets,
            [Target::Object(creatures[1])]
        );
        driver.commit(
            &mut engine,
            PlayerId(2),
            decision
                .choose_single(Target::Object(creatures[1]))
                .unwrap(),
        );
        let ObjectRole::Spell(spell) = &engine.state.objects().get(original).unwrap().role else {
            panic!("redirected spell remains on the stack");
        };
        assert_eq!(spell.controller, PlayerId(1));
        assert_eq!(
            spell.choices.targets().collect::<Vec<_>>(),
            [&crate::state::TargetRef::Object(creatures[1])]
        );
        driver.pass_window(&mut engine);
        assert!(engine.stack_objects().is_empty());
        assert_eq!(
            MagicEngine::production_replay(initial, engine.batches()).unwrap(),
            engine.state
        );
    }
}

const SEQUENCE: &str = "00000000-0000-4000-8000-000000008905";
const COUNTERSPELL: &str = "cc187110-1148-4090-bbb8-e205694a39f5";

fn sequence_source(text: &str) -> String {
    let mut lines = [BEARS, BOLT, COUNTERSPELL]
        .iter()
        .map(|id| {
            UNLIMITED
                .lines()
                .find(|line| line.contains(id))
                .unwrap()
                .to_owned()
        })
        .collect::<Vec<_>>();
    lines.push(format!(r#"{{"oracle_id":"{SEQUENCE}","name":"Generic Sequenced Spell","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"{}"}}"#,
        text.replace('\n', "\\n")));
    lines.join("\n")
}

pub(super) fn counter_draw_payment_resumes_both_choices_once_after_checkpoint() {
    counter_draw_payment_precedes_a_restorable_draw_replacement();
    for paid in [true, false] {
        let source =
            sequence_source("Counter target spell unless its controller pays {1}.\nDraw a card.");
        let (mut engine, _, mut driver, _, _) = setup_objects_with_source(
            MatchId(*b"counter-draw-pay"),
            &source,
            &[BOLT, BEARS],
            &[SEQUENCE, BEARS],
            &[],
            &[],
        );
        driver.enter_main(&mut engine);
        let bolt = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BOLT);
        driver.cast_target(&mut engine, PlayerId(1), bolt, Target::Player(PlayerId(2)));
        let target = *engine.stack_objects().last().unwrap();
        driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
        let counter = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, SEQUENCE);
        driver.cast_target(&mut engine, PlayerId(2), counter, Target::Object(target));
        let before = engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(2))))
            .len();
        driver.commit(&mut engine, PlayerId(2), MagicCommand::PassPriority);
        let MagicOutcome::SuspendedPayment(payment) = driver.pass_holder(&mut engine) else {
            panic!("counter payment");
        };
        assert_eq!(payment.player, PlayerId(1));
        driver.checkpoint(&engine);
        let answer = MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: if paid {
                crate::ManaPaymentChoice::auto_pay()
            } else {
                crate::ManaPaymentChoice::Cancel
            },
        };
        let meta = driver.meta(&engine, PlayerId(1));
        driver.commit(&mut engine, PlayerId(1), answer.clone());
        let after = engine.serialization_record();
        assert!(matches!(
            engine.submit(meta, answer),
            MagicOutcome::Committed(_)
        ));
        assert_eq!(
            engine.serialization_record(),
            after,
            "duplicate answer draws only once"
        );
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(2))))
                .len(),
            before - 1
        );
        assert_eq!(engine.stack_objects().contains(&target), paid);
        assert!(engine.pending_payment().is_none());
    }
}

fn counter_draw_restrictions_reject_an_instant_without_drawing() {
    for prefix in [
        "Counter target artifact spell.",
        "Counter target creature spell.",
    ] {
        let source = sequence_source(&format!("{prefix}\nDraw a card."));
        let (mut engine, _, mut driver, _, _) = setup_objects_with_source(
            MatchId(*b"counter-draw-bad"),
            &source,
            &[BOLT, BEARS],
            &[SEQUENCE, BEARS],
            &[],
            &[],
        );
        driver.enter_main(&mut engine);
        let bolt = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BOLT);
        driver.cast_target(&mut engine, PlayerId(1), bolt, Target::Player(PlayerId(2)));
        driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
        let counter = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, SEQUENCE);
        let before = engine.state.clone();
        assert!(matches!(
            driver.submit(
                &mut engine,
                PlayerId(2),
                MagicCommand::CastSpell { object: counter },
                String::new()
            ),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(engine.state, before);
    }
}

fn counter_draw_fizzles_as_a_whole_when_its_only_target_leaves() {
    for prefix in [
        "Counter target spell.",
        "Counter target spell unless its controller pays {1}.",
    ] {
        let source = sequence_source(&format!("{prefix}\nDraw a card."));
        let (mut engine, _, mut driver, _, _) = setup_objects_with_source(
            MatchId(*b"counter-draw-end"),
            &source,
            &[BOLT, COUNTERSPELL, BEARS],
            &[SEQUENCE, BEARS],
            &[],
            &[],
        );
        driver.enter_main(&mut engine);
        let bolt = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BOLT);
        driver.cast_target(&mut engine, PlayerId(1), bolt, Target::Player(PlayerId(2)));
        let target = *engine.stack_objects().last().unwrap();
        driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
        let counter = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, SEQUENCE);
        driver.cast_target(&mut engine, PlayerId(2), counter, Target::Object(target));
        driver.commit(&mut engine, PlayerId(2), MagicCommand::PassPriority);
        let response = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, COUNTERSPELL);
        driver.cast_target(&mut engine, PlayerId(1), response, Target::Object(target));
        let before = engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(2))))
            .len();
        driver.resolve(&mut engine);
        driver.checkpoint(&engine);
        driver.resolve(&mut engine);
        assert!(engine.stack_objects().is_empty());
        assert!(engine.pending_payment().is_none());
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(2))))
                .len(),
            before
        );
    }
}

fn destroy_draw_removes_draw_replacements_before_drawing() {
    const DENIAL: &str = "00000000-0000-4000-8000-000000008906";
    const REMOVED: &str = "00000000-0000-4000-8000-000000008907";
    for type_line in ["Enchantment", "Artifact"] {
        let denial = serde_json::json!({
            "oracle_id": DENIAL,
            "name": "Generic Draw Replacement",
            "mana_cost": "{0}",
            "layout": "normal",
            "type_line": type_line,
            "oracle_text": "If a player would draw a card, they reveal it instead. Then any other player may pay 2 life. If a player does, put that card into its owner's graveyard. Otherwise, that player draws a card."
        });
        let removed = serde_json::json!({
            "oracle_id": REMOVED,
            "name": "Generic Enchantment",
            "mana_cost": "{0}",
            "layout": "normal",
            "type_line": "Enchantment",
            "oracle_text": "You have no maximum hand size."
        });
        let source = format!(
            "{}\n{denial}\n{removed}",
            sequence_source("Destroy all enchantments.\nDraw a card.")
        );
        let (mut engine, _, mut driver, _, _) = setup_objects_with_source(
            MatchId(*b"destroy-draw-end"),
            &source,
            &[SEQUENCE, DENIAL, REMOVED, BEARS],
            &[BEARS],
            &[],
            &[],
        );
        driver.enter_main(&mut engine);
        for oracle in [REMOVED, DENIAL] {
            let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
            driver.commit(&mut engine, PlayerId(1), MagicCommand::CastSpell { object });
            driver.resolve(&mut engine);
        }
        let before = engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
            .len();
        let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SEQUENCE);
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: spell },
        );
        if type_line == "Artifact" {
            driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
            let outcome = driver.pass_holder(&mut engine);
            assert!(matches!(outcome, MagicOutcome::Committed(_)));
            let choice = engine
                .pending_replacement_decision()
                .expect("surviving draw replacement");
            assert_eq!(choice.player, PlayerId(2));
            driver.checkpoint(&engine);
            engine = MagicEngine::from_serialization_record(
                engine.pack.clone(),
                engine.serialization_record(),
            )
            .expect("restore after destruction before draw choice");
            driver.next_command = engine.in_flight.as_ref().unwrap().meta.command_id.0;
            driver.commit(&mut engine, PlayerId(2), choice.choose(0).unwrap());
        } else {
            driver.resolve(&mut engine);
        }
        assert!(engine.pending_replacement_decision().is_none());
        assert!(engine.stack_objects().is_empty());
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .len(),
            usize::from(type_line == "Artifact")
        );
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
                .len(),
            before - 1
        );
        driver.checkpoint(&engine);
    }
}

fn counter_draw_payment_precedes_a_restorable_draw_replacement() {
    const DENIAL: &str = "00000000-0000-4000-8000-000000008908";
    for (paid, deny_draw) in [(true, false), (true, true), (false, false), (false, true)] {
        let denial = serde_json::json!({
            "oracle_id": DENIAL,
            "name": "Generic Draw Replacement",
            "mana_cost": "{0}",
            "layout": "normal",
            "type_line": "Artifact",
            "oracle_text": "If a player would draw a card, they reveal it instead. Then any other player may pay 2 life. If a player does, put that card into its owner's graveyard. Otherwise, that player draws a card."
        });
        let source = format!(
            "{}\n{denial}",
            sequence_source("Counter target spell unless its controller pays {1}.\nDraw a card.")
        );
        let (mut engine, _, mut driver, _, _) = setup_objects_with_source(
            MatchId(*b"payment-draw-end"),
            &source,
            &[DENIAL, SEQUENCE, BEARS],
            &[BOLT, BEARS],
            &[],
            &[],
        );
        driver.enter_main(&mut engine);
        let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, DENIAL);
        driver.commit(&mut engine, PlayerId(1), MagicCommand::CastSpell { object });
        driver.resolve(&mut engine);
        driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
        let bolt = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, BOLT);
        driver.cast_target(&mut engine, PlayerId(2), bolt, Target::Player(PlayerId(1)));
        let target = *engine.stack_objects().last().unwrap();
        driver.commit(&mut engine, PlayerId(2), MagicCommand::PassPriority);
        let counter = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SEQUENCE);
        driver.cast_target(&mut engine, PlayerId(1), counter, Target::Object(target));
        let before = engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
            .len();
        driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
        let MagicOutcome::SuspendedPayment(payment) = driver.pass_holder(&mut engine) else {
            panic!("counter payment")
        };
        let outcome = driver.submit(
            &mut engine,
            PlayerId(2),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: if paid {
                    crate::ManaPaymentChoice::auto_pay()
                } else {
                    crate::ManaPaymentChoice::Cancel
                },
            },
            String::new(),
        );
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedReplacement(_)
            ),
            "{outcome:?}"
        );
        let choice = engine
            .pending_replacement_decision()
            .expect("draw replacement after payment");
        assert_eq!(choice.player, PlayerId(2));
        driver.checkpoint(&engine);
        driver.next_command = engine.in_flight.as_ref().unwrap().meta.command_id.0;
        let answer = choice.choose(u32::from(deny_draw)).unwrap();
        let meta = driver.meta(&engine, PlayerId(2));
        driver.commit(&mut engine, PlayerId(2), answer.clone());
        let record = engine.serialization_record();
        assert!(matches!(
            engine.submit(meta, answer),
            MagicOutcome::Committed(_)
        ));
        assert_eq!(engine.serialization_record(), record);
        assert_eq!(
            engine.player(PlayerId(2)).unwrap().life.get(),
            if deny_draw { 18 } else { 20 }
        );
        assert!(engine.pending_replacement_decision().is_none());
        assert!(engine.pending_payment().is_none());
        assert_eq!(engine.stack_objects().contains(&target), paid);
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
                .len(),
            before - 1
        );
        driver.checkpoint(&engine);
    }
}
