use super::RulesQuery;
use crate::game::EngineFault;

pub(super) fn creatures_died_this_turn(engine: &RulesQuery<'_>) -> Result<i64, EngineFault> {
    i64::try_from(crate::game::turn_history::deaths_this_turn(*engine).count())
        .map_err(|_| EngineFault::ProgramEvaluation)
}

/// CR 700.4. Each death has one departing permanent. Its graveyard
/// incarnations may have left again, or ceased to exist in the case of tokens.
pub(super) fn filtered(
    query: RulesQuery<'_>,
    player: vizier_core::PlayerId,
    filter: vizier_rules::CreatureDeathFilter,
) -> Option<i64> {
    query.player(player)?;
    count_matching(
        crate::game::turn_history::deaths_this_turn(query),
        player,
        filter,
        |reference| {
            let crate::state::ObjectReference::LastKnown(id) = reference else {
                return None;
            };
            let before = query.last_known(*id)?;
            Some((
                before.characteristics.controller?,
                before.effective_owner,
                before.object.is_token(),
            ))
        },
    )
}

fn count_matching<T>(
    deaths: impl Iterator<Item = T>,
    player: vizier_core::PlayerId,
    filter: vizier_rules::CreatureDeathFilter,
    mut snapshot: impl FnMut(T) -> Option<(vizier_core::PlayerId, vizier_core::PlayerId, bool)>,
) -> Option<i64> {
    use vizier_rules::CreatureDeathFilter as Filter;
    let mut count = 0i64;
    for death in deaths {
        let (controller, owner, token) = snapshot(death)?;
        let matches = match filter {
            Filter::Controlled => controller == player,
            Filter::Owned => owner == player,
            Filter::Nontoken => !token,
            Filter::ControlledNontoken => !token && controller == player,
            Filter::OwnedNontoken => !token && owner == player,
        };
        count = count.checked_add(i64::from(matches))?;
    }
    Some(count)
}

#[test]
fn filtered_deaths_read_each_snapshot_once_and_reject_missing_state() {
    use vizier_core::PlayerId;
    use vizier_rules::CreatureDeathFilter::*;
    let (p, other) = (PlayerId(1), PlayerId(2));
    for n in [50, 200, 800] {
        for (filter, expected) in [
            (Controlled, n / 2),
            (Owned, n / 2),
            (Nontoken, n / 2),
            (ControlledNontoken, n / 2),
            (OwnedNontoken, 0),
        ] {
            let mut reads = 0;
            let result = count_matching(0..n, p, filter, |i| {
                reads += 1;
                Some(if i % 2 == 0 {
                    (p, other, false)
                } else {
                    (other, p, true)
                })
            });
            assert_eq!(reads, n);
            assert_eq!(result, Some(expected));
        }
    }
    assert_eq!(
        count_matching([Some((p, p, false)), None].into_iter(), p, Owned, |it| it),
        None
    );
}
