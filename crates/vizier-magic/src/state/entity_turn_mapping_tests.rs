use super::*;
use crate::state::{PhaseKind, StepKind, TurnPlayer, TurnSkip};
use vizier_core::PlayerId;

struct Bindings {
    offset: i64,
    fail: Option<u64>,
    collapse: bool,
}
impl Bindings {
    fn map(&self, value: u64) -> Result<u64, u64> {
        if self.fail == Some(value) {
            Err(value)
        } else {
            Ok(value.checked_add_signed(self.offset).unwrap())
        }
    }
}
impl TurnMapper<u64, u64, u64> for Bindings {
    type Turn = u64;
    type Timestamp = u64;
    type Reference = u64;
    type Error = u64;
    fn turn(&mut self, value: &u64) -> Result<u64, u64> {
        if self.collapse {
            Ok(1)
        } else {
            self.map(*value)
        }
    }
    fn timestamp(&mut self, value: &u64) -> Result<u64, u64> {
        self.map(*value)
    }
    fn reference(&mut self, value: &u64) -> Result<u64, u64> {
        self.map(*value)
    }
}

fn fixture() -> TurnMachineState<u64, u64, u64> {
    TurnMachineState {
        turn: 1,
        ordinal: 72,
        started_at: 2,
        player_turn_starts: std::collections::BTreeMap::from([(PlayerId(1), 2), (PlayerId(2), 1)])
            .into(),
        player_upkeep_starts: std::collections::BTreeMap::from([
            (PlayerId(1), 2),
            (PlayerId(2), 1),
        ])
        .into(),
        previous_player_upkeep_starts: std::collections::BTreeMap::from([(PlayerId(1), 1)]).into(),
        player: TurnPlayer::Departed(PlayerId(1)),
        normal_turn_player: PlayerId(2),
        phase: PhaseKind::Ending,
        step: Some(StepKind::Cleanup),
        step_ordinal: 9,
        cleanup_iteration: 2,
        schedule: Some(Box::new(crate::state::TurnScheduleExtras {
            upcoming_turns: [
                TurnGrant {
                    player: PlayerId(2),
                    source: Some(3),
                    created_at: 4,
                },
                TurnGrant {
                    player: PlayerId(1),
                    source: None,
                    created_at: 5,
                },
            ]
            .into(),
            skipped: [
                ScheduledPart::Turn(8),
                ScheduledPart::Turn(9),
                ScheduledPart::Phase(PhaseKind::Combat),
                ScheduledPart::Step(StepKind::Upkeep),
            ]
            .into(),
            extra_phases: [PhaseGrant {
                upkeep_only: false,
                phase: PhaseKind::Combat,
                source: 6,
                created_at: 7,
            }]
            .into(),
            resume_phase: Some(PhaseKind::PostcombatMain),
            pending_skips: [(
                TurnSkip {
                    player: PlayerId(2),
                    part: vizier_rules::TurnSkipPart::DrawStep,
                },
                2,
            )]
            .into(),
            phase_upkeep_only: true,
            controls: vec![crate::state::PlayerControl {
                controller: PlayerId(1),
                controlled: PlayerId(2),
                span: crate::state::ControlSpan::NextTurn,
                source: 8,
                active: true,
            }],
            turns_after_next: Vec::new(),
            past_second_main: true,
        })),
    }
}

#[test]
fn turn_mapping_preserves_schedule_order_departure_and_history() {
    let source = fixture();
    let mapped = source
        .try_map_references(&mut Bindings {
            offset: 100,
            fail: None,
            collapse: false,
        })
        .unwrap();
    let mapped_schedule = mapped.schedule().expect("schedule");
    let source_schedule = source.schedule().expect("schedule");
    assert_eq!(mapped_schedule.upcoming_turns[0].source, Some(103));
    assert_eq!(mapped.resume_phase(), source.resume_phase());
    assert_eq!(mapped_schedule.pending_skips, source_schedule.pending_skips);
    assert_eq!(mapped.player_turn_starts[&PlayerId(2)], 101);
    assert_eq!(mapped.player_upkeep_starts[&PlayerId(1)], 102);
    assert_eq!(mapped.previous_player_upkeep_starts[&PlayerId(1)], 101);
    assert_eq!(mapped_schedule.upcoming_turns[1].source, None);
    assert_eq!(mapped.player, TurnPlayer::Departed(PlayerId(1)));
    assert_eq!(mapped.normal_turn_player, PlayerId(2));
    assert_eq!(mapped.cleanup_iteration, 2);
    assert_eq!(
        mapped
            .try_map_references(&mut Bindings {
                offset: -100,
                fail: None,
                collapse: false
            })
            .unwrap(),
        source
    );
    for id in 1..=9 {
        assert_eq!(
            source.try_map_references(&mut Bindings {
                offset: 0,
                fail: Some(id),
                collapse: false
            }),
            Err(TurnMapError::Binding(id))
        );
    }
    assert_eq!(
        source.try_map_references(&mut Bindings {
            offset: 0,
            fail: None,
            collapse: true
        }),
        Err(TurnMapError::CollapsedSkippedParts)
    );
    assert_eq!(source, fixture());
}
