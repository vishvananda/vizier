//! Participating opponents of a single player (rules 102.2–3 and 800.4).
use vizier_core::PlayerId;

/// Team memberships partition the assigned players. Find one team once
/// instead of scanning the topology separately for each pair of players.
pub(super) fn count<'a>(
    player: PlayerId,
    ring: &[PlayerId],
    mut teams: impl Iterator<Item = &'a [PlayerId]>,
    mut participating: impl FnMut(PlayerId) -> bool,
) -> Option<i64> {
    let own = teams
        .find(|members| members.contains(&player))
        .unwrap_or(std::slice::from_ref(&player));
    let mut playing =
        |players: &[PlayerId]| players.iter().filter(|&&id| participating(id)).count();
    i64::try_from(playing(ring).checked_sub(playing(own))?).ok()
}

#[test]
fn opponent_count_excludes_self_teammates_and_departed_players() {
    let players = [1, 2, 3, 4, 5].map(PlayerId);
    let teams = [&players[0..2], &players[2..4]];
    for player in players {
        for departed in 0..=5 {
            let participating = |id| id != PlayerId(departed);
            let expected = players
                .iter()
                .filter(|&&other| {
                    participating(other)
                        && other != player
                        && !teams
                            .iter()
                            .any(|team| team.contains(&player) && team.contains(&other))
                })
                .count();
            assert_eq!(
                count(player, &players, teams.into_iter(), participating),
                i64::try_from(expected).ok()
            );
        }
    }
    assert_eq!(
        count(players[0], &players[..2], teams.into_iter(), |_| true),
        Some(0)
    );
    assert_eq!(
        count(players[0], &players[..2], std::iter::empty(), |_| true),
        Some(1)
    );
}

#[test]
fn opponent_count_scans_the_ring_and_one_team() {
    for size in [50, 200, 800] {
        let players = (1..=size).map(PlayerId).collect::<Vec<_>>();
        let mut members = 0;
        let mut visits = 0;
        let teams = players
            .as_chunks::<2>()
            .0
            .iter()
            .map(<[_; 2]>::as_slice)
            .inspect(|team| members += team.len());
        let opponents = count(PlayerId(size), &players, teams, |_| {
            visits += 1;
            true
        });
        assert_eq!(opponents, Some(i64::from(size) - 2));
        assert_eq!(members, players.len());
        assert_eq!(visits, players.len() + 2);
    }
}
