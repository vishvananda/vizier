#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! Exhaustive translation of Vizier `CommittedBatch` events into per-viewer
//! `magic_table_proto::RedactedEvent`s.

use magic_table_proto::{
    CardRef, LossReasonTag, MoveReasonTag, PhaseKind, RedactedEvent, SeatId, StepKind, TargetRef,
    ZoneKind, ZonePositionRef,
};
use vizier_core::ObjectId;
use vizier_engine::region::{ObjectLocation, RegionScope};
use vizier_magic::MagicEngine;
use vizier_magic::state::{
    CardSubstrate, CommittedBatch, DamageRecipient, EndReason, MagicEventKind, ObjectReference,
    PhaseKind as VPhase, PlayerParticipation, Representation, StepKind as VStep, VisibilityScope,
    ZoneKind as VZone, ZoneMoveReason,
};

use crate::cards::{card_ref, token_ref};
use crate::handles::{ViewerStreamState, player_to_seat, seat_to_player};

pub(crate) const fn map_phase_step(
    phase: VPhase,
    step: Option<VStep>,
    in_pregame: bool,
) -> (PhaseKind, StepKind) {
    if in_pregame {
        return (PhaseKind::Pregame, StepKind::Pregame);
    }
    let p = match phase {
        VPhase::Beginning => PhaseKind::Beginning,
        VPhase::PrecombatMain => PhaseKind::PrecombatMain,
        VPhase::Combat => PhaseKind::Combat,
        VPhase::PostcombatMain => PhaseKind::PostcombatMain,
        VPhase::Ending => PhaseKind::Ending,
    };
    let s = match step {
        Some(VStep::Untap) => StepKind::Untap,
        Some(VStep::Upkeep) => StepKind::Upkeep,
        Some(VStep::Draw) => StepKind::Draw,
        Some(VStep::BeginningOfCombat) => StepKind::BeginCombat,
        Some(VStep::DeclareAttackers) => StepKind::DeclareAttackers,
        Some(VStep::DeclareBlockers) => StepKind::DeclareBlockers,
        Some(VStep::FirstStrikeCombatDamage) => StepKind::FirstStrikeCombatDamage,
        Some(VStep::CombatDamage) => StepKind::CombatDamage,
        Some(VStep::EndOfCombat) => StepKind::EndCombat,
        Some(VStep::End) => StepKind::End,
        Some(VStep::Cleanup) => StepKind::Cleanup,
        None => match phase {
            VPhase::Beginning => StepKind::Untap,
            VPhase::PrecombatMain => StepKind::PrecombatMain,
            VPhase::Combat => StepKind::BeginCombat,
            VPhase::PostcombatMain => StepKind::PostcombatMain,
            VPhase::Ending => StepKind::End,
        },
    };
    (p, s)
}

pub(crate) const fn map_zone_kind(kind: VZone) -> ZoneKind {
    match kind {
        VZone::Library => ZoneKind::Library,
        VZone::Hand => ZoneKind::Hand,
        VZone::Graveyard => ZoneKind::Graveyard,
        VZone::Battlefield => ZoneKind::Battlefield,
        VZone::Stack => ZoneKind::Stack,
        VZone::Exile | VZone::Ante => ZoneKind::Exile,
        VZone::Command => ZoneKind::Command,
    }
}

pub(crate) const fn map_end_reason_loss(reason: EndReason) -> LossReasonTag {
    match reason {
        EndReason::LifeTotal => LossReasonTag::LifeZero,
        EndReason::EmptyLibrary => LossReasonTag::EmptyLibraryDraw,
        EndReason::Concession => LossReasonTag::Conceded,
        EndReason::Rule(_) => LossReasonTag::Effect,
    }
}

pub(crate) fn zone_for_location(
    engine: &MagicEngine,
    loc: ObjectLocation,
) -> (ZoneKind, Option<SeatId>) {
    let inst = engine.state().active_instance();
    let Some(region) = inst.regions.get(loc.region) else {
        return (ZoneKind::Exile, None);
    };
    let zone = map_zone_kind(region.kind);
    let owner = match region.scope {
        RegionScope::Shared | RegionScope::Team(_) | RegionScope::Flow(_) => None,
        RegionScope::Player(p) => Some(player_to_seat(p)),
    };
    (zone, owner)
}

pub(crate) fn viewer_can_see_zone(
    viewer: Option<SeatId>,
    zone: ZoneKind,
    owner: Option<SeatId>,
) -> bool {
    match zone {
        ZoneKind::Battlefield
        | ZoneKind::Stack
        | ZoneKind::Graveyard
        | ZoneKind::Exile
        | ZoneKind::Command => true,
        ZoneKind::Hand => viewer.is_some() && viewer == owner,
        ZoneKind::Library | ZoneKind::Sideboard => false,
    }
}

pub(crate) fn viewer_in_scope(viewer: Option<SeatId>, scope: &VisibilityScope) -> bool {
    match scope {
        VisibilityScope::Public => true,
        VisibilityScope::Private => false,
        VisibilityScope::Players(players) => viewer
            .map(seat_to_player)
            .is_some_and(|p| players.contains(&p)),
    }
}

const fn map_move_reason(reason: ZoneMoveReason) -> MoveReasonTag {
    match reason {
        ZoneMoveReason::RetainedDraw => MoveReasonTag::Draw,
        ZoneMoveReason::Ordinary | ZoneMoveReason::DeclinedMadness => MoveReasonTag::Put,
        ZoneMoveReason::Mill => MoveReasonTag::Mill,
        ZoneMoveReason::Sacrifice | ZoneMoveReason::Exploit(_) => MoveReasonTag::Sacrifice,
        ZoneMoveReason::Discard(_) => MoveReasonTag::Discard,
    }
}

/// The handle of an object that an event names. By the end of the batch it can
/// have left the place where the event found it, as a spell that dealt damage
/// has. Then it is the one that the viewer had before, if there is one.
fn named_object(
    engine: &MagicEngine,
    object: ObjectId,
    viewer_state: &mut ViewerStreamState,
) -> Option<magic_table_proto::ObjHandle> {
    if engine.state().active_object(object).is_none() {
        return viewer_state.departed(object);
    }
    handle_for_live(engine, object, viewer_state)
}

fn damage_source(
    engine: &MagicEngine,
    source: &ObjectReference,
    viewer_state: &mut ViewerStreamState,
) -> Option<magic_table_proto::ObjHandle> {
    let object = match source {
        ObjectReference::Live(object) => *object,
        ObjectReference::LastKnown(_) => engine.object_reference_incarnation(source)?,
    };
    named_object(engine, object, viewer_state)
}

fn emit_zone_transitions(
    batch: &vizier_magic::state::ZoneChangeBatch,
    is_draw: bool,
    engine: &MagicEngine,
    viewer_state: &mut ViewerStreamState,
    out: &mut Vec<RedactedEvent>,
) {
    let viewer = viewer_state.viewer();
    for tr in &batch.transitions {
        let (from_z, from_owner) = zone_for_location(engine, tr.from.location);
        let owner_seat = player_to_seat(tr.last_known.effective_owner);
        let from_visible = viewer_can_see_zone(viewer, from_z, from_owner.or(Some(owner_seat)));
        let from_face = from_visible && !is_face_down(&tr.last_known.object.representation);
        let from_handle = from_visible.then(|| {
            let key = viewer_state.key_for(tr.old_object, from_z, owner_seat);
            viewer_state.handle_for(key)
        });

        for succ in &tr.successors {
            let (to_z, to_owner) = zone_for_location(engine, succ.to.location);
            let to_visible = viewer_can_see_zone(viewer, to_z, to_owner.or(Some(owner_seat)));
            let to_face = to_visible && !is_face_down(&succ.object.representation);
            let to_handle = to_visible.then(|| {
                let key = viewer_state.key_for(succ.object.id, to_z, owner_seat);
                viewer_state.handle_for(key)
            });
            // A face that is down at both visible ends stays unnamed, even to
            // its owner: the observation names it for a viewer who may look.
            let card = if from_face || to_face {
                card_ref_from_representation(engine, &succ.object.representation)
            } else {
                None
            };
            let cause = if is_draw {
                MoveReasonTag::Draw
            } else {
                map_move_reason(tr.reason)
            };
            out.push(RedactedEvent::ZoneMove {
                owner: owner_seat,
                from: ZonePositionRef {
                    zone: from_z,
                    position_from_top: None,
                    position_from_bottom: None,
                },
                to: ZonePositionRef {
                    zone: to_z,
                    position_from_top: None,
                    position_from_bottom: None,
                },
                from_handle,
                to_handle,
                card,
                reason: cause,
            });
        }
    }
}

pub(crate) fn is_face_down(representation: &Representation) -> bool {
    representation
        .card_like()
        .is_some_and(|card| card.face.face_down.is_some())
}

pub(crate) fn card_ref_from_representation(
    engine: &MagicEngine,
    rep: &Representation,
) -> Option<CardRef> {
    let pack = engine.card_pack();
    match rep {
        Representation::CardLike(card_like) => match &card_like.substrate {
            CardSubstrate::Components { definition, .. }
            | CardSubstrate::Virtual { definition, .. } => Some(card_ref(pack, *definition)),
            CardSubstrate::Token { definition, .. } => Some(token_ref(pack, *definition)),
            CardSubstrate::Opaque { .. } => None,
        },
        Representation::Emblem { definition, .. } => Some(card_ref(pack, *definition)),
        Representation::Ability { .. } | Representation::InherentAbility(_) => None,
    }
}

/// Projects committed Vizier batches into per-viewer redacted events.
pub(crate) fn project_batches(
    engine: &MagicEngine,
    batches: &[CommittedBatch],
    viewer_state: &mut ViewerStreamState,
) -> Vec<RedactedEvent> {
    let mut out = Vec::new();
    let viewer = viewer_state.viewer();

    for batch in batches {
        for ev in &batch.events {
            // The engine keeps a shuffle private for the order it holds. That
            // there was one, everybody sees.
            let is_shuffle = matches!(ev.kind, MagicEventKind::RegionShuffled(_));
            if !is_shuffle && !viewer_in_scope(viewer, &ev.visibility) {
                continue;
            }
            project_one_event(engine, &ev.kind, viewer_state, &mut out);
        }
    }
    out
}

fn project_one_event(
    engine: &MagicEngine,
    kind: &MagicEventKind,
    viewer_state: &mut ViewerStreamState,
    out: &mut Vec<RedactedEvent>,
) {
    match kind {
        MagicEventKind::RegionShuffled(sh) => {
            let loc = ObjectLocation {
                region: sh.region,
                container: None,
            };
            let (z, owner) = zone_for_location(engine, loc);
            if z == ZoneKind::Library
                && let Some(seat) = owner
            {
                viewer_state.on_shuffle(seat);
                out.push(RedactedEvent::LibraryShuffled { owner: seat });
            }
        }
        MagicEventKind::CardsDrawn { cards, .. } => {
            emit_zone_transitions(cards, true, engine, viewer_state, out);
        }
        MagicEventKind::ZoneChanged(zcb) => {
            emit_zone_transitions(zcb, false, engine, viewer_state, out);
        }
        MagicEventKind::LifeChanged {
            player,
            before,
            after,
            ..
        } => {
            let old_life = i32::try_from(before.get()).unwrap_or(0);
            let new_life = i32::try_from(after.get()).unwrap_or(0);
            if old_life != new_life {
                out.push(RedactedEvent::LifeChanged {
                    seat: player_to_seat(*player),
                    delta: new_life.saturating_sub(old_life),
                    new_life,
                    is_damage: false,
                    is_combat_damage: false,
                });
            }
        }
        MagicEventKind::DamageDealt(dmg) => {
            for assign in &dmg.assignments {
                let Some(src_h) = damage_source(engine, &assign.source, viewer_state) else {
                    continue;
                };
                for rec in &assign.recipients {
                    let (target, amount) = match *rec {
                        DamageRecipient::Player { player, amount, .. } => (
                            TargetRef::Player {
                                seat: player_to_seat(player),
                            },
                            u32::try_from(amount.get().max(0)).unwrap_or(0),
                        ),
                        DamageRecipient::Object { object, amount } => {
                            let Some(h) = named_object(engine, object, viewer_state) else {
                                continue;
                            };
                            (
                                TargetRef::Object { handle: h },
                                u32::try_from(amount.get().max(0)).unwrap_or(0),
                            )
                        }
                    };
                    out.push(RedactedEvent::DamageDealt {
                        source_handle: src_h,
                        target,
                        amount,
                        is_combat: assign.combat,
                        deathtouch: assign.deathtouch,
                    });
                }
            }
        }
        MagicEventKind::TurnChanged { before, after, .. } => {
            if before.ordinal != after.ordinal {
                out.push(RedactedEvent::TurnBegan {
                    turn: u32::try_from(after.ordinal).unwrap_or(0),
                    active_seat: player_to_seat(after.player.id()),
                });
            }
            if before.phase != after.phase || before.step != after.step {
                let (phase, step) = map_phase_step(after.phase, after.step, false);
                out.push(RedactedEvent::StepChanged { phase, step });
            }
        }
        MagicEventKind::ParticipationChanged { player, after, .. } => match after {
            PlayerParticipation::Playing => {}
            PlayerParticipation::Lost { reason, .. } => {
                out.push(RedactedEvent::PlayerEliminated {
                    seat: player_to_seat(*player),
                    reason: map_end_reason_loss(*reason),
                });
            }
            PlayerParticipation::Conceded { .. } | PlayerParticipation::Left { .. } => {
                out.push(RedactedEvent::PlayerEliminated {
                    seat: player_to_seat(*player),
                    reason: LossReasonTag::Conceded,
                });
            }
        },
        MagicEventKind::DungeonProgressChanged { .. }
        | MagicEventKind::EvidenceCollected { .. }
        | MagicEventKind::Surveilled { .. }
        | MagicEventKind::KeywordActionPerformed { .. }
        | MagicEventKind::CardsLookedAt { .. }
        | MagicEventKind::RoomDoorsUnlocked { .. }
        | MagicEventKind::RoomFullyUnlocked { .. }
        | MagicEventKind::OpeningHandChanged { .. }
        | MagicEventKind::GameInstanceCreated(_)
        | MagicEventKind::GameInstanceStatusChanged { .. }
        | MagicEventKind::DayNightChanged { .. }
        | MagicEventKind::RegionReordered(_)
        | MagicEventKind::RegionRandomSelection(_)
        | MagicEventKind::RandomOutcome(_)
        | MagicEventKind::ObjectCoinFlip(_)
        | MagicEventKind::CalledCoinFlip(_)
        | MagicEventKind::InherentAbilityRemoved { .. }
        | MagicEventKind::ObjectsMerged { .. }
        | MagicEventKind::ObjectCreated { .. }
        | MagicEventKind::ManaChanged { .. }
        | MagicEventKind::SpeedChanged { .. }
        | MagicEventKind::TurnUsageChanged { .. }
        | MagicEventKind::RulesHistoryChanged { .. }
        | MagicEventKind::FailedDrawAttemptsChanged { .. }
        | MagicEventKind::PlayerDesignationsChanged { .. }
        | MagicEventKind::ObjectDesignationsChanged { .. }
        | MagicEventKind::TeamParticipationChanged { .. }
        | MagicEventKind::PermanentChanged { .. }
        | MagicEventKind::ObjectInformationCaptured(_)
        | MagicEventKind::CopyStateChanged { .. }
        | MagicEventKind::FaceStateChanged { .. }
        | MagicEventKind::StackChoicesChanged { .. }
        | MagicEventKind::DamageChanged { .. }
        | MagicEventKind::ObjectCounterChanged { .. }
        | MagicEventKind::ComponentOwnerChanged { .. }
        | MagicEventKind::ObjectKnowledgeGranted { .. }
        | MagicEventKind::PlayerCounterChanged { .. }
        | MagicEventKind::TeamCounterChanged { .. }
        | MagicEventKind::EffectCreated(_)
        | MagicEventKind::EffectRemoved { .. }
        | MagicEventKind::RegenerationShieldUsed { .. }
        | MagicEventKind::EffectChanged { .. }
        | MagicEventKind::RelationCreated(_)
        | MagicEventKind::RelationRemoved { .. }
        | MagicEventKind::PriorityChanged { .. }
        | MagicEventKind::CombatChanged { .. }
        | MagicEventKind::PendingTriggersChanged { .. }
        | MagicEventKind::StackResolvingChanged { .. }
        | MagicEventKind::FlowStatusChanged { .. }
        | MagicEventKind::ExecutionChanged { .. }
        | MagicEventKind::SchedulerChanged { .. }
        | MagicEventKind::MatchStatusChanged { .. }
        | MagicEventKind::RulesHistoryAppended { .. }
        | MagicEventKind::CardSpecialized(_)
        | MagicEventKind::SpellControllerChanged { .. } => {}
    }
}

fn handle_for_live(
    engine: &MagicEngine,
    oid: ObjectId,
    viewer_state: &mut ViewerStreamState,
) -> Option<magic_table_proto::ObjHandle> {
    let obj = engine.state().active_object(oid)?;
    let (z, owner) = zone_for_location(engine, obj.location);
    if !viewer_can_see_zone(viewer_state.viewer(), z, owner) {
        return None;
    }
    let key = viewer_state.key_for(oid, z, owner.unwrap_or(SeatId(0)));
    Some(viewer_state.handle_for(key))
}
