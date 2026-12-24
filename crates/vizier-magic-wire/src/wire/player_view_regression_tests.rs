//! Live-position regressions reported by recipient self-play.
use super::*;
use vizier_magic::Target;
use vizier_magic::state::ManaKind;

fn puzzle(cards: &[(&str, PlayerId, ZoneKind, bool)]) -> (CardPack, MagicEngine) {
    let pack = CardPack::supported_playtest().expect("pack");
    let cards = cards
        .iter()
        .map(|(name, owner, zone, tapped)| PuzzleCard {
            definition: pack.id_for_name(name).expect("card"),
            owner: *owner,
            zone: *zone,
            tapped: *tapped,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([198; 16]),
        [198; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    (pack, engine)
}

fn submit(
    engine: &mut MagicEngine,
    player: PlayerId,
    id: u64,
    command: MagicCommand,
) -> MagicOutcome {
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
}

fn round_trip(engine: &MagicEngine, pack: &CardPack, player: PlayerId) -> PlayerView {
    let original = view_for(engine, player);
    let bytes = encode_player_view(&original).expect("encode");
    let restored = decode_player_view(&bytes, pack).expect("decode");
    assert_eq!(restored, original);
    restored
}

fn card(
    engine: &MagicEngine,
    pack: &CardPack,
    name: &str,
    zone: ZoneKind,
) -> vizier_core::ObjectId {
    let definition = pack.id_for_name(name).unwrap();
    engine
        .state()
        .active_objects()
        .find_map(|(id, object)| {
            let card = object.representation.card_like()?.card_definition()?;
            let region = engine
                .state()
                .root_instance()
                .regions
                .get(object.location.region)?;
            (card == definition && region.kind == zone).then_some(id)
        })
        .expect("fixture card")
}

#[test]
fn position_dependent_mana_colors_share_one_payment_offer_list() {
    for (opponent_land, color) in [("Plains", ManaKind::White), ("Mountain", ManaKind::Red)] {
        let (pack, mut engine) = puzzle(&[
            ("Grizzly Bears", PlayerId(1), ZoneKind::Hand, false),
            ("Forest", PlayerId(1), ZoneKind::Battlefield, false),
            ("Fellwar Stone", PlayerId(1), ZoneKind::Battlefield, false),
            (opponent_land, PlayerId(2), ZoneKind::Battlefield, false),
        ]);
        let bears = crate::legend_wire_support::objects_in(
            &engine,
            &pack,
            ZoneKind::Hand,
            "14c8f55d-d177-4c25-a931-ebeb9e6062a0",
        )[0];
        let MagicOutcome::SuspendedPayment(payment) = submit(
            &mut engine,
            PlayerId(1),
            1,
            MagicCommand::CastSpell { object: bears },
        ) else {
            panic!("payment");
        };
        let view = round_trip(&engine, &pack, PlayerId(1));
        let visible = view.view().payment.as_ref().unwrap();
        let pending = view.recipient().graph().pending_payment.as_ref().unwrap();
        assert_eq!(visible.sources.len(), 2);
        assert_eq!(pending.offered_sources.len(), 2);
        let stone = pack.id_for_name("Fellwar Stone").unwrap();
        let handle = view
            .view()
            .battlefield
            .iter()
            .find(|permanent| permanent.definition == VisiblePermanentDefinition::Card(stone))
            .unwrap()
            .handle;
        let choices = visible
            .sources
            .iter()
            .filter(|offer| offer.source == Some(handle))
            .collect::<Vec<_>>();
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].mana_kind, Some(Into::into(color)));
        assert_eq!(
            visible.sources[0].id,
            payment.expected_revision.0 * 1_000_000 + 1
        );
        assert_eq!(
            visible.sources[1].id,
            payment.expected_revision.0 * 1_000_000 + 2
        );
        let opponent = round_trip(&engine, &pack, PlayerId(2));
        assert!(opponent.view().payment.is_none());
        assert!(opponent.recipient().graph().pending_payment.is_none());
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
        round_trip(&engine, &pack, PlayerId(1));
        round_trip(&engine, &pack, PlayerId(2));
    }
}

#[test]
fn targeted_keyword_change_preserves_its_selector_capture() {
    let (pack, mut engine) = puzzle(&[
        ("Radjan Spirit", PlayerId(1), ZoneKind::Battlefield, false),
        (
            "Birds of Paradise",
            PlayerId(2),
            ZoneKind::Battlefield,
            false,
        ),
    ]);
    let source = card(&engine, &pack, "Radjan Spirit", ZoneKind::Battlefield);
    let target = card(&engine, &pack, "Birds of Paradise", ZoneKind::Battlefield);
    let ability_ordinal = pack
        .abilities(pack.id_for_name("Radjan Spirit").unwrap())
        .into_iter()
        .find(|ability| ability.kind == vizier_content_magic::AbilityKind::Activated)
        .unwrap()
        .ordinal;
    let MagicOutcome::Suspended(targets) = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::ActivateAbility {
            activation: vizier_magic::AbilityActivation {
                source,
                ability_ordinal,
            },
        },
    ) else {
        panic!("target");
    };
    let selection = submit(
        &mut engine,
        PlayerId(1),
        1,
        targets.choose_single(Target::Object(target)).unwrap(),
    );
    match selection {
        MagicOutcome::SuspendedPayment(payment) => assert!(matches!(
            submit(
                &mut engine,
                PlayerId(1),
                1,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::auto_pay(),
                }
            ),
            MagicOutcome::Committed(_)
        )),
        MagicOutcome::Committed(_) => {}
        other => panic!("activation: {other:?}"),
    }
    for (player, id) in [(PlayerId(1), 2), (PlayerId(2), 3)] {
        assert!(matches!(
            submit(&mut engine, player, id, MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
    for player in [PlayerId(1), PlayerId(2)] {
        let view = round_trip(&engine, &pack, player);
        let effect = &view.recipient().graph().effects[0];
        let vizier_magic::state::EffectKind::Continuous(continuous) = &effect.kind else {
            panic!("continuous grant");
        };
        let [
            vizier_magic::state::TypedValue::Object(selector),
            vizier_magic::state::TypedValue::KeywordAbility(_),
        ] = effect.captured.as_slice()
        else {
            panic!("target and keyword captures");
        };
        assert_eq!(
            continuous.affected,
            vizier_magic::state::AffectedSetPolicy::Locked(vec![*selector])
        );
        assert_eq!(continuous.parts[0].capture_range, 1..2);
    }
}

#[test]
fn player_view_library_search_restores_its_spell_owned_choice() {
    super::entry_mill::entry_mill_views_round_trip_initial_entry_choice_and_resolution();
    let (pack, mut engine) = puzzle(&[
        ("Untamed Wilds", PlayerId(1), ZoneKind::Hand, false),
        ("Forest", PlayerId(1), ZoneKind::Battlefield, false),
        ("Forest", PlayerId(1), ZoneKind::Battlefield, false),
        ("Forest", PlayerId(1), ZoneKind::Battlefield, false),
        ("Island", PlayerId(1), ZoneKind::Library, false),
        ("Swamp", PlayerId(1), ZoneKind::Library, false),
        ("Mountain", PlayerId(2), ZoneKind::Library, false),
    ]);
    let object = card(&engine, &pack, "Untamed Wilds", ZoneKind::Hand);
    let MagicOutcome::SuspendedPayment(payment) = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::CastSpell { object },
    ) else {
        panic!("payment");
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
            }
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        submit(&mut engine, PlayerId(1), 2, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    // The search action waits for its player's choice of up to one card
    // (rule 701.23b: a search may fail to find).
    let outcome = submit(&mut engine, PlayerId(2), 3, MagicCommand::PassPriority);
    let MagicOutcome::SuspendedObjectGroup(choice) = outcome else {
        panic!("library search: {outcome:?}");
    };
    assert_eq!(choice.player, PlayerId(1));
    assert_eq!((choice.minimum, choice.maximum), (0, 1));
    let bytes = crate::encode_compacted_checkpoint_bytes(&engine).expect("compact search");
    let mut restored =
        crate::decode_checkpoint_bytes(&bytes, pack.clone()).expect("restore search");
    assert_eq!(restored.state(), engine.state());
    for player in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            round_trip(&engine, &pack, player),
            round_trip(&restored, &pack, player)
        );
    }
    let command = choice
        .choose(vec![choice.candidates[0]])
        .expect("a legal library selection");
    // The answering seat differs from the seat that passed to resolution;
    // keep the opening command's ID while changing answering authority.
    let expected = submit(&mut engine, PlayerId(1), 3, command.clone());
    assert!(
        matches!(expected, MagicOutcome::Committed(_)),
        "{expected:?}"
    );
    assert_eq!(submit(&mut restored, PlayerId(1), 3, command), expected);
    assert_eq!(restored.state(), engine.state());
    round_trip(&restored, &pack, PlayerId(1));
    round_trip(&restored, &pack, PlayerId(2));
}

#[test]
fn intrinsic_target_cost_uses_the_public_spell_not_its_hidden_hand_incarnation() {
    let (pack, mut engine) = puzzle(&[
        ("Fireball", PlayerId(1), ZoneKind::Hand, false),
        ("Mountain", PlayerId(1), ZoneKind::Battlefield, false),
        ("Mountain", PlayerId(1), ZoneKind::Battlefield, false),
        ("Mountain", PlayerId(1), ZoneKind::Battlefield, false),
        ("Mountain", PlayerId(1), ZoneKind::Battlefield, false),
        ("Forest", PlayerId(2), ZoneKind::Library, false),
    ]);
    let fireball = card(&engine, &pack, "Fireball", ZoneKind::Hand);
    let MagicOutcome::SuspendedVariables(variables) = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::CastSpell { object: fireball },
    ) else {
        panic!("variables");
    };
    let MagicOutcome::Suspended(targets) = submit(
        &mut engine,
        PlayerId(1),
        1,
        variables.choose_x(2_i64.into()).unwrap(),
    ) else {
        panic!("targets");
    };
    let group = &targets.groups[0];
    let selected = [Target::Player(PlayerId(1)), Target::Player(PlayerId(2))];
    assert!(
        selected
            .iter()
            .all(|target| group.legal_targets.contains(target))
    );
    let MagicOutcome::SuspendedPayment(payment) = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::ChooseTargets {
            decision_id: targets.id,
            decision_revision: targets.expected_revision,
            groups: vec![vizier_magic::TargetSelection {
                group_id: group.id,
                targets: selected.to_vec(),
                divisions: Vec::new(),
            }],
        },
    ) else {
        panic!("payment");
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
            }
        ),
        MagicOutcome::Committed(_)
    ));
    for player in [PlayerId(1), PlayerId(2)] {
        let view = round_trip(&engine, &pack, player);
        let graph = view.recipient().graph();
        let spell = &graph.stack[0];
        let paid = spell.references.paid_cost.as_ref().unwrap();
        let cost = paid.locked.as_ref().unwrap();
        assert_eq!(cost.increases.len(), 1);
        assert_eq!(
            cost.increases[0].source,
            vizier_magic::SemanticCostSource::Object(
                vizier_magic::SemanticObjectReference::Present(spell.object)
            )
        );
        assert!(graph.snapshots.is_empty());
    }
}
