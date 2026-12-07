//! Cry of Contrition's linked trigger and private discard continuations.
use crate::common::{finish_payment, pass, region, submit, view_roundtrip_and_root, wire_pack};
use mtg::state::{PhaseKind, ZoneKind};
use mtg::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, ViewerProjection,
};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire as mtg;
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

const CRY: &str = "Cry of Contrition";
const SWAMP: &str = "Swamp";
const HELPER: &str = "Murder";
const SPARE: &str = "Plains";
const CREATURE: &str = "Grizzly Bears";
const SOURCE: &str = include_str!("cry-sources.jsonl");

struct CryFixture {
    engine: MagicEngine,
    id: u64,
}

impl CryFixture {
    fn new() -> Self {
        let pack = wire_pack(SOURCE);
        let mut rows = vec![
            (CRY, A, ZoneKind::Hand),
            (SWAMP, A, ZoneKind::Battlefield),
            (SWAMP, A, ZoneKind::Battlefield),
            (SWAMP, A, ZoneKind::Battlefield),
            (SWAMP, A, ZoneKind::Battlefield),
            (HELPER, A, ZoneKind::Hand),
            (SPARE, A, ZoneKind::Hand),
            (SPARE, B, ZoneKind::Hand),
            (SPARE, B, ZoneKind::Hand),
            (CREATURE, B, ZoneKind::Battlefield),
        ];
        for player in [A, B] {
            rows.extend(std::iter::repeat_n((SPARE, player, ZoneKind::Library), 4));
        }
        let cards = rows
            .into_iter()
            .map(|(name, owner, zone)| PuzzleCard {
                definition: pack.id_for_name(name).unwrap(),
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect();
        let engine = MagicEngine::new_puzzle(
            MatchId([56; 16]),
            [56; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut fixture = Self { engine, id: 1 };
        while fixture
            .engine
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .phase
            != PhaseKind::PrecombatMain
            || fixture
                .engine
                .state()
                .active_flow_context()
                .unwrap()
                .flow()
                .turn
                .step
                .is_some()
        {
            assert!(matches!(
                pass(&mut fixture.engine, &mut fixture.id),
                MagicOutcome::Committed(_)
            ));
        }
        fixture
    }

    fn paired(&self, stage: &str) {
        for viewer in [A, B] {
            view_roundtrip_and_root(&self.engine, viewer, "cry-of-contrition", stage);
        }
    }

    fn object(&self, name: &str, owner: PlayerId, zone: ZoneKind) -> ObjectId {
        let context = self.engine.state().active_flow_context().unwrap();
        let private = matches!(
            zone,
            ZoneKind::Hand | ZoneKind::Library | ZoneKind::Graveyard
        );
        let location = context.location(zone, private.then_some(owner)).unwrap();
        context
            .objects_in(location)
            .unwrap()
            .iter()
            .copied()
            .find(|object| {
                self.engine
                    .state()
                    .active_objects()
                    .find(|(id, _)| id == object)
                    .is_some_and(|(_, state)| {
                        state
                            .representation
                            .card_like()
                            .and_then(mtg::state::CardLikeRepresentation::card_definition)
                            == self.engine.card_pack().id_for_name(name)
                    })
            })
            .unwrap()
    }

    fn advance_to_target(&mut self, stage: &str) {
        for _ in 0..8 {
            if self.engine.pending_target_decision().is_some() {
                self.paired(stage);
                return;
            }
            assert!(matches!(
                pass(&mut self.engine, &mut self.id),
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ));
        }
        panic!("missing target at {stage}");
    }

    fn choose_target(&mut self, target: Target) {
        let choice = self
            .engine
            .pending_target_decision()
            .expect("target decision");
        self.id = self.engine.pending_command_id().unwrap().0;
        let command = choice.choose_single(target).unwrap();
        self.engine
            .player_view_action_for_command(
                &mut ViewerProjection::for_player_view(A, 7),
                A,
                &command,
            )
            .expect("targeting player can bind the issued target");
        let outcome = submit(&mut self.engine, &mut self.id, A, command);
        finish_payment(&mut self.engine, &mut self.id, outcome);
    }

    fn advance_to_discard(&mut self, actor: PlayerId, stage: &str) {
        for _ in 0..8 {
            if self.engine.pending_object_choice_decision().is_some()
                || self.engine.pending_object_group_decision().is_some()
            {
                self.paired(stage);
                self.choose_discard(actor);
                return;
            }
            assert!(matches!(
                pass(&mut self.engine, &mut self.id),
                MagicOutcome::Committed(_)
                    | MagicOutcome::SuspendedObjectChoice(_)
                    | MagicOutcome::SuspendedObjectGroup(_)
            ));
        }
        panic!("missing discard at {stage}");
    }

    fn choose_discard(&mut self, actor: PlayerId) {
        replay_discard_from_independent_root(&self.engine, actor);
        let command = discard_command(&self.engine, actor);
        let opponent = if actor == A { B } else { A };
        self.engine
            .player_view_action_for_command(
                &mut ViewerProjection::for_player_view(actor, 7),
                actor,
                &command,
            )
            .expect("owner can bind discard choice");
        assert!(
            self.engine
                .player_view_action_for_command(
                    &mut ViewerProjection::for_player_view(opponent, 7),
                    opponent,
                    &command,
                )
                .is_err(),
            "opponent cannot issue the private discard choice"
        );
        self.id = self.engine.pending_command_id().unwrap().0;
        assert!(matches!(
            submit(&mut self.engine, &mut self.id, actor, command),
            MagicOutcome::Committed(_)
        ));
    }
}

fn discard_command(engine: &MagicEngine, actor: PlayerId) -> MagicCommand {
    let hand = region(engine, actor, ZoneKind::Hand);
    if let Some(choice) = engine.pending_object_choice_decision() {
        assert_eq!(choice.player, actor);
        let object = *choice
            .candidates
            .iter()
            .find(|id| hand.contains(id))
            .expect("owned discard");
        MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object,
        }
    } else {
        let choice = engine
            .pending_object_group_decision()
            .expect("discard choice");
        assert_eq!(choice.player, actor);
        let object = *choice
            .candidates
            .iter()
            .find(|id| hand.contains(id))
            .expect("owned discard");
        MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: vec![object],
        }
    }
}

fn replay_discard_from_independent_root(engine: &MagicEngine, actor: PlayerId) {
    use mtg::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: actor,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: vizier_core::Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(actor, 7);
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(mtg::SemanticLocation {
                region: mtg::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let bytes = mtg::encode_player_view(&view).unwrap();
    let decoded = mtg::decode_player_view(&bytes, engine.card_pack()).unwrap();
    assert_eq!(decoded, view);
    let mut hypothesis = engine
        .recipient_audit_successors(&projection, &decoded)
        .unwrap();
    hypothesis.rights = engine.recipient_hidden_rights(actor).unwrap();
    for player in [A, B] {
        let (library, hand) = engine.hidden_zone_cards(player);
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(player, hand);
    }
    let mut root = MagicEngine::from_semantic_graph(
        MatchId([57; 16]),
        [57; 32],
        engine.card_pack().clone(),
        decoded.recipient().graph(),
        &hypothesis,
    )
    .expect("discard owner can reconstruct a root");
    let before = region(&root, actor, ZoneKind::Hand).len();
    let command = discard_command(&root, actor);
    root.player_view_action_for_command(
        &mut ViewerProjection::for_player_view(actor, 7),
        actor,
        &command,
    )
    .expect("independent root binds the discard action");
    let mut id = root.pending_command_id().expect("pending command").0;
    assert!(matches!(
        submit(&mut root, &mut id, actor, command),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(region(&root, actor, ZoneKind::Hand).len() + 1, before);
}

#[test]
fn cry_haunt_private_discard_choices_roundtrip_both_recipient_roots() {
    let mut fixture = CryFixture::new();
    fixture.paired("initial");
    let a_hand_at_start = region(&fixture.engine, A, ZoneKind::Hand).len();
    let mana = mtg::ManaAbilityActivation {
        source: fixture.object(SWAMP, A, ZoneKind::Battlefield),
        ability_ordinal: 0,
        mana_kind: None,
        counters_removed: None,
        sacrifice: None,
    };
    assert!(matches!(
        submit(
            &mut fixture.engine,
            &mut fixture.id,
            A,
            MagicCommand::ActivateManaAbility { activation: mana }
        ),
        MagicOutcome::Committed(_)
    ));
    let cry = fixture.object(CRY, A, ZoneKind::Hand);
    let MagicOutcome::Suspended(target) = submit(
        &mut fixture.engine,
        &mut fixture.id,
        A,
        MagicCommand::CastSpell { object: cry },
    ) else {
        panic!("Cry target decision");
    };
    fixture.paired("cry-target");
    let outcome = submit(
        &mut fixture.engine,
        &mut fixture.id,
        A,
        target.choose_single(Target::Player(B)).unwrap(),
    );
    finish_payment(&mut fixture.engine, &mut fixture.id, outcome);
    fixture.advance_to_discard(B, "initial-private-discard");
    assert_eq!(region(&fixture.engine, B, ZoneKind::Hand).len(), 1);
    fixture.advance_to_target("haunt-target");
    let haunted = fixture.object(CREATURE, B, ZoneKind::Battlefield);
    fixture.choose_target(Target::Object(haunted));
    for _ in 0..2 {
        assert!(matches!(
            pass(&mut fixture.engine, &mut fixture.id),
            MagicOutcome::Committed(_)
        ));
    }
    fixture.object(CRY, A, ZoneKind::Exile);
    fixture.paired("linked-exile");
    for _ in 0..3 {
        let source = {
            let flow = fixture.engine.state().active_flow_context().unwrap();
            flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap()).unwrap().iter().copied().find(|object| {
                flow.objects().any(|(id, state)| id == *object && matches!(&state.role, mtg::state::ObjectRole::Permanent(permanent) if permanent.base_controller == A && !permanent.tapped) && state.representation.card_like().and_then(mtg::state::CardLikeRepresentation::card_definition) == fixture.engine.card_pack().id_for_name(SWAMP))
            }).expect("untapped Swamp")
        };
        let activation = mtg::ManaAbilityActivation {
            source,
            ability_ordinal: 0,
            mana_kind: None,
            counters_removed: None,
            sacrifice: None,
        };
        assert!(matches!(
            submit(
                &mut fixture.engine,
                &mut fixture.id,
                A,
                MagicCommand::ActivateManaAbility { activation }
            ),
            MagicOutcome::Committed(_)
        ));
    }
    let removal = fixture.object(HELPER, A, ZoneKind::Hand);
    let MagicOutcome::Suspended(target) = submit(
        &mut fixture.engine,
        &mut fixture.id,
        A,
        MagicCommand::CastSpell { object: removal },
    ) else {
        panic!("removal target decision");
    };
    let outcome = submit(
        &mut fixture.engine,
        &mut fixture.id,
        A,
        target.choose_single(Target::Object(haunted)).unwrap(),
    );
    finish_payment(&mut fixture.engine, &mut fixture.id, outcome);
    fixture.advance_to_target("death-trigger-target");
    fixture.choose_target(Target::Player(A));
    fixture.advance_to_discard(A, "death-trigger-private-discard");
    assert_eq!(
        region(&fixture.engine, A, ZoneKind::Hand).len() + 3,
        a_hand_at_start
    );
    assert_eq!(region(&fixture.engine, A, ZoneKind::Graveyard).len(), 2);
    fixture.object(CRY, A, ZoneKind::Exile);
    fixture.paired("completed");
}
