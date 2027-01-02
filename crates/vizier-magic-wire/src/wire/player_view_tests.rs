use super::*;

#[path = "player_view_addendum_tests.rs"]
mod addendum;

#[path = "player_view_cards_tests.rs"]
mod cards;
#[path = "player_view_combat_payment_tests.rs"]
mod combat_payment;
#[path = "player_view_companion_tests.rs"]
mod companion;

#[path = "entry_creature_type_tests.rs"]
mod entry_creature_type_tests;

#[path = "player_view_entry_mill_tests.rs"]
mod entry_mill;
#[path = "player_view_history_tests.rs"]
mod history;
#[path = "player_view_manabrew_tests.rs"]
mod manabrew;
#[path = "player_view_mayhem_tests.rs"]
mod mayhem;
#[path = "player_view_mixed_clause_tests.rs"]
mod mixed_clause;
#[path = "player_view_regression_tests.rs"]
mod regressions;
#[path = "player_view_surge_tests.rs"]
mod surge;
#[path = "player_view_tribute_tests.rs"]
mod tribute;
#[path = "player_view_voting_tests.rs"]
mod voting;
#[path = "player_view_voting_payoff_tests.rs"]
mod voting_payoff;
use vizier_content_magic::{BasicLandType, ManaColor, RulesTextSubstitution};
use vizier_core::{ActorId, Hash256, PlayerId};
use vizier_magic::bot_search::{BotMatchContext, DeckDisclosure};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::state::ZoneKind;
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ManaPaymentChoice,
    PuzzleCard, PuzzleSetup, SemanticLocation, SemanticRegionHandle, SimulationActionKind,
    ViewerProjection, VisibleRulesTextProvenance,
};

fn game() -> (CardPack, MagicEngine) {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/generic-decisions.jsonl"
    )))
    .expect("pack");
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .expect("land");
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([72; 16]),
        [72; 32],
        pack.clone(),
        [(PlayerId(1), vec![land; 3]), (PlayerId(2), vec![land; 3])],
        2,
    )
    .expect("game");
    (pack, engine)
}

fn view(engine: &MagicEngine) -> PlayerView {
    view_for(engine, PlayerId(1))
}

fn view_for(engine: &MagicEngine, viewer: PlayerId) -> PlayerView {
    try_view_for(engine, viewer).expect("player view")
}

fn try_view_for(engine: &MagicEngine, viewer: PlayerId) -> Result<PlayerView, PlayerViewError> {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .expect("cursor");
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    engine.player_view(&mut projection, cursor, |player, kind: ZoneKind| {
        Some(SemanticLocation {
            region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
            container: None,
        })
    })
}

fn wire(value: &PlayerView) -> wire::PlayerView {
    wire::PlayerView::decode(&*encode_player_view(value).expect("encode")).expect("wire")
}

fn rejection(pack: &CardPack, value: &wire::PlayerView) -> PlayerViewCodecError {
    decode_player_view(&value.encode_to_vec(), pack).expect_err("rejected")
}

#[test]
fn one_view_round_trips_with_identical_bytes() {
    companion::companion_views_preserve_the_declaration_payment_and_once_only_action();
    surge::issued_surge_cast_election_payment_and_views_roundtrip();
    tribute::tribute_views_and_checkpoints_round_trip_both_decisions();
    addendum::casting_fact_survives_issued_payment_and_independent_roots();
    voting::voting_survives_views_roots_and_issued_answers();
    mayhem::mayhem_views_roundtrip_through_discard_cast_payment_and_resolution();
    mixed_clause::mixed_clause_survives_recipient_wire_payment_and_independent_root();
    entry_creature_type_tests::creature_type_pending_and_committed_values_round_trip();
    entry_creature_type_tests::creature_type_wire_refuses_missing_ids_and_unknown_entry_domains();
    let (pack, engine) = game();
    let original = view(&engine);
    let bytes = encode_player_view(&original).expect("encode");
    let restored = decode_player_view(&bytes, &pack).expect("decode");
    assert_eq!(restored, original);
    assert_eq!(encode_player_view(&restored).expect("reencode"), bytes);
    for retired in 1..PLAYER_VIEW_SCHEMA_VERSION {
        let mut old = wire::PlayerView::decode(bytes.as_slice()).unwrap();
        old.schema_version = retired;
        assert_eq!(
            rejection(&pack, &old),
            PlayerViewCodecError::UnsupportedVersion
        );
    }
}

#[test]
fn wire_export_cannot_silently_drop_native_history_bindings() {
    let (_, engine) = game();
    let plain = view(&engine);
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
    let mut bindings = vizier_magic::RecipientHistoryBindings::new(&engine, &projection).unwrap();
    bindings
        .baseline(
            &engine,
            &projection,
            vizier_magic::recipient::history::HistoryStart::Unknown(
                vizier_magic::recipient::history::HistoryUnknown::AbsentBaseline,
            ),
        )
        .unwrap();
    let bound = engine
        .player_view_with_history(
            &mut projection,
            *plain.recipient().knowledge().cursor(),
            |player, kind| {
                Some(SemanticLocation {
                    region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            },
            &bindings,
            vizier_magic::recipient::history::HistoryPosition {
                cursor: *plain.recipient().knowledge().cursor(),
                projection_epoch: 7,
            },
        )
        .unwrap();
    assert_eq!(
        encode_player_view(&bound),
        Err(PlayerViewCodecError::InvalidField("history.unadmitted"))
    );
}

#[test]
fn effect_mana_offer_round_trips_with_graph_handle_and_no_allocator_id() {
    let pack = crate::wire::recipient_test_games::pack();
    let channel = pack.id_for_name("Channel").expect("Channel");
    let mine = pack.id_for_name("Howling Mine").expect("Mine");
    let forest = pack.id_for_name("Forest").expect("Forest");
    let card = |definition, zone| PuzzleCard {
        definition,
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![card(channel, ZoneKind::Hand), card(mine, ZoneKind::Hand)];
    cards.extend((0..2).map(|_| card(forest, ZoneKind::Battlefield)));
    let mut engine = MagicEngine::new_puzzle(
        MatchId([164; 16]),
        [164; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let submit = |engine: &mut MagicEngine, player: PlayerId, id, command| {
        engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(id),
                actor: ActorId(100 + u64::from(player.0)),
                player,
                base_revision: engine.state().revision(),
                origin: CommandOrigin::Player,
            },
            command,
        )
    };
    let spell = |engine: &MagicEngine, oracle| {
        crate::legend_wire_support::objects_in(engine, &pack, ZoneKind::Hand, oracle)[0]
    };
    let channel_spell = spell(&engine, "d1b815d1-2848-40d4-a555-66822d1becbc");
    let MagicOutcome::SuspendedPayment(payment) = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::CastSpell {
            object: channel_spell,
        },
    ) else {
        panic!("Channel payment")
    };
    assert!(matches!(
        submit(
            &mut engine,
            PlayerId(1),
            1,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        ),
        MagicOutcome::Committed(_)
    ));
    for (player, id) in [(PlayerId(1), 2), (PlayerId(2), 3)] {
        assert!(matches!(
            submit(&mut engine, player, id, MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
    let mine_spell = spell(&engine, "d26b27db-a567-4631-b4b6-7294222fbdd1");
    assert!(matches!(
        submit(
            &mut engine,
            PlayerId(1),
            4,
            MagicCommand::CastSpell { object: mine_spell },
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    let original = view(&engine);
    let offer = original
        .view()
        .payment
        .as_ref()
        .expect("payment")
        .sources
        .iter()
        .find(|source| source.effect_handle.is_some())
        .expect("Channel offer");
    assert_eq!(offer.special_source, None);
    let mut message = wire(&original);
    let request = message.client.as_ref().unwrap().decision.as_ref().unwrap();
    let Some(mtg::typed_decision::Request::ManaPayment(payment)) = request.request.as_ref() else {
        panic!("payment wire")
    };
    let wire_offer = payment
        .sources
        .iter()
        .find(|source| source.effect_handle.is_some())
        .expect("effect handle on wire");
    assert_eq!(
        wire_offer.effect_handle,
        offer.effect_handle.map(|handle| handle.0)
    );
    assert_eq!(
        decode_player_view(&message.encode_to_vec(), &pack),
        Ok(original.clone())
    );
    let request = message.client.as_mut().unwrap().decision.as_mut().unwrap();
    let Some(mtg::typed_decision::Request::ManaPayment(payment)) = request.request.as_mut() else {
        panic!("payment wire")
    };
    let wire_offer = payment
        .sources
        .iter_mut()
        .find(|source| source.effect_handle.is_some())
        .expect("effect handle on wire");
    wire_offer.effect_handle = Some(0);
    assert_eq!(
        rejection(&pack, &message),
        PlayerViewCodecError::View(PlayerViewError::InconsistentFact(
            "decision.payment.options"
        ))
    );
    let request = message.client.as_mut().unwrap().decision.as_mut().unwrap();
    let Some(mtg::typed_decision::Request::ManaPayment(payment)) = request.request.as_mut() else {
        panic!("payment wire")
    };
    payment
        .sources
        .iter_mut()
        .find(|source| source.effect_handle == Some(0))
        .unwrap()
        .effect_handle = None;
    assert_eq!(
        rejection(&pack, &message),
        PlayerViewCodecError::View(PlayerViewError::InconsistentFact(
            "decision.payment.options"
        ))
    );
}

#[test]
fn presented_view_round_trips_public_facts_and_only_visible_printings() {
    let (pack, engine) = game();
    let original = view(&engine)
        .with_deck_context(
            &pack,
            BotMatchContext::for_recipient(&engine, PlayerId(1), false).expect("context"),
        )
        .expect("view context");
    let hand = original.view().players[0].hand[0].handle;
    let presentation = PlayerViewPresentation {
        participants: [
            (
                PlayerId(1),
                ViewParticipantPresentation {
                    display_name: "Ari".to_owned(),
                    deck_back_id: "back:gold".to_owned(),
                },
            ),
            (
                PlayerId(2),
                ViewParticipantPresentation {
                    display_name: "Bea".to_owned(),
                    deck_back_id: "back:blue".to_owned(),
                },
            ),
        ]
        .into(),
        art_publication_hash: Some([8; 32]),
        cards: [(
            hand,
            ViewCardPrinting {
                printing_id: "print:one".to_owned(),
                finish_id: "finish:one".to_owned(),
            },
        )]
        .into(),
    };
    let bytes = encode_presented_player_view(&original, &presentation).expect("encode");
    let (restored, decoded) = decode_presented_player_view(&bytes, &pack).expect("decode");
    assert_eq!(restored, original);
    assert_eq!(decoded, presentation);
    for retired in 2..PRESENTED_PLAYER_VIEW_SCHEMA_VERSION {
        let mut old = wire::PlayerView::decode(bytes.as_slice()).unwrap();
        old.schema_version = retired;
        assert_eq!(
            decode_presented_player_view(&old.encode_to_vec(), &pack).unwrap_err(),
            PlayerViewCodecError::UnsupportedVersion,
        );
    }
    assert_eq!(
        restored
            .deck_context()
            .expect("deck context")
            .disclosure(PlayerId(2)),
        Some(&DeckDisclosure::Undisclosed { cards: 3 })
    );
    assert_eq!(
        restored
            .deck_context()
            .expect("deck context")
            .sideboard_disclosure(PlayerId(2)),
        Some(&DeckDisclosure::Undisclosed { cards: 0 })
    );
    assert_eq!(
        encode_presented_player_view(&restored, &decoded).expect("reencode"),
        bytes
    );

    let mut wrong_handle = presentation.clone();
    wrong_handle.cards.insert(
        99_001,
        ViewCardPrinting {
            printing_id: "print:other".to_owned(),
            finish_id: "finish:other".to_owned(),
        },
    );
    assert_eq!(
        encode_presented_player_view(&original, &wrong_handle),
        Err(PlayerViewCodecError::InvalidField("presentation.cards"))
    );

    let mut hidden = wire::PlayerView::decode(bytes.as_slice()).expect("wire");
    hidden
        .client
        .as_mut()
        .expect("client")
        .battlefield
        .push(mtg::VisiblePermanent {
            handle: Some(core::ViewHandle { value: hand }),
            face_down: true,
            printing_id: Some("private-printing".to_owned()),
            finish_id: Some("private-finish".to_owned()),
            ..mtg::VisiblePermanent::default()
        });
    assert_eq!(
        decode_presented_player_view(&hidden.encode_to_vec(), &pack),
        Err(PlayerViewCodecError::InvalidField("presentation.cards"))
    );

    let mut inconsistent = wire::PlayerView::decode(bytes.as_slice()).expect("wire");
    let hand = &mut inconsistent.client.as_mut().expect("client").players[0].hand[0];
    hand.printing_id = None;
    hand.finish_id = None;
    assert_eq!(
        decode_presented_player_view(&inconsistent.encode_to_vec(), &pack),
        Err(PlayerViewCodecError::InvalidField("presentation.cards"))
    );
}

#[test]
fn presented_view_rejects_private_deck_definitions_and_missing_self_list() {
    let (pack, engine) = game();
    assert_eq!(
        encode_presented_player_view(
            &view(&engine),
            &PlayerViewPresentation {
                participants: BTreeMap::new(),
                art_publication_hash: None,
                cards: BTreeMap::new(),
            }
        ),
        Err(PlayerViewCodecError::MissingField("deck_context"))
    );
    let original = view(&engine)
        .with_deck_context(
            &pack,
            BotMatchContext::for_recipient(&engine, PlayerId(1), false).expect("context"),
        )
        .expect("view context");
    let presentation = PlayerViewPresentation {
        participants: [PlayerId(1), PlayerId(2)]
            .into_iter()
            .map(|player| {
                (
                    player,
                    ViewParticipantPresentation {
                        display_name: format!("Player {}", player.0),
                        deck_back_id: "standard".to_owned(),
                    },
                )
            })
            .collect(),
        art_publication_hash: None,
        cards: BTreeMap::new(),
    };
    let bytes = encode_presented_player_view(&original, &presentation).expect("encode");
    let mut leaked = wire::PlayerView::decode(bytes.as_slice()).expect("wire");
    leaked.deck_context.as_mut().expect("deck context").decks[1]
        .definitions
        .push(1);
    assert_eq!(
        decode_presented_player_view(&leaked.encode_to_vec(), &pack),
        Err(PlayerViewCodecError::InvalidField(
            "deck_context.definitions"
        ))
    );
    let mut leaked_sideboard = wire::PlayerView::decode(bytes.as_slice()).expect("wire");
    leaked_sideboard
        .deck_context
        .as_mut()
        .expect("deck context")
        .decks[1]
        .sideboard_definitions
        .push(1);
    assert_eq!(
        decode_presented_player_view(&leaked_sideboard.encode_to_vec(), &pack),
        Err(PlayerViewCodecError::InvalidField(
            "deck_context.sideboard_definitions"
        ))
    );
    let mut no_self = wire::PlayerView::decode(bytes.as_slice()).expect("wire");
    let self_deck = &mut no_self.deck_context.as_mut().expect("deck context").decks[0];
    self_deck.exact = false;
    self_deck.definitions.clear();
    assert_eq!(
        decode_presented_player_view(&no_self.encode_to_vec(), &pack),
        Err(PlayerViewCodecError::View(PlayerViewError::DeckContext))
    );
    let mut no_self_sideboard = wire::PlayerView::decode(bytes.as_slice()).expect("wire");
    no_self_sideboard
        .deck_context
        .as_mut()
        .expect("deck context")
        .decks[0]
        .sideboard_exact = false;
    assert_eq!(
        decode_presented_player_view(&no_self_sideboard.encode_to_vec(), &pack),
        Err(PlayerViewCodecError::View(PlayerViewError::DeckContext))
    );
}

#[test]
fn decode_rejects_mixed_scope_and_unbound_text_recipe() {
    let (pack, mut engine) = game();
    let action = engine
        .semantic_legal_actions(1024)
        .expect("actions")
        .actions
        .into_iter()
        .find(|action| matches!(action.kind, SimulationActionKind::PlayLand(_)))
        .expect("land action");
    let (meta, command) = engine
        .semantic_dispatch(&action, ActorId(1), ClientCommandId(1))
        .expect("dispatch");
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
    let original = view(&engine);
    assert!(!original.view().permanent_details.is_empty());
    assert!(
        original
            .view()
            .permanent_details
            .iter()
            .all(|detail| detail.rules_text.is_empty())
    );
    let mut mixed = wire(&original);
    mixed.match_id.as_mut().unwrap().value = [44; 16].to_vec();
    assert_eq!(
        rejection(&pack, &mixed),
        PlayerViewCodecError::View(PlayerViewError::Scope)
    );

    let mut rebound = wire(&original);
    let hand = original.view().players[0].hand[0].handle;
    rebound.client.as_mut().unwrap().battlefield[0].handle = Some(core::ViewHandle { value: hand });
    assert_eq!(
        rejection(&pack, &rebound),
        PlayerViewCodecError::View(PlayerViewError::InconsistentFact("battlefield.card"))
    );

    let mut wrong = wire(&original);
    assert!(!wrong.text_recipes.is_empty());
    wrong.text_recipes[0].object = Some(core::ViewHandle { value: 990_001 });
    assert_eq!(
        rejection(&pack, &wrong),
        PlayerViewCodecError::View(PlayerViewError::TextRecipe(
            original.view().battlefield[0].handle
        ))
    );

    let mut duplicate = wire(&original);
    duplicate
        .text_recipes
        .push(duplicate.text_recipes[0].clone());
    assert_eq!(
        rejection(&pack, &duplicate),
        PlayerViewCodecError::InvalidField("text_recipes.object")
    );

    let mut wrong_content = wire(&original);
    wrong_content.text_recipes[0].text.as_mut().unwrap().face = u32::MAX;
    assert_eq!(
        rejection(&pack, &wrong_content),
        PlayerViewCodecError::Content
    );

    let mut stray_trigger = wire(&original);
    stray_trigger
        .trigger_text_recipes
        .push(wire::TriggerTextRecipe {
            candidate_id: 1,
            text: stray_trigger.text_recipes[0].text.clone(),
        });
    assert_eq!(
        rejection(&pack, &stray_trigger),
        PlayerViewCodecError::View(PlayerViewError::TriggerTextRecipe(0))
    );
    stray_trigger.trigger_text_recipes[0].text = None;
    assert_eq!(
        rejection(&pack, &stray_trigger),
        PlayerViewCodecError::MissingField("trigger_text_recipes.text")
    );
}

#[test]
fn decision_parent_is_not_exported_without_a_visible_choice() {
    voting_payoff::resources_first_ballots_resume_through_both_recipient_wires();
    voting_payoff::resources_split_ballots_resume_through_both_recipient_wires();
    voting_payoff::resources_reverse_split_ballots_resume_through_both_recipient_wires();
    voting_payoff::resources_second_ballots_resume_through_both_recipient_wires();
    let (pack, engine) = game();
    let original = view(&engine);
    let mut wrong = wire(&original);
    wrong.decision_parent = Some(core::ClientCommandId { value: 7 });
    assert_eq!(
        rejection(&pack, &wrong),
        PlayerViewCodecError::View(PlayerViewError::Scope)
    );
}

#[test]
fn changed_text_recipe_preserves_typed_substitutions_and_provenance() {
    let (pack, mut engine) = game();
    let action = engine
        .semantic_legal_actions(1024)
        .expect("actions")
        .actions
        .into_iter()
        .find(|action| matches!(action.kind, SimulationActionKind::PlayLand(_)))
        .expect("land action");
    let (meta, command) = engine
        .semantic_dispatch(&action, ActorId(1), ClientCommandId(2))
        .expect("dispatch");
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
    let original = view(&engine);
    let mut recipes = original.text_recipes().clone();
    let recipe = recipes.values_mut().next().expect("land recipe");
    recipe.substitutions = vec![
        RulesTextSubstitution::BasicLandType {
            from: BasicLandType::Mountain,
            to: BasicLandType::Plains,
        },
        RulesTextSubstitution::Color {
            from: ManaColor::Red,
            to: ManaColor::Blue,
        },
    ];
    for item in &mut recipe.abilities {
        item.provenance = VisibleRulesTextProvenance::Copied;
    }
    let changed = PlayerView::from_parts(
        &pack,
        original.match_id(),
        original.projection_epoch(),
        original.view().clone(),
        original.recipient().clone(),
        (recipes, original.trigger_text_recipes().clone()),
        original.decision_parent(),
    )
    .expect("changed recipe");
    let bytes = encode_player_view(&changed).expect("encode");
    assert_eq!(decode_player_view(&bytes, &pack), Ok(changed));
}

#[test]
fn pending_parent_belongs_only_to_the_deciding_recipient() {
    voting_payoff::control_first_ballots_resume_through_both_recipient_wires();
    voting_payoff::control_split_ballots_resume_through_both_recipient_wires();
    voting_payoff::control_reverse_split_ballots_resume_through_both_recipient_wires();
    voting_payoff::control_second_ballots_resume_through_both_recipient_wires();
    let (pack, _) = game();
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .expect("land");
    let fireball = pack
        .id_for_oracle("aa7714b0-2bfb-458a-8ebf-37ec2c53383e")
        .expect("fireball");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([73; 16]),
        [73; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![land, fireball]),
            (PlayerId(2), vec![land; 2]),
        ],
        2,
    )
    .expect("game");
    for (step, command_id) in [3_u64, 0].into_iter().enumerate() {
        if step == 1 {
            let before_cast = view_for(&engine, PlayerId(1));
            let cast = before_cast
                .view()
                .actions
                .iter()
                .find(|action| action.kind == vizier_magic::VisibleActionKind::CastSpell)
                .expect("cast offer");
            assert!(cast.auto_payment_sources.is_empty());
        }
        let action = engine
            .semantic_legal_actions(1024)
            .expect("actions")
            .actions
            .into_iter()
            .find(|action| match step {
                0 => matches!(action.kind, SimulationActionKind::PlayLand(_)),
                _ => matches!(action.kind, SimulationActionKind::Cast(_)),
            })
            .expect("action");
        let (meta, command) = engine
            .semantic_dispatch(&action, ActorId(1), ClientCommandId(command_id))
            .expect("dispatch");
        assert!(!matches!(
            engine.submit(meta, command),
            MagicOutcome::Rejected(_)
        ));
    }
    assert_eq!(engine.pending_command_id(), Some(ClientCommandId(0)));
    let actor = view_for(&engine, PlayerId(1));
    assert_eq!(actor.decision_parent(), Some(ClientCommandId(0)));
    let opponent = view_for(&engine, PlayerId(2));
    assert_eq!(opponent.decision_parent(), None);
    for value in vec![actor, opponent].into_boxed_slice() {
        let bytes = encode_player_view(&value).expect("encode");
        assert_eq!(decode_player_view(&bytes, &pack), Ok(value));
    }
}

#[test]
fn hidden_opponent_deck_composition_does_not_change_recipient_bytes() {
    let (pack, _) = game();
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .expect("land");
    let fireball = pack
        .id_for_oracle("aa7714b0-2bfb-458a-8ebf-37ec2c53383e")
        .expect("fireball");
    let prism = pack
        .id_for_oracle("00000000-0000-4000-8000-000000000963")
        .expect("prism");
    let make = |opponent: Vec<_>| {
        MagicEngine::new_with_opening_hands(
            MatchId([74; 16]),
            [74; 32],
            pack.clone(),
            [(PlayerId(1), vec![land; 3]), (PlayerId(2), opponent)],
            2,
        )
        .expect("game")
    };
    let first = view_for(&make(vec![land, fireball, prism]), PlayerId(1));
    let second = view_for(&make(vec![land, prism, prism]), PlayerId(1));
    assert_eq!(first, second);
    assert_eq!(
        encode_player_view(&first).expect("first bytes"),
        encode_player_view(&second).expect("second bytes")
    );
}
