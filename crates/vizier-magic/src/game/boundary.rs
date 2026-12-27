use crate::state::{
    Duration, FlowId, GameInstanceId, ManaExpiry, PhaseKind, ScheduledPart, StepKind, TurnId,
    TurnMachineState,
};
use smallvec::SmallVec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BoundaryEdge {
    Start,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BoundaryOccurrence {
    pub edge: BoundaryEdge,
    pub part: ScheduledPart,
    pub turn: TurnId,
    pub active_player: Option<vizier_core::PlayerId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BoundaryTransition {
    // A transition has at most six endpoints. Keep them inline without
    // imposing a new semantic bound if the boundary model later expands.
    pub occurrences: SmallVec<[BoundaryOccurrence; 6]>,
}

impl BoundaryTransition {
    pub(super) fn between(before: &TurnMachineState, after: &TurnMachineState) -> Self {
        let turn_changed = before.turn != after.turn;
        // An added phase can repeat the kind of the phase before it (CR 500.8).
        let phase_repeats = (before.step == Some(StepKind::EndOfCombat)
            && after.step == Some(StepKind::BeginningOfCombat))
            || (before.step.is_none()
                && after.step.is_none()
                && before.step_ordinal != after.step_ordinal);
        let phase_changed = turn_changed || before.phase != after.phase || phase_repeats;
        let step_changed =
            phase_changed || before.step != after.step || before.step_ordinal != after.step_ordinal;
        let mut occurrences = SmallVec::new();

        if step_changed && let Some(step) = before.step {
            occurrences.push(occurrence(
                BoundaryEdge::End,
                ScheduledPart::Step(step),
                before,
            ));
        }
        if phase_changed {
            occurrences.push(occurrence(
                BoundaryEdge::End,
                ScheduledPart::Phase(before.phase),
                before,
            ));
        }
        if turn_changed {
            occurrences.push(occurrence(
                BoundaryEdge::End,
                ScheduledPart::Turn(before.turn),
                before,
            ));
            occurrences.push(occurrence(
                BoundaryEdge::Start,
                ScheduledPart::Turn(after.turn),
                after,
            ));
        }
        if phase_changed {
            occurrences.push(occurrence(
                BoundaryEdge::Start,
                ScheduledPart::Phase(after.phase),
                after,
            ));
        }
        if step_changed && let Some(step) = after.step {
            occurrences.push(occurrence(
                BoundaryEdge::Start,
                ScheduledPart::Step(step),
                after,
            ));
        }

        Self { occurrences }
    }

    pub(super) fn expires_mana(&self, expiry: ManaExpiry) -> bool {
        match expiry {
            ManaExpiry::Step => self.ended_step_scope(),
            ManaExpiry::Phase => self.ended_phase_scope(),
            ManaExpiry::Turn => self.ended_turn_scope(),
            ManaExpiry::Never => false,
        }
    }

    pub(super) fn expires_duration(
        &self,
        duration: &Duration,
        game: GameInstanceId,
        flow: FlowId,
    ) -> bool {
        match duration {
            Duration::ForecastReveal { scope, .. } => {
                scope.game == game
                    && scope.flow == flow
                    && self.occurrences.iter().any(|occurrence| {
                        occurrence.edge == BoundaryEdge::Start
                            && match occurrence.part {
                                ScheduledPart::Step(step) => step != StepKind::Upkeep,
                                ScheduledPart::Phase(_) | ScheduledPart::Turn(_) => true,
                            }
                    })
            }
            Duration::UntilEndOfTurn(reference) => {
                reference.game == game
                    && reference.flow == flow
                    && self.contains_turn(
                        BoundaryEdge::Start,
                        ScheduledPart::Step(StepKind::Cleanup),
                        reference.turn,
                    )
            }
            Duration::UntilEndOfCombat(reference) => {
                reference.game == game
                    && reference.flow == flow
                    && self.contains_turn(
                        BoundaryEdge::End,
                        ScheduledPart::Phase(PhaseKind::Combat),
                        reference.turn,
                    )
            }
            Duration::UntilNextTurn {
                game: duration_game,
                flow: duration_flow,
                player,
                created_during,
            } => {
                *duration_game == game
                    && *duration_flow == flow
                    && self.occurrences.iter().any(|occurrence| {
                        occurrence.edge == BoundaryEdge::Start
                            && matches!(occurrence.part, ScheduledPart::Turn(_))
                            && occurrence.turn > *created_during
                            && occurrence.active_player == Some(*player)
                    })
            }
            Duration::DuringNextTurn {
                game: duration_game,
                flow: duration_flow,
                player,
                created_during,
            } => {
                // The turn is over when its cleanup step ends.
                *duration_game == game
                    && *duration_flow == flow
                    && self.occurrences.iter().any(|occurrence| {
                        occurrence.edge == BoundaryEdge::End
                            && matches!(occurrence.part, ScheduledPart::Turn(_))
                            && occurrence.turn > *created_during
                            && occurrence.active_player == Some(*player)
                    })
            }
            Duration::UntilNextStep {
                game: duration_game,
                flow: duration_flow,
                player,
                step,
                created_during,
            } => {
                *duration_game == game
                    && *duration_flow == flow
                    && self.occurrences.iter().any(|occurrence| {
                        // A draw deadline is the end of the upkeep step,
                        // whether or not a draw step follows. A combat
                        // deadline is the end of the end of combat step,
                        // or of a turn that has no combat.
                        let (edge, part) = if *step == StepKind::Draw {
                            (BoundaryEdge::End, StepKind::Upkeep)
                        } else if *step == StepKind::EndOfCombat {
                            (BoundaryEdge::End, StepKind::EndOfCombat)
                        } else {
                            (BoundaryEdge::Start, *step)
                        };
                        let reached =
                            occurrence.edge == edge && occurrence.part == ScheduledPart::Step(part);
                        let passed = *step == StepKind::EndOfCombat
                            && occurrence.edge == BoundaryEdge::End
                            && matches!(occurrence.part, ScheduledPart::Turn(_));
                        (reached || passed)
                            // The end step of the turn that made the
                            // effect can be the next one.
                            && (occurrence.turn > *created_during
                                || *step == StepKind::End && occurrence.turn == *created_during)
                            && occurrence.active_player == Some(*player)
                    })
            }
            Duration::Permanent
            | Duration::UntilControllerUntap(_)
            | Duration::WhileSource(_)
            | Duration::WhileSourceControlled(_)
            | Duration::MiracleReveal { .. }
            | Duration::WhileSourceRemainsTapped { .. }
            | Duration::UntilEvent(_)
            | Duration::UntilOccurrence { .. }
            | Duration::Uses(_) => false,
        }
    }

    pub(super) fn started_step(&self) -> Option<BoundaryOccurrence> {
        self.occurrences.iter().copied().find(|occurrence| {
            occurrence.edge == BoundaryEdge::Start
                && matches!(occurrence.part, ScheduledPart::Step(_))
        })
    }

    fn contains_turn(&self, edge: BoundaryEdge, part: ScheduledPart, turn: TurnId) -> bool {
        self.occurrences.iter().any(|occurrence| {
            occurrence.edge == edge && occurrence.part == part && occurrence.turn == turn
        })
    }

    fn ended_step_scope(&self) -> bool {
        self.occurrences.iter().any(|occurrence| {
            occurrence.edge == BoundaryEdge::End
                && matches!(
                    occurrence.part,
                    ScheduledPart::Step(_) | ScheduledPart::Phase(_) | ScheduledPart::Turn(_)
                )
        })
    }

    fn ended_phase_scope(&self) -> bool {
        self.occurrences.iter().any(|occurrence| {
            occurrence.edge == BoundaryEdge::End
                && matches!(
                    occurrence.part,
                    ScheduledPart::Phase(_) | ScheduledPart::Turn(_)
                )
        })
    }

    fn ended_turn_scope(&self) -> bool {
        self.occurrences.iter().any(|occurrence| {
            occurrence.edge == BoundaryEdge::End
                && matches!(occurrence.part, ScheduledPart::Turn(_))
        })
    }
}

fn occurrence(
    edge: BoundaryEdge,
    part: ScheduledPart,
    state: &TurnMachineState,
) -> BoundaryOccurrence {
    BoundaryOccurrence {
        edge,
        part,
        turn: state.turn,
        active_player: state.player.active(),
    }
}

#[cfg(test)]
mod tests {
    use vizier_core::PlayerId;

    use super::*;
    use crate::state::Timestamp;

    #[test]
    fn combat_subscription_expires_before_a_later_combat_but_keyword_lasts_to_cleanup() {
        let scope = crate::state::TurnIdRef {
            game: GameInstanceId::from_index(1),
            flow: FlowId::from_parts(1, 1),
            turn: TurnId(1),
        };
        let end = turn(1, 1, PhaseKind::Combat, Some(StepKind::EndOfCombat));
        let after = turn(1, 1, PhaseKind::PostcombatMain, None);
        let transition = BoundaryTransition::between(&end, &after);
        assert!(transition.expires_duration(
            &Duration::UntilEndOfCombat(scope),
            scope.game,
            scope.flow
        ));
        assert!(!transition.expires_duration(
            &Duration::UntilEndOfTurn(scope),
            scope.game,
            scope.flow
        ));
        let later = turn(1, 1, PhaseKind::Combat, Some(StepKind::BeginningOfCombat));
        let next = BoundaryTransition::between(&after, &later);
        assert!(!next.expires_duration(&Duration::UntilEndOfTurn(scope), scope.game, scope.flow));
    }

    #[test]
    fn unchanged_positions_have_no_boundary_but_repeated_steps_do() {
        let before = turn(1, 1, PhaseKind::Ending, Some(StepKind::Cleanup));
        let unchanged = BoundaryTransition::between(&before, &before);
        assert!(unchanged.occurrences.is_empty());
        assert_eq!(unchanged.started_step(), None);
        for expiry in [ManaExpiry::Step, ManaExpiry::Phase, ManaExpiry::Turn] {
            assert!(!unchanged.expires_mana(expiry));
        }

        let mut after = before.clone();
        after.step_ordinal += 1;
        let repeated = BoundaryTransition::between(&before, &after);
        assert_eq!(
            repeated.occurrences.as_slice(),
            &[
                boundary(
                    BoundaryEdge::End,
                    ScheduledPart::Step(StepKind::Cleanup),
                    1,
                    1
                ),
                boundary(
                    BoundaryEdge::Start,
                    ScheduledPart::Step(StepKind::Cleanup),
                    1,
                    1
                ),
            ]
        );
        assert!(repeated.expires_mana(ManaExpiry::Step));
        assert!(!repeated.expires_mana(ManaExpiry::Phase));
        assert!(!repeated.expires_mana(ManaExpiry::Turn));
    }

    #[test]
    fn step_transition_ends_then_starts_steps() {
        let before = turn(1, 1, PhaseKind::Beginning, Some(StepKind::Upkeep));
        let after = turn(1, 1, PhaseKind::Beginning, Some(StepKind::Draw));

        let transition = BoundaryTransition::between(&before, &after);

        assert_eq!(
            transition.occurrences.as_slice(),
            vec![
                boundary(
                    BoundaryEdge::End,
                    ScheduledPart::Step(StepKind::Upkeep),
                    1,
                    1
                ),
                boundary(
                    BoundaryEdge::Start,
                    ScheduledPart::Step(StepKind::Draw),
                    1,
                    1
                ),
            ]
        );
        assert_eq!(
            transition.started_step(),
            Some(boundary(
                BoundaryEdge::Start,
                ScheduledPart::Step(StepKind::Draw),
                1,
                1,
            ))
        );
    }

    #[test]
    fn phase_transition_nests_step_and_phase_boundaries() {
        let before = turn(1, 1, PhaseKind::Combat, Some(StepKind::EndOfCombat));
        let after = turn(1, 1, PhaseKind::PostcombatMain, None);
        let transition = BoundaryTransition::between(&before, &after);

        assert_eq!(
            transition.occurrences.as_slice(),
            vec![
                boundary(
                    BoundaryEdge::End,
                    ScheduledPart::Step(StepKind::EndOfCombat),
                    1,
                    1
                ),
                boundary(
                    BoundaryEdge::End,
                    ScheduledPart::Phase(PhaseKind::Combat),
                    1,
                    1
                ),
                boundary(
                    BoundaryEdge::Start,
                    ScheduledPart::Phase(PhaseKind::PostcombatMain),
                    1,
                    1
                ),
            ]
        );
        assert!(transition.expires_mana(ManaExpiry::Step));
        assert!(transition.expires_mana(ManaExpiry::Phase));
        assert!(!transition.expires_mana(ManaExpiry::Turn));
        assert!(!transition.expires_mana(ManaExpiry::Never));
        assert_eq!(transition.started_step(), None);
    }

    #[test]
    fn combat_deadline_expires_before_a_second_combat_in_the_same_turn() {
        let game = GameInstanceId::from_index(0);
        let flow = FlowId::from_parts(0, 1);
        let reference = crate::state::TurnIdRef {
            game,
            flow,
            turn: TurnId(1),
        };
        let combat_duration = Duration::UntilEndOfCombat(reference);
        let turn_duration = Duration::UntilEndOfTurn(reference);
        let first_end = turn(1, 1, PhaseKind::Combat, Some(StepKind::EndOfCombat));
        let main = turn(1, 1, PhaseKind::PostcombatMain, None);
        let second_start = turn(1, 1, PhaseKind::Combat, Some(StepKind::BeginningOfCombat));
        let end_first = BoundaryTransition::between(&first_end, &main);
        let start_second = BoundaryTransition::between(&main, &second_start);

        assert!(end_first.expires_duration(&combat_duration, game, flow));
        assert!(!end_first.expires_duration(&turn_duration, game, flow));
        assert!(!start_second.expires_duration(&turn_duration, game, flow));
    }

    #[test]
    fn turn_transition_ends_outward_and_starts_inward() {
        let before = turn(1, 1, PhaseKind::Ending, Some(StepKind::Cleanup));
        let after = turn(2, 2, PhaseKind::Beginning, Some(StepKind::Untap));

        assert_eq!(
            BoundaryTransition::between(&before, &after)
                .occurrences
                .as_slice(),
            vec![
                boundary(
                    BoundaryEdge::End,
                    ScheduledPart::Step(StepKind::Cleanup),
                    1,
                    1
                ),
                boundary(
                    BoundaryEdge::End,
                    ScheduledPart::Phase(PhaseKind::Ending),
                    1,
                    1
                ),
                boundary(BoundaryEdge::End, ScheduledPart::Turn(TurnId(1)), 1, 1),
                boundary(BoundaryEdge::Start, ScheduledPart::Turn(TurnId(2)), 2, 2),
                boundary(
                    BoundaryEdge::Start,
                    ScheduledPart::Phase(PhaseKind::Beginning),
                    2,
                    2
                ),
                boundary(
                    BoundaryEdge::Start,
                    ScheduledPart::Step(StepKind::Untap),
                    2,
                    2
                ),
            ]
        );
    }

    #[test]
    fn next_turn_duration_expires_only_for_its_scoped_player_boundary() {
        let game = GameInstanceId::from_index(0);
        let other_game = GameInstanceId::from_index(1);
        let flow = FlowId::from_parts(0, 1);
        let transition = BoundaryTransition::between(
            &turn(1, 1, PhaseKind::Ending, Some(StepKind::Cleanup)),
            &turn(2, 2, PhaseKind::Beginning, Some(StepKind::Untap)),
        );
        let duration = |duration_game, player, created_during| Duration::UntilNextTurn {
            game: duration_game,
            flow,
            player: PlayerId(player),
            created_during: TurnId(created_during),
        };

        assert!(transition.expires_duration(&duration(game, 2, 1), game, flow));
        assert!(!transition.expires_duration(&duration(game, 1, 1), game, flow));
        assert!(!transition.expires_duration(&duration(game, 2, 2), game, flow));
        assert!(!transition.expires_duration(&duration(other_game, 2, 1), game, flow));
    }

    #[test]
    fn next_upkeep_duration_survives_untap_and_expires_at_upkeep() {
        crate::game::mana_next_untap::tests::chosen_mana_skips_one_untap_while_colorless_recovers_with_replay();
        crate::game::mana_next_untap::tests::other_untaps_work_and_repeated_activations_skip_the_same_step();
        crate::game::mana_next_untap::tests::next_untap_restriction_stays_with_the_activating_player();
        let game = GameInstanceId::from_index(0);
        let flow = FlowId::from_parts(0, 1);
        let duration = Duration::UntilNextStep {
            game,
            flow,
            player: PlayerId(2),
            step: StepKind::Upkeep,
            created_during: TurnId(1),
        };
        let into_untap = BoundaryTransition::between(
            &turn(1, 1, PhaseKind::Ending, Some(StepKind::Cleanup)),
            &turn(2, 2, PhaseKind::Beginning, Some(StepKind::Untap)),
        );
        assert!(!into_untap.expires_duration(&duration, game, flow));

        let into_upkeep = BoundaryTransition::between(
            &turn(2, 2, PhaseKind::Beginning, Some(StepKind::Untap)),
            &turn(2, 2, PhaseKind::Beginning, Some(StepKind::Upkeep)),
        );
        assert!(into_upkeep.expires_duration(&duration, game, flow));
        assert_next_untap_duration_expires_at_the_target_controller_untap();
    }

    fn assert_next_untap_duration_expires_at_the_target_controller_untap() {
        let game = GameInstanceId::from_index(0);
        let flow = FlowId::from_parts(0, 1);
        let duration = Duration::UntilNextStep {
            game,
            flow,
            player: PlayerId(2),
            step: StepKind::Untap,
            created_during: TurnId(1),
        };
        let into_untap = BoundaryTransition::between(
            &turn(1, 1, PhaseKind::Ending, Some(StepKind::End)),
            &turn(2, 2, PhaseKind::Beginning, Some(StepKind::Untap)),
        );
        assert!(into_untap.expires_duration(&duration, game, flow));

        let into_other_player_untap = BoundaryTransition::between(
            &turn(1, 1, PhaseKind::Ending, Some(StepKind::End)),
            &turn(2, 1, PhaseKind::Beginning, Some(StepKind::Untap)),
        );
        assert!(!into_other_player_untap.expires_duration(&duration, game, flow));
    }

    fn turn(
        turn: u64,
        active_player: u32,
        phase: PhaseKind,
        step: Option<StepKind>,
    ) -> TurnMachineState {
        TurnMachineState {
            turn: TurnId(turn),
            ordinal: turn,
            started_at: Timestamp(turn),
            player_turn_starts: std::collections::BTreeMap::from([(
                PlayerId(active_player),
                Timestamp(turn),
            )])
            .into(),
            player_upkeep_starts: std::sync::Arc::default(),
            previous_player_upkeep_starts: std::sync::Arc::default(),
            player: crate::state::TurnPlayer::Active(PlayerId(active_player)),
            normal_turn_player: PlayerId(active_player),
            phase,
            step,
            step_ordinal: turn,
            cleanup_iteration: 0,
            past_second_main: false,
            schedule: None,
        }
    }

    fn boundary(
        edge: BoundaryEdge,
        part: ScheduledPart,
        turn: u64,
        active_player: u32,
    ) -> BoundaryOccurrence {
        BoundaryOccurrence {
            edge,
            part,
            turn: TurnId(turn),
            active_player: Some(PlayerId(active_player)),
        }
    }
}
