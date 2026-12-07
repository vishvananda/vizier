//! Real frozen replacement/prevention/query producers beside an ordinary payment.
use super::*;

fn announce(
    board: &mut Board,
    command: MagicCommand,
    target: Option<crate::Target>,
    last_mode: bool,
) {
    let mut outcome = board.driver.submit(
        &mut board.fixture.engine,
        PlayerId(1),
        command,
        String::new(),
    );
    for _ in 0..6 {
        let next = match outcome {
            MagicOutcome::Committed(_) => {
                board.driver.next_command += 1;
                return;
            }
            MagicOutcome::SuspendedVariables(ref choice) => choice.choose_x(1_i64.into()).unwrap(),
            MagicOutcome::SuspendedPayment(ref choice) => MagicCommand::ChoosePayment {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                choice: crate::ManaPaymentChoice::auto_pay(),
            },
            MagicOutcome::Suspended(ref choice) => choice.choose_single(target.unwrap()).unwrap(),
            MagicOutcome::SuspendedModes(ref choice) => {
                let mode = if last_mode {
                    choice.modes.last()
                } else {
                    choice.modes.first()
                }
                .unwrap();
                choice.choose_one(*mode).unwrap()
            }
            other => panic!("producer announcement: {other:?}"),
        };
        outcome = board
            .driver
            .submit(&mut board.fixture.engine, PlayerId(1), next, String::new());
    }
    panic!("producer announcement did not settle: {outcome:?}");
}

fn activate(board: &mut Board, name: &str, target: Option<crate::Target>, last_mode: bool) {
    let source = board.object(name, ZoneKind::Battlefield);
    announce(
        board,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        target,
        last_mode,
    );
    board.resolve();
}

#[test]
fn private_effect_payment_beside_native_draw_replacements() {
    for name in ["Ring of Ma'rûf", "Aladdin's Lamp"] {
        let mut previous = None;
        for hidden in ["Forest", "Mountain"] {
            let mut game = board(hidden, &[(name, PlayerId(1), ZoneKind::Battlefield)]);
            activate(&mut game, name, None, false);
            let result = game.payment();
            if let Some(previous) = &previous {
                assert_eq!(previous, &result);
            }
            previous = Some(result);
        }
    }
}

#[test]
fn private_effect_payment_beside_native_damage_query_and_prevention() {
    for name in ["Kjeldoran Royal Guard", "Al-abara's Carpet", "Scarecrow"] {
        let mut previous = None;
        for hidden in ["Forest", "Mountain"] {
            let mut game = board(hidden, &[(name, PlayerId(1), ZoneKind::Battlefield)]);
            activate(&mut game, name, None, false);
            let result = game.payment();
            if let Some(previous) = &previous {
                assert_eq!(previous, &result);
            }
            previous = Some(result);
        }
    }
}

#[test]
fn private_effect_payment_beside_native_destruction_and_untap_replacements() {
    for (name, target, last_mode) in [
        ("Pyramids", "Forest", true),
        ("Elvish Hunter", "Grizzly Bears", false),
        ("Shimian Night Stalker", "Grizzly Bears", false),
    ] {
        let mut previous = None;
        for hidden in ["Forest", "Mountain"] {
            let mut game = board(
                hidden,
                &[
                    (name, PlayerId(1), ZoneKind::Battlefield),
                    (target, PlayerId(1), ZoneKind::Battlefield),
                ],
            );
            let object = game.object(target, ZoneKind::Battlefield);
            if name == "Shimian Night Stalker" {
                game.driver
                    .enter_attack_declaration(&mut game.fixture.engine);
                game.driver.commit(
                    &mut game.fixture.engine,
                    PlayerId(1),
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: vec![object],
                        defender: PlayerId(2),
                        bands: Vec::new(),
                    },
                );
            }
            let target = crate::Target::Object(object);
            activate(&mut game, name, Some(target), last_mode);
            let result = game.payment();
            if let Some(previous) = &previous {
                assert_eq!(previous, &result);
            }
            previous = Some(result);
        }
    }
}

#[test]
fn private_effect_payment_beside_native_prevention_permission_and_dies_exile() {
    for name in ["Guardian Angel", "Disintegrate"] {
        let mut previous = None;
        for hidden in ["Forest", "Mountain"] {
            let mut game = board(
                hidden,
                &[
                    (name, PlayerId(1), ZoneKind::Hand),
                    ("Grizzly Bears", PlayerId(1), ZoneKind::Battlefield),
                ],
            );
            let source = game.object(name, ZoneKind::Hand);
            let target = crate::Target::Object(game.object("Grizzly Bears", ZoneKind::Battlefield));
            announce(
                &mut game,
                MagicCommand::CastSpell { object: source },
                Some(target),
                false,
            );
            game.resolve();
            let result = game.payment();
            if let Some(previous) = &previous {
                assert_eq!(previous, &result);
            }
            previous = Some(result);
        }
    }
}

fn resolve_source_choice(game: &mut Board, producer: &str, source: ObjectId) {
    let count = game
        .fixture
        .engine
        .objects_in(game.fixture.engine.location(ZoneKind::Stack, None))
        .len();
    for _ in 0..6 {
        // A resolution transaction can commit the choice before returning its
        // outcome. Read that accepted decision before attempting another pass.
        let outcome = if let Some(choice) = game.fixture.engine.pending_object_choice_decision() {
            MagicOutcome::SuspendedObjectChoice(choice)
        } else {
            let holder = game
                .fixture
                .engine
                .priority_holder()
                .expect("resolution priority");
            let outcome = game.driver.submit(
                &mut game.fixture.engine,
                holder,
                MagicCommand::PassPriority,
                String::new(),
            );
            // A committed prefix may still own a source-choice continuation.
            // Keep its command id until that decision has been answered.
            if matches!(outcome, MagicOutcome::Committed(_))
                && game
                    .fixture
                    .engine
                    .pending_object_choice_decision()
                    .is_none()
            {
                game.driver.next_command += 1;
            }
            outcome
        };
        if let MagicOutcome::SuspendedObjectChoice(choice) = outcome {
            let command = choice.choose(source).unwrap();
            let outcome = game.driver.submit(
                &mut game.fixture.engine,
                choice.authority,
                command,
                String::new(),
            );
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "{producer} source answer: {outcome:?}"
            );
            game.driver.next_command += 1;
        } else {
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "{producer} source choice: {outcome:?}"
            );
        }
        if game
            .fixture
            .engine
            .objects_in(game.fixture.engine.location(ZoneKind::Stack, None))
            .len()
            < count
        {
            return;
        }
    }
    panic!("{producer} chosen-source resolution did not finish");
}

#[test]
fn private_effect_payment_beside_native_redirection_and_reflection() {
    for name in ["Jade Monolith", "Eye for an Eye", "Blood of the Martyr"] {
        let mut previous = None;
        for hidden in ["Forest", "Mountain"] {
            let is_artifact = name == "Jade Monolith";
            let zone = if is_artifact {
                ZoneKind::Battlefield
            } else {
                ZoneKind::Hand
            };
            let mut game = board(
                hidden,
                &[
                    (name, PlayerId(1), zone),
                    ("Grizzly Bears", PlayerId(1), ZoneKind::Battlefield),
                ],
            );
            let source = game.object(name, zone);
            let creature = game.object("Grizzly Bears", ZoneKind::Battlefield);
            let command = if is_artifact {
                MagicCommand::ActivateAbility {
                    activation: crate::AbilityActivation {
                        source,
                        ability_ordinal: 0,
                    },
                }
            } else {
                MagicCommand::CastSpell { object: source }
            };
            announce(
                &mut game,
                command,
                Some(crate::Target::Object(creature)),
                false,
            );
            if name == "Blood of the Martyr" {
                game.resolve();
            } else {
                resolve_source_choice(&mut game, name, creature);
            }
            let result = game.payment();
            if let Some(previous) = &previous {
                assert_eq!(previous, &result);
            }
            previous = Some(result);
        }
    }
}

#[test]
fn private_effect_payment_exports_heroism_offer_and_declined_shield() {
    let mut previous = None;
    for hidden in ["Forest", "Mountain"] {
        let mut game = board(
            hidden,
            &[
                ("Heroism", PlayerId(1), ZoneKind::Battlefield),
                ("Savannah Lions", PlayerId(1), ZoneKind::Battlefield),
                ("Mons's Goblin Raiders", PlayerId(1), ZoneKind::Battlefield),
            ],
        );
        let source = game.object("Heroism", ZoneKind::Battlefield);
        let sacrifice = game.object("Savannah Lions", ZoneKind::Battlefield);
        let attacker = game.object("Mons's Goblin Raiders", ZoneKind::Battlefield);
        game.driver
            .enter_attack_declaration(&mut game.fixture.engine);
        game.driver.commit(
            &mut game.fixture.engine,
            PlayerId(1),
            MagicCommand::DeclareAttackers {
                attacker_defenders: Vec::new(),
                attackers: vec![attacker],
                defender: PlayerId(2),
                bands: Vec::new(),
            },
        );
        let outcome = game.driver.submit(
            &mut game.fixture.engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
            String::new(),
        );
        let MagicOutcome::SuspendedPayment(choice) = outcome else {
            panic!("Heroism sacrifice: {outcome:?}")
        };
        assert!(choice.sacrifices.contains(&sacrifice));
        game.driver.commit(
            &mut game.fixture.engine,
            PlayerId(1),
            MagicCommand::ChoosePayment {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                choice: crate::ManaPaymentChoice::AutoPay {
                    sacrifices: vec![sacrifice],
                },
            },
        );
        let engine = &mut game.fixture.engine;
        engine
            .state
            .instances
            .get_mut(engine.state.root_game)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .unlimited_mana = false;
        let mut offer = None;
        for _ in 0..2 {
            let outcome = game.driver.pass_holder(&mut game.fixture.engine);
            if let MagicOutcome::SuspendedPayment(payment) = outcome {
                offer = Some(payment);
                break;
            }
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        }
        let offer = offer.expect("Heroism payment offer");
        assert_eq!(offer.authority, PlayerId(1));
        assert!(offer.cancelable);
        assert!(matches!(
            offer.subject,
            crate::PaymentSubject::ResolutionAbility(_)
        ));
        let waiting = game.fixture.view();
        let graph = waiting.recipient().graph();
        let payment = graph
            .pending_payment
            .as_ref()
            .expect("Heroism recipient offer");
        assert_eq!(payment.decision_player, PlayerId(1));
        assert_eq!(
            payment.remaining,
            [
                crate::state::ManaRequirement::Generic(2_i64.into()),
                crate::state::ManaRequirement::Colored(crate::state::Color::Red, 1_i64.into()),
            ]
        );
        game.driver.commit(
            &mut game.fixture.engine,
            offer.authority,
            MagicCommand::ChoosePayment {
                decision_id: offer.id,
                decision_revision: offer.expected_revision,
                choice: crate::ManaPaymentChoice::Cancel,
            },
        );
        let graph = game
            .fixture
            .engine
            .semantic_reference_graph(PlayerId(1))
            .expect("Heroism graph export");
        let definition = game.fixture.engine.card_definition(attacker).unwrap();
        let target = graph
            .battlefield
            .iter()
            .find(|row| row.representation.card_definition() == Some(definition))
            .expect("red attacker");
        assert!(graph.effects.iter().any(|effect| {
            matches!(&effect.kind, EffectKind::Prevention(shield)
                if shield.predicate == Some(crate::state::SOURCE_COMBAT_DAMAGE_PREVENTION_PREDICATE))
                && effect.captured
                    == [crate::state::TypedValue::Object(
                        crate::SemanticObjectReference::Present(target.handle),
                    )]
        }));
        let result = (waiting, game.payment());
        if let Some(previous) = &previous {
            assert_eq!(previous, &result);
        }
        previous = Some(result);
    }
}

#[test]
fn private_effect_payment_keeps_departed_source_prevention_operand() {
    let mut previous = None;
    for hidden in ["Forest", "Mountain"] {
        let mut game = board(
            hidden,
            &[
                ("Horn of Deafening", PlayerId(1), ZoneKind::Battlefield),
                ("Grizzly Bears", PlayerId(1), ZoneKind::Battlefield),
                ("Unsummon", PlayerId(1), ZoneKind::Hand),
            ],
        );
        let creature = game.object("Grizzly Bears", ZoneKind::Battlefield);
        activate(
            &mut game,
            "Horn of Deafening",
            Some(crate::Target::Object(creature)),
            false,
        );
        let unsummon = game.object("Unsummon", ZoneKind::Hand);
        announce(
            &mut game,
            MagicCommand::CastSpell { object: unsummon },
            Some(crate::Target::Object(creature)),
            false,
        );
        game.resolve();
        assert!(game.fixture.engine.state.objects().get(creature).is_none());
        assert_ne!(game.object("Grizzly Bears", ZoneKind::Hand), creature);
        let graph = game
            .fixture
            .engine
            .semantic_reference_graph(PlayerId(1))
            .unwrap();
        let shield = graph.effects.iter().find(|effect| matches!(&effect.kind,
            EffectKind::Prevention(prevention)
                if prevention.predicate == Some(crate::state::SOURCE_COMBAT_DAMAGE_PREVENTION_PREDICATE)
        )).expect("Horn shield persists until end of turn after its target departs");
        assert!(
            matches!(
                shield.captured.as_slice(),
                [crate::state::TypedValue::Object(
                    crate::SemanticObjectReference::Snapshot(_)
                )]
            ),
            "shield retains the old occurrence rather than the card in hand"
        );
        // The shared proof sacrifices Lotus, then checks Fog preparation,
        // selected-prefix/whole payment and authoritative Pay with exact captures.
        let result = game.payment();
        if let Some(previous) = &previous {
            assert_eq!(previous, &result);
        }
        previous = Some(result);
    }
}

#[test]
fn private_effect_payment_keeps_departed_redirection_source() {
    let mut previous = None;
    for hidden in ["Forest", "Mountain"] {
        let mut game = board(
            hidden,
            &[
                ("Kjeldoran Royal Guard", PlayerId(1), ZoneKind::Battlefield),
                ("Unsummon", PlayerId(1), ZoneKind::Hand),
            ],
        );
        let guard = game.object("Kjeldoran Royal Guard", ZoneKind::Battlefield);
        activate(&mut game, "Kjeldoran Royal Guard", None, false);
        let unsummon = game.object("Unsummon", ZoneKind::Hand);
        announce(
            &mut game,
            MagicCommand::CastSpell { object: unsummon },
            Some(crate::Target::Object(guard)),
            false,
        );
        game.resolve();
        assert!(game.fixture.engine.state.objects().get(guard).is_none());
        assert_ne!(game.object("Kjeldoran Royal Guard", ZoneKind::Hand), guard);
        let graph = game
            .fixture
            .engine
            .semantic_reference_graph(PlayerId(1))
            .unwrap();
        let effect = graph.effects.iter().find(|effect| matches!(&effect.kind,
            EffectKind::Query(query)
                if query.query == crate::game::damage_redirection::ACTIVATED_UNBLOCKED_DAMAGE_REDIRECTION
        )).expect("Royal Guard's recorded rule persists until end of turn");
        assert!(
            matches!(
                effect.source,
                crate::SemanticCostSource::Object(crate::SemanticObjectReference::Snapshot(_))
            ),
            "redirection retains its departed source occurrence"
        );
        assert!(
            game.fixture
                .engine
                .unblocked_damage_redirectors(PlayerId(1))
                .unwrap()
                .is_empty(),
            "the retained Royal Guard source is natively inert"
        );
        let result = game.payment();
        if let Some(previous) = &previous {
            assert_eq!(previous, &result);
        }
        previous = Some(result);
    }
}
