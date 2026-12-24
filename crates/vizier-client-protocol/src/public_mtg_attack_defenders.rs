#![forbid(clippy::wildcard_enum_match_arm)]
use super::helpers::{bounded, invalid, known_handle, player, required, view_handle};
use super::{BTreeSet, FrameError, FrameErrorKind, core, mtg};

pub(super) fn validate(value: &mtg::AttackDefender) -> Result<(), FrameError> {
    match required(value.kind.as_ref(), "attack.defender.kind")? {
        mtg::attack_defender::Kind::Player(value) => {
            player(Some(value), "attack.defender.player").map(drop)
        }
        mtg::attack_defender::Kind::Planeswalker(value) => {
            view_handle(Some(value), "attack.defender.planeswalker").map(drop)
        }
        mtg::attack_defender::Kind::Battle(value) => {
            view_handle(Some(value), "attack.defender.battle").map(drop)
        }
    }
}

pub(super) fn choices(
    values: &[mtg::AttackerDefender],
    attackers: &[core::ViewHandle],
) -> Result<(), FrameError> {
    bounded(values.len(), "attack.defenders")?;
    let mut seen = BTreeSet::new();
    for value in values {
        let attacker = view_handle(value.attacker.as_ref(), "attack.defender.attacker")?;
        if !attackers.iter().any(|handle| handle.value == attacker) || !seen.insert(attacker) {
            return invalid(FrameErrorKind::InvalidReference, "attack.defender.attacker");
        }
        validate(required(value.defender.as_ref(), "attack.defender")?)?;
    }
    Ok(())
}

pub(super) fn known(
    value: &mtg::AttackDefender,
    defined: &BTreeSet<u64>,
) -> Result<(), FrameError> {
    validate(value)?;
    match required(value.kind.as_ref(), "attack.defender.kind")? {
        mtg::attack_defender::Kind::Player(_) => Ok(()),
        mtg::attack_defender::Kind::Planeswalker(value) => {
            known_handle(Some(value), defined, "attack.defender.planeswalker")
        }
        mtg::attack_defender::Kind::Battle(value) => {
            known_handle(Some(value), defined, "attack.defender.battle")
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn overrides_require_declared_unique_attackers_and_known_defenders() {
        let attacker = core::ViewHandle { value: 1 };
        let target = mtg::AttackDefender {
            kind: Some(mtg::attack_defender::Kind::Planeswalker(core::ViewHandle {
                value: 2,
            })),
        };
        let row = mtg::AttackerDefender {
            attacker: Some(attacker),
            defender: Some(target),
        };
        assert!(choices(std::slice::from_ref(&row), &[attacker]).is_ok());
        assert!(choices(&[row, row], &[attacker]).is_err());
        assert!(choices(&[row], &[]).is_err());
        assert!(known(&target, &BTreeSet::from([1])).is_err());
        assert!(known(&target, &BTreeSet::from([1, 2])).is_ok());
        assert!(validate(&mtg::AttackDefender { kind: None }).is_err());
    }
}
