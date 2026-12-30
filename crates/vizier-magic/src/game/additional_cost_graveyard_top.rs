use vizier_content_magic::CardTypeId;

use super::{MagicEngine, ObjectId, PlayerId, ZoneKind};

impl MagicEngine {
    pub(super) fn graveyard_top_object(&self, player: PlayerId) -> Option<ObjectId> {
        self.objects_in(self.location(ZoneKind::Graveyard, Some(player)))
            .last()
            .copied()
    }

    /// The card of this type that the player put there last (rule 404.2). One
    /// walk down the graveyard that stops at the first such card.
    pub(super) fn graveyard_top_of_type(
        &self,
        player: PlayerId,
        card_type: CardTypeId,
    ) -> Option<ObjectId> {
        self.objects_in(self.location(ZoneKind::Graveyard, Some(player)))
            .iter()
            .rev()
            .copied()
            .find(|object| self.exile_graveyard_object_matches(*object, &[card_type], None, None))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::state::ObjectReference;
    use crate::state::ZoneKind;
    use crate::{
        AbilityActivation, CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine,
        MagicOutcome, ManaPaymentChoice, PuzzleCard, PuzzleSetup,
    };
    use vizier_content_magic::AdditionalCostDefinition;
    use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

    use super::super::super::test_support::object_in;

    const SOURCE: &str = "00000000-0000-4000-8000-000000001399";
    const CARD: &str = "00000000-0000-4000-8000-000000001398";
    const CARDS: &str = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001399","name":"Generic Graveyard Top Cost","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{1}, Exile the top card of your graveyard: You gain 1 life.","keywords":[],"produced_mana":null}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001398","name":"Test Graveyard Card","layout":"normal","mana_cost":"{1}","type_line":"Creature","oracle_text":"","power":"1","toughness":"1","keywords":[],"produced_mana":null}"#,
    );

    fn metadata(engine: &MagicEngine, command: u64) -> MagicCommandMeta {
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(command),
            actor: ActorId(101),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        }
    }

    fn board() -> MagicEngine {
        let pack = CardPack::from_json_lines(CARDS).expect("card pack");
        let source = pack.id_for_oracle(SOURCE).expect("source");
        let card = pack.id_for_oracle(CARD).expect("graveyard card");
        let puzzle_card = |definition, owner, zone| PuzzleCard {
            definition,
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut engine = MagicEngine::new_puzzle(
            MatchId(*b"grave-top-cost-1"),
            [47; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards: vec![
                    puzzle_card(source, PlayerId(1), ZoneKind::Battlefield),
                    puzzle_card(card, PlayerId(1), ZoneKind::Graveyard),
                    puzzle_card(card, PlayerId(1), ZoneKind::Graveyard),
                ],
            },
        )
        .expect("puzzle engine");
        engine
            .state
            .instances
            .get_mut(engine.state.root_game)
            .expect("game")
            .players
            .get_mut(&PlayerId(1))
            .expect("player")
            .unlimited_mana = true;
        engine
    }

    pub(crate) fn top_graveyard_cost_offers_and_accepts_only_the_top_card() {
        let mut engine = board();
        let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
        let graveyard = engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .to_vec();
        let top = *graveyard.last().expect("top graveyard card");
        let buried = *graveyard.first().expect("lower graveyard card");
        let cost = AdditionalCostDefinition::ExileTopCardOfYourGraveyard;
        let activation = AbilityActivation {
            source,
            ability_ordinal: 0,
        };
        assert!(
            engine.activation_source_can_pay(
                PlayerId(1),
                activation,
                engine
                    .effective_activated_ability_definition(source, 0)
                    .expect("printed activation"),
            )
        );
        assert!(engine.additional_costs_have_completion(
            PlayerId(1),
            crate::game::in_flight::InFlightSubject::ActivatedAbility(activation),
            &crate::state::StackChoices::default(),
        ));
        assert!(
            engine
                .plan_printed_graveyard_exile_cost(
                    PlayerId(1),
                    source,
                    &cost,
                    &[ObjectReference::Live(top)],
                    0,
                )
                .is_some()
        );
        assert!(
            engine
                .plan_printed_graveyard_exile_cost(
                    PlayerId(1),
                    source,
                    &cost,
                    &[ObjectReference::Live(buried)],
                    0,
                )
                .is_none()
        );
        let outcome = engine.submit(
            metadata(&engine, 1),
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        );
        match outcome {
            MagicOutcome::SuspendedPayment(payment) => {
                assert_eq!(payment.sacrifices, [top]);
                let outcome = engine.submit(
                    metadata(&engine, 1),
                    MagicCommand::ChoosePayment {
                        decision_id: payment.id,
                        decision_revision: payment.expected_revision,
                        choice: ManaPaymentChoice::AutoPay {
                            sacrifices: vec![top],
                        },
                    },
                );
                assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
            }
            MagicOutcome::Committed(_) => {}
            other => panic!("top-card activation failed: {other:?}"),
        }
        let exiled = engine.objects_in(engine.location(ZoneKind::Exile, None));
        assert_eq!(exiled.len(), 1);
        assert_eq!(
            engine.card_definition(exiled[0]),
            engine.pack.id_for_oracle(CARD)
        );
        assert!(!engine.state.objects().contains(top));
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
                .contains(&buried)
        );
    }

    const BLACK: &str = "00000000-0000-4000-8000-000000001390";
    const BLUE_BLACK: &str = "00000000-0000-4000-8000-000000001391";
    const RED: &str = "00000000-0000-4000-8000-000000001392";
    const COLORED_CARDS: &str = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001399","name":"Generic Graveyard Top Cost","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{1}, Exile the top card of your graveyard: You gain 1 life.","keywords":[],"produced_mana":null}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001390","name":"Black Test Card","layout":"normal","mana_cost":"{B}","type_line":"Creature","oracle_text":"","power":"1","toughness":"1","keywords":[],"produced_mana":null}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001391","name":"Blue Black Test Card","layout":"normal","mana_cost":"{U}{B}","type_line":"Creature","oracle_text":"","power":"1","toughness":"1","keywords":[],"produced_mana":null}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001392","name":"Red Test Card","layout":"normal","mana_cost":"{R}","type_line":"Creature","oracle_text":"","power":"1","toughness":"1","keywords":[],"produced_mana":null}"#,
    );

    // Graveyard input is in bottom-to-top order, like the neighboring fixture.
    fn colored_board(graveyard: &[&str]) -> MagicEngine {
        let pack = CardPack::from_json_lines(COLORED_CARDS).expect("card pack");
        let card = |oracle, owner, zone| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("card definition"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut cards = vec![card(SOURCE, PlayerId(1), ZoneKind::Battlefield)];
        cards.extend(
            graveyard
                .iter()
                .map(|oracle| card(oracle, PlayerId(1), ZoneKind::Graveyard)),
        );
        cards.push(card(BLACK, PlayerId(2), ZoneKind::Graveyard));
        MagicEngine::new_puzzle(
            MatchId(*b"color-top-cost-1"),
            [48; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .expect("puzzle engine")
    }

    #[test]
    fn colored_graveyard_cost_requires_the_exact_ordered_top_cards() {
        use crate::game::in_flight::InFlightSubject;
        use crate::state::StackChoices;
        use vizier_content_magic::ManaColor;

        let engine = colored_board(&[BLACK, BLACK, RED, BLUE_BLACK, RED, BLACK]);
        let player = PlayerId(1);
        let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
        let subject = InFlightSubject::ActivatedAbility(AbilityActivation {
            source,
            ability_ordinal: 0,
        });
        let graveyard = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(player)));
        assert_eq!(graveyard.len(), 6);
        let expected = [graveyard[5], graveyard[3], graveyard[1]];
        let buried = graveyard[0];
        assert!(
            engine
                .current_characteristics(expected[1])
                .expect("live colors")
                .colors
                .contains(ManaColor::Black)
        );
        assert!(
            engine
                .current_characteristics(expected[1])
                .expect("live colors")
                .colors
                .contains(ManaColor::Blue)
        );
        assert!(
            !engine
                .current_characteristics(graveyard[4])
                .expect("live colors")
                .colors
                .contains(ManaColor::Black)
        );
        let cost = AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
            count: 3,
            color: ManaColor::Black,
            exclude_source: true,
        };
        assert_eq!(
            engine.graveyard_top_colored(player, source, 3, ManaColor::Black, true),
            Some(expected.to_vec())
        );
        let candidates = |prefix: &[crate::state::ObjectReference]| {
            let choices = StackChoices {
                ordered_objects: prefix.to_vec(),
                ..StackChoices::default()
            };
            engine.pending_printed_cost_candidates(player, subject, &choices, &cost)
        };
        let live = |object| ObjectReference::Live(object);
        assert_eq!(candidates(&[]), vec![expected[0]]);
        assert_eq!(candidates(&[live(expected[0])]), vec![expected[1]]);
        assert_eq!(
            candidates(&[live(expected[0]), live(expected[1])]),
            vec![expected[2]]
        );
        assert!(candidates(&[live(expected[0]), live(expected[1]), live(expected[2])]).is_empty());
        assert!(candidates(&[live(expected[1])]).is_empty());
        assert!(candidates(&[live(expected[0]), live(expected[2])]).is_empty());
        assert!(candidates(&[live(expected[0]), live(expected[0])]).is_empty());
        assert!(candidates(&[live(buried)]).is_empty());

        let plan = |objects: &[ObjectReference]| {
            engine.plan_printed_graveyard_exile_cost(player, source, &cost, objects, 0)
        };
        assert!(plan(&expected.map(live)).is_some());
        assert!(plan(&[live(expected[1]), live(expected[0]), live(expected[2])]).is_none());
        assert!(plan(&[live(expected[0]), live(expected[1]), live(buried)]).is_none());
        assert!(plan(&[live(expected[0]), live(expected[1])]).is_none());
        assert!(plan(&[live(expected[0]), live(expected[1]), live(expected[1])]).is_none());
        assert_eq!(
            engine.graveyard_top_colored(player, expected[0], 3, ManaColor::Black, true),
            Some(vec![expected[1], expected[2], buried])
        );
    }

    #[test]
    fn colored_graveyard_cost_refuses_a_shortage_even_with_opponent_cards() {
        use crate::game::in_flight::InFlightSubject;
        use crate::state::StackChoices;
        use vizier_content_magic::ManaColor;

        let engine = colored_board(&[BLACK, RED, BLUE_BLACK]);
        let player = PlayerId(1);
        let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
        let subject = InFlightSubject::ActivatedAbility(AbilityActivation {
            source,
            ability_ordinal: 0,
        });
        let cost = AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
            count: 3,
            color: ManaColor::Black,
            exclude_source: true,
        };
        assert_eq!(
            engine.graveyard_top_colored(player, source, 3, ManaColor::Black, true),
            None
        );
        assert!(
            engine
                .pending_printed_cost_candidates(player, subject, &StackChoices::default(), &cost)
                .is_empty()
        );
        let graveyard = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(player)));
        assert!(
            engine
                .plan_printed_graveyard_exile_cost(
                    player,
                    source,
                    &cost,
                    &[
                        ObjectReference::Live(graveyard[2]),
                        ObjectReference::Live(graveyard[0])
                    ],
                    0
                )
                .is_none()
        );
    }
}
