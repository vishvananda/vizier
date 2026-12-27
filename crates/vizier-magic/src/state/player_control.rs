//! CR 723. Effects that give one player control of another player. They live
//! in the turn schedule of a flow, in the order of their creation. The turn
//! change sets the decision authority of the game from the active ones.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::PlayerId;

use super::hash_key::StateHasher;
use super::{DecisionAuthority, GameInstanceState, ObjectReference, PhaseKind, TurnMachineState};

/// The time for which a player is controlled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlSpan {
    /// The next turn that the player really takes (CR 723.1).
    NextTurn,
    /// The next combat phase that the player really has (CR 723.1).
    NextCombat,
}

/// One effect of control of a player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerControl<R = ObjectReference> {
    /// The player who makes the decisions.
    pub controller: PlayerId,
    /// The player who is controlled.
    pub controlled: PlayerId,
    pub span: ControlSpan,
    /// The object whose effect this is.
    pub source: R,
    /// Whether the span runs now. An effect that is not active waits for its
    /// span; a skipped turn does not start it (CR 723.1b).
    pub active: bool,
}

impl<R> PlayerControl<R> {
    /// A phase of the turn of `player` ends and another begins: the control
    /// of a combat phase ends with it, and one that waits for this combat
    /// phase starts.
    pub(crate) fn change_phase(
        controls: &mut Vec<Self>,
        player: PlayerId,
        before: PhaseKind,
        after: PhaseKind,
    ) {
        if before == PhaseKind::Combat {
            controls.retain(|control| !control.active || control.span != ControlSpan::NextCombat);
        }
        if after == PhaseKind::Combat {
            for control in controls {
                if control.controlled == player && control.span == ControlSpan::NextCombat {
                    control.active = true;
                }
            }
        }
    }

    /// A turn of `player` begins: the active effects end, and each effect that
    /// waits for this turn starts.
    pub(crate) fn begin_turn(controls: &mut Vec<Self>, player: PlayerId) {
        controls.retain(|control| !control.active);
        for control in controls {
            if control.controlled == player && control.span == ControlSpan::NextTurn {
                control.active = true;
            }
        }
    }
}

/// Sets each decision authority of `game` from the active effects of `after`.
pub(super) fn apply(
    game: &mut GameInstanceState,
    before: &TurnMachineState,
    after: &TurnMachineState,
) {
    // Only a change of the effects changes an authority: another turn event
    // in a resolution leaves every authority as it is.
    let held = |turn: &TurnMachineState| {
        turn.schedule()
            .map_or_else(Vec::new, |schedule| schedule.controls.clone())
    };
    if held(before) == held(after) {
        return;
    }
    let controls = after
        .schedule()
        .map_or(&[][..], |schedule| schedule.controls.as_slice());
    for (player, authority) in &mut game.decision_authority {
        *authority = authority_from(controls, *player);
    }
}

/// The authority over `player` that the active effects give. The latest
/// effect on a player works (CR 723.1a).
fn authority_from(controls: &[PlayerControl], player: PlayerId) -> DecisionAuthority {
    controls
        .iter()
        .rev()
        .find(|control| control.active && control.controlled == player)
        .map_or(DecisionAuthority::SelfControlled, |control| {
            DecisionAuthority::ControlledBy {
                player: control.controller,
                source: control.source.clone(),
            }
        })
}

/// The authority over `player` once their turn has begun, for a question that
/// the turn change asks before it is committed (CR 723.5).
pub(crate) fn authority_as_turn_begins(
    turn: &TurnMachineState,
    player: PlayerId,
) -> DecisionAuthority {
    let mut controls = turn
        .schedule()
        .map_or_else(Vec::new, |schedule| schedule.controls.clone());
    PlayerControl::begin_turn(&mut controls, player);
    authority_from(&controls, player)
}

pub(super) fn hash<H: StateHasher>(hash: &mut H, controls: &[PlayerControl]) {
    // Written only when present, so that other states keep their hash.
    if controls.is_empty() {
        return;
    }
    hash.tag(2);
    hash.u32(u32::try_from(controls.len()).unwrap_or(u32::MAX));
    for control in controls {
        hash.u32(control.controller.0);
        hash.u32(control.controlled.0);
        hash.tag(match control.span {
            ControlSpan::NextTurn => 1,
            ControlSpan::NextCombat => 2,
        });
        super::hash_entity::hash_object_reference(hash, &control.source);
        hash.tag(u8::from(control.active));
    }
}

/// A waiting and an active effect for each player and span bound the list.
pub(super) fn valid(turn: &TurnMachineState, game: &GameInstanceState) -> bool {
    turn.schedule().is_none_or(|schedule| {
        schedule.controls.len() <= game.players.len().saturating_mul(4)
            && schedule.controls.iter().all(|control| {
                game.players.contains_key(&control.controller)
                    && game.players.contains_key(&control.controlled)
            })
    })
}
