//! Flash Aura attachment and combat-damage history across recipient roots.
use crate::common::{issued, issued_payment, pass, region, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root_with_graph};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PriorityState, RelationEndpoint, RelationKind, StepKind, ZoneKind};
use vizier_magic_wire::{
    BlockAssignment, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard,
    PuzzleSetup, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BLESSING: &str = "85d81888-8df7-4826-891e-a14fb8bf6549";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("kumanos-blessing-sources.jsonl"));
    let mut rows = vec![
        (BLESSING, A, ZoneKind::Hand),
        (GIANT, A, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
        (MOUNTAIN, B, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 3));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            5,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([215; 16]),
        [215; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn root(game: &MagicEngine, viewer: PlayerId) -> MagicEngine {
    root_with_graph(game, viewer, |graph| {
        assert!(graph.visible_other_hands.is_empty());
    })
    .expect("independent serialized recipient root")
}

fn advance_to_declaration(game: &mut MagicEngine, id: &mut u64, step: StepKind) {
    for _ in 0..60 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.step == Some(step) && flow.flow().priority == PriorityState::Unavailable
        {
            return;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    panic!("declaration step not reached");
}

fn declare_combat(game: &mut MagicEngine, id: &mut u64) {
    advance_to_declaration(game, id, StepKind::DeclareAttackers);
    let attacker = object_in(game, None, ZoneKind::Battlefield, GIANT);
    assert!(matches!(
        issued(
            game,
            id,
            A,
            &MagicCommand::DeclareAttackers {
                attackers: vec![attacker],
                defender: B,
                bands: vec![],
                attacker_defenders: vec![],
            }
        ),
        MagicOutcome::Committed(_)
    ));
    advance_to_declaration(game, id, StepKind::DeclareBlockers);
    let blocker = object_in(game, None, ZoneKind::Battlefield, BEAR);
    assert!(matches!(
        issued(
            game,
            id,
            B,
            &MagicCommand::DeclareBlockers {
                blocks: vec![BlockAssignment { blocker, attacker }],
            }
        ),
        MagicOutcome::Committed(_)
    ));
}

fn cast_flash(game: &mut MagicEngine, id: &mut u64, target_oracle: &str) {
    assert_eq!(
        game.state().active_flow_context().unwrap().flow().turn.step,
        Some(StepKind::DeclareBlockers)
    );
    let land_type = game
        .card_pack()
        .catalog()
        .registries
        .card_types
        .id_for("Land")
        .unwrap();
    let flow = game.state().active_flow_context().unwrap();
    let lands: Vec<_> = flow
        .objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .copied()
        .filter(|object| {
            let c = game.current_characteristics(*object).unwrap();
            c.type_line.card_types.contains(&land_type) && c.controller == Some(A)
        })
        .collect();
    assert_eq!(lands.len(), 3);
    for source in lands {
        assert!(matches!(
            issued(
                game,
                id,
                A,
                &MagicCommand::ActivateManaAbility {
                    activation: ManaAbilityActivation {
                        source,
                        ability_ordinal: 0,
                        mana_kind: None,
                        counters_removed: None,
                        sacrifice: None
                    },
                }
            ),
            MagicOutcome::Committed(_)
        ));
    }
    let aura = object_in(game, Some(A), ZoneKind::Hand, BLESSING);
    let result = issued(game, id, A, &MagicCommand::CastSpell { object: aura });
    assert!(
        matches!(result, MagicOutcome::Suspended(_)),
        "target: {result:?}"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "Kumano's Blessing", "Aura target");
    }
    let target = object_in(game, None, ZoneKind::Battlefield, target_oracle);
    let decision = game.pending_target_decision().expect("Aura target");
    assert_eq!(decision.authority, A);
    let command = decision
        .choose_single(Target::Object(target))
        .expect("creature target");
    *id = game.pending_command_id().unwrap().0;
    let result = issued(game, id, A, &command);
    let MagicOutcome::SuspendedPayment(payment) = result else {
        panic!("payment: {result:?}")
    };
    // Only A can resume this private payment. The observer gets a wait
    // with no authority to reconstruct the payer's continuation.
    view_roundtrip_and_root(game, B, "Kumano's Blessing", "waiting for payment");
    {
        let mut branch = root(game, A);
        let offer = branch.pending_payment().expect("restored Aura payment");
        assert_eq!(offer.player, A);
        let command_id = branch.pending_command_id().unwrap();
        assert!(matches!(
            issued_payment(&mut branch, &offer, command_id),
            MagicOutcome::Committed(_)
        ));
        object_in(&branch, None, ZoneKind::Stack, BLESSING);
    }
    let command_id = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &payment, command_id),
        MagicOutcome::Committed(_)
    ));
    *id = command_id.0 + 1;
    object_in(game, None, ZoneKind::Stack, BLESSING);
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "Kumano's Blessing", "spell on stack");
    }
    resolve(game, id);
    assert_eq!(
        game.state().active_flow_context().unwrap().flow().turn.step,
        Some(StepKind::DeclareBlockers)
    );
}

fn assert_attached(game: &MagicEngine, host: ObjectId) {
    let aura = object_in(game, None, ZoneKind::Battlefield, BLESSING);
    assert!(
        game.state()
            .relations()
            .iter()
            .any(|(_, relation)| relation.kind == RelationKind::Attachment
                && relation.from == RelationEndpoint::Object(aura)
                && relation.to == RelationEndpoint::Object(host))
    );
}

fn bear_is_in(game: &MagicEngine, zone: ZoneKind) -> bool {
    let definition = game.card_pack().id_for_oracle(BEAR).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    let player = if zone == ZoneKind::Graveyard {
        Some(B)
    } else {
        None
    };
    flow.objects_in(flow.location(zone, player).unwrap())
        .unwrap()
        .iter()
        .any(|id| {
            flow.objects()
                .find(|(object, _)| object == id)
                .and_then(|(_, state)| state.representation.card_like())
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                == Some(definition)
        })
}

fn resolve_combat(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..20 {
        if bear_is_in(game, ZoneKind::Exile) || bear_is_in(game, ZoneKind::Graveyard) {
            return;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    panic!("combat damage was not applied");
}

#[test]
fn printed_kumanos_blessing_flash_source_history_recipient_roots() {
    for host in [GIANT, BEAR] {
        for first_viewer in [None, Some(A), Some(B)] {
            let initial = fixture();
            let mut game = match first_viewer {
                None => initial,
                Some(viewer) => root(&initial, viewer),
            };
            let mut id = 100;
            declare_combat(&mut game, &mut id);
            cast_flash(&mut game, &mut id, host);
            let host_object = object_in(&game, None, ZoneKind::Battlefield, host);
            assert_attached(&game, host_object);
            for viewer in [A, B] {
                let mut branch = root(&game, viewer);
                let host_object = object_in(&branch, None, ZoneKind::Battlefield, host);
                assert_attached(&branch, host_object);
                resolve_combat(&mut branch, &mut id);
                assert_eq!(bear_is_in(&branch, ZoneKind::Exile), host == GIANT);
                assert_eq!(bear_is_in(&branch, ZoneKind::Graveyard), host == BEAR);
                object_in(&branch, None, ZoneKind::Battlefield, GIANT);
                if host == BEAR {
                    assert_eq!(region(&branch, A, ZoneKind::Graveyard).len(), 1);
                } else {
                    assert_attached(&branch, host_object);
                }
                for observer in [A, B] {
                    let restored = root(&branch, observer);
                    assert_eq!(bear_is_in(&restored, ZoneKind::Exile), host == GIANT);
                    assert_eq!(bear_is_in(&restored, ZoneKind::Graveyard), host == BEAR);
                }
            }
        }
    }
}
