use super::*;
use crate::state::{AttackOrigin, BlockOrigin, CombatStage, DamageAssignmentPhase, DamageStepKind};
use vizier_core::PlayerId;

type Combat = CombatState<u64, u64, u64, u64, u64>;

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
impl CombatMapper<u64, u64, u64, u64, u64> for Bindings {
    type Combat = u64;
    type Object = u64;
    type Reference = u64;
    type Event = u64;
    type Band = u64;
    type Error = u64;
    fn combat(&mut self, value: &u64) -> Result<u64, u64> {
        self.map(*value)
    }
    fn object(&mut self, value: &u64) -> Result<u64, u64> {
        self.map(*value)
    }
    fn reference(&mut self, value: &u64) -> Result<u64, u64> {
        if self.collapse {
            Ok(0)
        } else {
            self.map(*value)
        }
    }
    fn event(&mut self, value: &u64) -> Result<u64, u64> {
        self.map(*value)
    }
    fn band(&mut self, value: &u64) -> Result<u64, u64> {
        self.map(*value)
    }
}

fn fixture() -> Combat {
    CombatState {
        id: 1,
        phase_owner: PlayerId(1),
        attacking_players: vec![PlayerId(1)],
        defending_players: vec![PlayerId(2)],
        declared_defenders: std::collections::BTreeSet::new(),
        player_attacks: std::collections::BTreeSet::from([(PlayerId(1), PlayerId(2))]),
        had_attackers: true,
        stage: CombatStage::Damage,
        attackers: vec![AttackerAssignment {
            attacker: 2,
            controller: PlayerId(1),
            origin: AttackOrigin::EffectMadeAttacking,
            declared_defender: DefenderRef::Planeswalker(3),
            current_defender: Some(DefenderRef::Battle(4)),
            defending_player: PlayerId(2),
            declared_at: 5,
            block_status: BlockStatus::BecameBlocked { event: 6 },
            band: Some(7),
            blockers_seen: [8, 9].into(),
        }],
        blockers: vec![BlockerAssignment {
            blocker: 10,
            controller: PlayerId(2),
            attackers: vec![2],
            origin: BlockOrigin::PutBlocking,
            declared_at: 11,
        }],
        damage_step: Some(Box::new(DamageStepState {
            kind: DamageStepKind::Regular,
            assignment_phase: DamageAssignmentPhase::default(),
            first_step_occurred: true,
            first_step_non_strikers: vec![10],
            assignments: vec![CombatDamageAssignment {
                source: 2,
                recipients: vec![
                    DamageDivision {
                        recipient: CombatDamageRecipient::Object(8),
                        amount: 2.into(),
                    },
                    DamageDivision {
                        recipient: CombatDamageRecipient::Defender(DefenderRef::Player(PlayerId(
                            2,
                        ))),
                        amount: 1.into(),
                    },
                    DamageDivision {
                        recipient: CombatDamageRecipient::Defender(DefenderRef::Planeswalker(3)),
                        amount: 3.into(),
                    },
                    DamageDivision {
                        recipient: CombatDamageRecipient::Defender(DefenderRef::Battle(4)),
                        amount: 4.into(),
                    },
                ],
            }],
        })),
    }
}

#[test]
fn combat_mapping_preserves_history_order_and_all_identity_roles() {
    let source = fixture();
    let mapped = source
        .try_map_references(&mut Bindings {
            offset: 100,
            fail: None,
            collapse: false,
        })
        .unwrap();
    assert_eq!(mapped.id, 101);
    assert_eq!(mapped.attackers[0].blockers_seen, [108, 109].into());
    assert_eq!(
        mapped.damage_step.as_ref().unwrap().first_step_non_strikers,
        [110]
    );
    assert_eq!(
        mapped.attackers[0].block_status,
        BlockStatus::BecameBlocked { event: 106 }
    );
    let restored = mapped
        .try_map_references(&mut Bindings {
            offset: -100,
            fail: None,
            collapse: false,
        })
        .unwrap();
    assert_eq!(restored, source);
    // Each distinct ID must be visited and every binding failure propagated.
    for id in 1..=11 {
        assert_eq!(
            source.try_map_references(&mut Bindings {
                offset: 0,
                fail: Some(id),
                collapse: false
            }),
            Err(CombatMapError::Binding(id))
        );
        assert_eq!(source, fixture());
    }
    assert_eq!(
        source.try_map_references(&mut Bindings {
            offset: 0,
            fail: None,
            collapse: true
        }),
        Err(CombatMapError::CollapsedBlockerHistory)
    );
}

#[test]
fn combat_mapping_preserves_absent_history_and_player_defenders() {
    let mut source = fixture();
    source.damage_step = None;
    source.attackers[0].current_defender = None;
    source.attackers[0].declared_defender = DefenderRef::Player(PlayerId(2));
    source.attackers[0].band = None;
    source.attackers[0].block_status = BlockStatus::Unblocked;
    source.attackers[0].blockers_seen.clear();
    assert_eq!(
        source
            .try_map_references(&mut Bindings {
                offset: 0,
                fail: None,
                collapse: false
            })
            .unwrap(),
        source
    );
}
