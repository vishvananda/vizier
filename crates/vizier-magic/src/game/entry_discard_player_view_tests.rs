//! Entry-trigger choices bind through public views and survive independent reconstruction.
use super::{A, B, CARDS, pass, region, submit, view_roundtrip_and_root};
use vizier_core::{ActorId, ClientCommandId, MatchId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup, ViewerProjection,
};

pub(super) fn entry_discard_views_roundtrip_root_and_bind_choice() {
    let source = CARDS
        .lines()
        .map(|line| {
            let mut card: serde_json::Value = serde_json::from_str(line).unwrap();
            if card["name"] == "Generic Public Hand Discard" {
                card["type_line"] = "Creature".into();
                card["power"] = "2".into();
                card["toughness"] = "2".into();
                card["oracle_text"] =
                    "When this creature enters, each opponent discards a card.".into();
            }
            card.to_string()
        })
        .collect::<Vec<_>>()
        .join("\n");
    let artifact = crate::game::test_support::oracle_fixture_artifact(&source);
    let pack = vizier_magic_wire::CardPack::from_artifact(&artifact).unwrap();
    let host = pack.id_for_name("Generic Public Hand Discard").unwrap();
    let prop = pack.id_for_name("Generic Nonland").unwrap();
    let mut cards = vec![
        (host, A, ZoneKind::Hand),
        (prop, A, ZoneKind::Hand),
        (prop, B, ZoneKind::Hand),
        (prop, B, ZoneKind::Hand),
    ];
    for player in [A, B] {
        cards.extend(std::iter::repeat_n((prop, player, ZoneKind::Library), 4));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([123; 16]),
        [123; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: cards
                .into_iter()
                .map(|(definition, owner, zone)| PuzzleCard {
                    definition,
                    owner,
                    zone,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .unwrap();
    let mut id = 1;
    while engine
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
        || engine
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    for viewer in [A, B] {
        view_roundtrip_and_root(&engine, viewer, "entry-discard", "initial");
    }
    let object = engine
        .state()
        .active_objects()
        .find(|(_, row)| {
            row.representation
                .card_like()
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                == Some(host)
        })
        .unwrap()
        .0;
    assert!(matches!(
        submit(&mut engine, &mut id, A, MagicCommand::CastSpell { object }),
        MagicOutcome::Committed(_)
    ));
    let mut decision = None;
    let mut resume_meta = None;
    for _ in 0..8 {
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(id),
            actor: ActorId(100 + u64::from(B.0)),
            player: B,
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        };
        let result = pass(&mut engine, &mut id);
        match result {
            MagicOutcome::SuspendedObjectGroup(choice) => {
                resume_meta = Some(meta);
                decision = Some(choice);
                break;
            }
            MagicOutcome::Committed(_) => {
                if let Some(choice) = engine.pending_object_group_decision() {
                    resume_meta = Some(meta);
                    decision = Some(choice);
                    break;
                }
            }
            other => panic!("entry trigger: {other:?}"),
        }
    }
    let choice = decision.expect("opponent's discard choice");
    assert_eq!(choice.player, B);
    assert_eq!(choice.candidates.len(), 2);
    for viewer in [A, B] {
        view_roundtrip_and_root(&engine, viewer, "entry-discard", "choice");
    }
    let command = choice.choose(vec![choice.candidates[1]]).unwrap();
    engine
        .player_view_action_for_command(&mut ViewerProjection::for_player_view(B, 7), B, &command)
        .unwrap();
    let mut meta = resume_meta.unwrap();
    meta.base_revision = engine.state().revision();
    let result = engine.submit(meta, command.clone());
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    assert_eq!(region(&engine, B, ZoneKind::Graveyard).len(), 1);
    assert_eq!(region(&engine, B, ZoneKind::Hand).len(), 1);
    assert_eq!(region(&engine, A, ZoneKind::Graveyard).len(), 0);
    for viewer in [A, B] {
        view_roundtrip_and_root(&engine, viewer, "entry-discard", "resolved");
    }
    assert!(!matches!(
        submit(&mut engine, &mut id, B, command),
        MagicOutcome::Committed(_)
    ));
}
