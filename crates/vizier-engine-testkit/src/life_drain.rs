//! Life-drain contract, independent of a game's player or replacement model.
use vizier_engine::life_drain::{LifeDrainError, LifeDrainHooks, drain_life};

#[derive(Default)]
struct Hooks {
    losses: Vec<i64>,
    events: Vec<(u8, i64)>,
}

impl LifeDrainHooks for Hooks {
    type Player = u8;
    type Error = ();

    fn lose_life(&mut self, player: &u8, amount: i64) -> Result<i64, ()> {
        let actual = self
            .losses
            .get(usize::from(*player))
            .copied()
            .unwrap_or(amount);
        self.events.push((*player, -actual));
        Ok(actual)
    }

    fn gain_life(&mut self, player: &u8, amount: i64) -> Result<(), ()> {
        self.events.push((*player, amount));
        Ok(())
    }
}

fn drain_gains_actual_total_once_after_all_losses() {
    let mut hooks = Hooks {
        losses: vec![0, 1, 0, 2],
        ..Hooks::default()
    };
    assert_eq!(drain_life(&mut hooks, [1, 2, 3], &0, 1), Ok(3));
    assert_eq!(hooks.events, [(1, -1), (2, 0), (3, -2), (0, 3)]);
    hooks.events.clear();
    assert_eq!(drain_life(&mut hooks, [2], &0, 1), Ok(0));
    assert_eq!(hooks.events, [(2, 0)]);
    hooks.events.clear();
    assert_eq!(drain_life(&mut hooks, [], &0, 1), Ok(0));
    assert!(hooks.events.is_empty());
}

fn drain_refuses_negative_and_overflowing_loss() {
    let mut hooks = Hooks::default();
    assert_eq!(
        drain_life(&mut hooks, [1], &0, -1),
        Err(LifeDrainError::InvalidAmount)
    );
    assert!(hooks.events.is_empty());
    assert_eq!(
        drain_life(&mut hooks, [1, 2], &0, i64::MAX),
        Err(LifeDrainError::Overflow)
    );
    assert!(!hooks.events.iter().any(|(player, _)| *player == 0));
    hooks.losses = vec![0, -1];
    assert_eq!(
        drain_life(&mut hooks, [1], &0, 1),
        Err(LifeDrainError::InvalidAmount)
    );
}

/// Check loss aggregation, event ordering, zero results and checked arithmetic.
///
/// # Panics
/// Panics if the shared drain contract is violated.
pub fn check_life_drain_contract() {
    drain_gains_actual_total_once_after_all_losses();
    drain_refuses_negative_and_overflowing_loss();
}
