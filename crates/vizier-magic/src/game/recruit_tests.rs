//! Native continuation, public wire roundtrip, independent roots and issued choice for Recruit.
use super::hand_discard_player_view_tests::{
    pass, region, submit, view_roundtrip_and_root, wire_pack,
};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, ViewerProjection,
};

pub(crate) fn recruit_draw_discard_reward_and_recipient_continuation() {
    for (kind, reward) in [("Artifact", 1), ("Land", 0), ("Artifact Land", 0)] {
        for host in [Host::Spell, Host::Entry, Host::Death] {
            exercise(kind, reward, host);
        }
    }
}
#[derive(Clone, Copy)]
enum Host {
    Spell,
    Entry,
    Death,
}
fn setup(kind: &str, host: Host) -> MagicEngine {
    let a = PlayerId(1);
    let b = PlayerId(2);
    let (type_line, text) = match host {
        Host::Spell => ("Sorcery", "Recruit."),
        Host::Entry => ("Creature", "When this creature enters, recruit."),
        Host::Death => ("Creature", "When this creature dies, recruit."),
    };
    let source = format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-000000007171","name":"Generic Recruit Host","layout":"normal","mana_cost":"{{0}}","type_line":"{type_line}","power":"2","toughness":"2","oracle_text":"{text}"}}
{{"oracle_id":"00000000-0000-4000-8000-000000007172","name":"Generic Discard","layout":"normal","type_line":"{kind}","oracle_text":"{{T}}: Add {{C}}."}}
{{"oracle_id":"00000000-0000-4000-8000-000000007173","name":"Generic Removal","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Destroy target creature."}}"#
    );
    let pack = wire_pack(&source);
    let subject = pack.id_for_name("Generic Recruit Host").unwrap();
    let draw = pack.id_for_name("Generic Discard").unwrap();
    let mut cards = match host {
        Host::Spell | Host::Entry => vec![(subject, a, ZoneKind::Hand)],
        Host::Death => vec![
            (subject, a, ZoneKind::Battlefield),
            (
                pack.id_for_name("Generic Removal").unwrap(),
                a,
                ZoneKind::Hand,
            ),
        ],
    };
    for player in [a, b] {
        cards.extend(std::iter::repeat_n((draw, player, ZoneKind::Library), 4));
    }
    MagicEngine::new_puzzle(
        MatchId([170; 16]),
        [170; 32],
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
    .unwrap()
}
fn exercise(kind: &str, reward: usize, host: Host) {
    let a = PlayerId(1);
    let b = PlayerId(2);
    let mut engine = setup(kind, host);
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
    for viewer in [a, b] {
        view_roundtrip_and_root(&engine, viewer, kind, "initial");
    }
    let object = region(&engine, a, ZoneKind::Hand)[0];
    let outcome = submit(&mut engine, &mut id, a, MagicCommand::CastSpell { object });
    if let Host::Death = host {
        let MagicOutcome::Suspended(choice) = outcome else {
            panic!("removal target: {outcome:?}");
        };
        let target = engine
            .state()
            .active_objects()
            .find(|(_, row)| {
                row.representation
                    .card_like()
                    .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                    == engine.card_pack().id_for_name("Generic Recruit Host")
            })
            .unwrap()
            .0;
        assert!(matches!(
            submit(
                &mut engine,
                &mut id,
                a,
                choice
                    .choose_single(vizier_magic_wire::Target::Object(target))
                    .unwrap()
            ),
            MagicOutcome::Committed(_)
        ));
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    for _ in 0..8 {
        if engine.pending_object_choice_decision().is_some() {
            break;
        }
        let outcome = pass(&mut engine, &mut id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "{outcome:?}"
        );
        for viewer in [a, b] {
            view_roundtrip_and_root(&engine, viewer, kind, "resolution boundary");
        }
    }
    let choice = engine
        .pending_object_choice_decision()
        .expect("recruit discard after draw commit");
    assert_eq!(
        region(&engine, a, ZoneKind::Hand).len(),
        1,
        "draw committed before choice"
    );
    for viewer in [a, b] {
        view_roundtrip_and_root(&engine, viewer, kind, "discard");
    }
    let command = choice.choose(choice.candidates[0]).unwrap();
    engine
        .player_view_action_for_command(&mut ViewerProjection::for_player_view(a, 7), a, &command)
        .unwrap();
    let outcome = submit(&mut engine, &mut id, a, command);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "recruit choice: {outcome:?}"
    );
    assert!(region(&engine, a, ZoneKind::Hand).is_empty());
    assert_eq!(
        region(&engine, a, ZoneKind::Graveyard).len(),
        match host {
            Host::Spell => 2,
            Host::Entry => 1,
            Host::Death => 3,
        }
    );
    let battlefield = engine
        .state()
        .active_flow_context()
        .unwrap()
        .objects_in(
            engine
                .state()
                .active_flow_context()
                .unwrap()
                .location(ZoneKind::Battlefield, None)
                .unwrap(),
        )
        .unwrap()
        .len();
    assert_eq!(
        battlefield,
        reward + usize::from(matches!(host, Host::Entry))
    );
    for viewer in [a, b] {
        view_roundtrip_and_root(&engine, viewer, kind, "resolved");
    }
}
