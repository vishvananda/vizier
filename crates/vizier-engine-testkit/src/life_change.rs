//! Contract for prohibited gains, ordinary losses and checked ordered totals.
use vizier_engine::life_change::{LifeChangeError, LifeChangeHooks, change};

struct Hooks(bool);
impl LifeChangeHooks for Hooks {
    type Player = u8;
    type Error = ();
    fn gain_allowed(&self, player: &u8) -> Result<bool, ()> {
        if *player == 9 {
            return Err(());
        }
        Ok(self.0)
    }
}

pub(crate) fn prohibited_gains_do_not_change_totals_or_consult_overflow() {
    for player in [1, 2, 3] {
        assert_eq!(change(&Hooks(false), &player, 20, 3), Ok(None));
        assert_eq!(change(&Hooks(false), &player, i64::MAX, 1), Ok(None));
        assert_eq!(change(&Hooks(false), &player, 20, -3), Ok(Some(17)));
    }
    assert_eq!(change(&Hooks(false), &9, 20, -3), Ok(Some(17)));
    assert_eq!(change(&Hooks(false), &9, 20, 0), Ok(None));
    assert_eq!(
        change(&Hooks(false), &9, 20, 1),
        Err(LifeChangeError::Hook(()))
    );
    assert_eq!(
        change(&Hooks(true), &1, i64::MAX, 1),
        Err(LifeChangeError::Overflow)
    );
    assert_eq!(
        change(&Hooks(false), &1, i64::MIN, -1),
        Err(LifeChangeError::Overflow)
    );
    let loss = change(&Hooks(false), &1, 20, -4).unwrap().unwrap();
    assert_eq!(change(&Hooks(false), &1, loss, 4), Ok(None));
    assert_eq!(change(&Hooks(true), &1, loss, 4), Ok(Some(20)));
}
