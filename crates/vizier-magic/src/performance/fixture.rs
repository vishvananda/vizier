use std::collections::BTreeMap;

use vizier_core::{CheckedI64, DeterministicRng, EventSeq, MatchId, ObjectId, PlayerId};

use super::{PerformanceError, workload_error};
use crate::CardPack;
use crate::state::{
    CardLikeRepresentation, CardSubstrate, DamageState, ExecutionState, FaceOrientation, FaceState,
    MagicState, ObjectLocation, ObjectProvenance, ObjectRole, ObjectState, PermanentState,
    Representation, Timestamp, VirtualObjectKind, ZoneKind,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub(super) struct LiveArenaCounts {
    pub(super) live_players: usize,
    pub(super) live_objects: usize,
    pub(super) live_effects: usize,
    pub(super) live_relations: usize,
    pub(super) live_stack_items: usize,
    pub(super) live_decisions: usize,
    pub(super) pending_triggers: usize,
    pub(super) continuation_frames: usize,
}

pub(super) fn live_arena_counts(state: &MagicState) -> LiveArenaCounts {
    let mut live_players = 0;
    let mut live_stack_items = 0;
    let mut live_decisions = 0;
    let mut pending_triggers = 0;
    let mut continuation_frames = 0;
    for instance in state.instances.values() {
        live_players += instance.players.len();
        if let ExecutionState::AwaitingDecision { continuation, .. } = &instance.execution {
            live_decisions += 1;
            continuation_frames += continuation.frames.len();
        }
        if let ExecutionState::SuspendedBySubgame { continuation, .. } = &instance.execution {
            continuation_frames += continuation.frames.len();
        }
        for (_, flow) in instance.flows.iter() {
            pending_triggers += flow.pending_triggers.len();
            if let Some(region) = instance.regions.get(flow.stack.region) {
                live_stack_items += region.loose_objects.len();
                live_stack_items += region
                    .containers
                    .iter()
                    .map(|(_, container)| container.objects.len())
                    .sum::<usize>();
            }
        }
    }
    LiveArenaCounts {
        live_players,
        live_objects: state.objects().len(),
        live_effects: state.effects().len(),
        live_relations: state.relations().len(),
        live_stack_items,
        live_decisions,
        pending_triggers,
        continuation_frames,
    }
}

pub(super) struct PermanentFixture {
    pub(super) state: MagicState,
    pub(super) objects: Vec<ObjectId>,
}

pub(super) fn two_player_permanents(
    pack: &CardPack,
    oracle: &str,
    match_id: MatchId,
    seed_byte: u8,
    count: usize,
    controller: PlayerId,
    tapped: bool,
) -> Result<PermanentFixture, PerformanceError> {
    let rng = DeterministicRng::new(match_id, [seed_byte; 32], 0).snapshot();
    let mut state = MagicState::new_two_player(match_id, [controller, PlayerId(2)], rng)
        .map_err(|error| workload_error(format!("performance state: {error}")))?;
    let game = state.root_game;
    let battlefield = state
        .instances
        .get(game)
        .expect("root game")
        .regions
        .iter()
        .find_map(|(id, region)| (region.kind == ZoneKind::Battlefield).then_some(id))
        .expect("two-player state has a battlefield");
    let definition = pack
        .id_for_oracle(oracle)
        .ok_or_else(|| workload_error(format!("performance cardpack is missing {oracle}")))?;
    let face = pack
        .get(definition)
        .ok_or_else(|| workload_error(format!("performance definition {oracle} is missing")))?
        .default_face;
    let mut objects = Vec::with_capacity(count);

    for _ in 0..count {
        let object = state
            .objects_mut()
            .insert_with(|id| ObjectState {
                id,
                game,
                location: ObjectLocation {
                    region: battlefield,
                    container: None,
                },
                representation: Representation::CardLike(CardLikeRepresentation {
                    substrate: CardSubstrate::Virtual {
                        definition,
                        owner: controller,
                        kind: VirtualObjectKind::RulesCreated,
                        created_by: EventSeq(0),
                    },
                    face: FaceState {
                        face,
                        face_down: None,
                        orientation: FaceOrientation::Normal,
                        cast_method: None,
                        mask_payment: None,
                    },
                    copy: None,
                }),
                role: ObjectRole::Permanent(permanent(controller, tapped)),
                keyword_counter_stamps: None,
                counters: BTreeMap::new(),
                designations: crate::state::SharedDesignationSet::default(),
                provenance: ObjectProvenance::created(id, EventSeq(0)),
                created_at: Timestamp(1),
                entered_location_at: Timestamp(1),
            })
            .map_err(|error| workload_error(format!("performance object: {error}")))?;
        state
            .instances
            .get_mut(game)
            .expect("root game")
            .regions
            .get_mut(battlefield)
            .expect("battlefield")
            .loose_objects
            .push(object);
        objects.push(object);
    }
    Ok(PermanentFixture { state, objects })
}

pub(super) fn permanent(controller: PlayerId, tapped: bool) -> PermanentState {
    PermanentState {
        base_controller: controller,
        controlled_since: Timestamp(1),
        tapped,
        tap_state_epoch: Timestamp(1),
        phased_out: false,
        damage: DamageState {
            marked: CheckedI64::ZERO,
            deathtouch_sources: Vec::new(),
            last_marked_at: None,
        },
        battlefield_timestamp: Timestamp(1),
        last_declared_attacker_turn: None,
    }
}
