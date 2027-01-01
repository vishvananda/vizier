//! Public ascending bids, with the result derived from ordered answers.
//! The game supplies the seats, opening terms and consequences.
use crate::voting::starting_with;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BidAction {
    Offer(i64),
    Pass,
    Leave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Turn<P> {
    pub player: P,
    pub action: BidAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position<P> {
    Ask { player: P, minimum: i64 },
    Won { player: P, amount: i64 },
}

/// Replay a public bidding history. Passing does not exclude a later raise.
/// The standing bidder is never asked to beat their own bid. Seats that
/// departed before the instruction are absent from the starting ring.
/// Invalid transcripts and empty elections have no position.
///
/// Work is linear in the answers apart from one ring traversal per departure
/// and the initial distinct-seat check.
#[must_use]
pub fn position<P: Copy + Eq>(
    ring: &[P],
    opener: P,
    opening: Option<i64>,
    turns: &[Turn<P>],
) -> Option<Position<P>> {
    let mut order = starting_with(ring, &opener).ok()?;
    if opening.is_some_and(|value| value < 0) {
        return None;
    }
    let mut high = opening.map(|amount| (opener, amount));
    let mut offers: Vec<_> = high.into_iter().collect();
    let mut next = usize::from(opening.is_some()) % order.len();
    for turn in turns {
        let bidder = order[next];
        if high.is_some_and(|(leader, value)| leader == bidder || value == i64::MAX) {
            return None;
        }
        match turn.action {
            BidAction::Leave => {
                if turn.player == opener {
                    return None;
                }
                let index = order.iter().position(|p| *p == turn.player)?;
                order.remove(index);
                if index < next {
                    next -= 1;
                }
                next %= order.len();
                if high.is_some_and(|(leader, _)| leader == turn.player) {
                    while offers
                        .last()
                        .is_some_and(|(player, _)| !order.contains(player))
                    {
                        offers.pop();
                    }
                    high = offers.last().copied();
                    let (leader, _) = high?;
                    next = (order.iter().position(|p| *p == leader)? + 1) % order.len();
                }
                continue;
            }
            BidAction::Offer(amount) => {
                if turn.player != bidder || amount < 0 || high.is_some_and(|(_, n)| amount <= n) {
                    return None;
                }
                offers.push((bidder, amount));
                high = Some((bidder, amount));
            }
            BidAction::Pass => {
                if turn.player != bidder || high.is_none() {
                    return None;
                }
            }
        }
        next = (next + 1) % order.len();
    }
    let player = order[next];
    match high {
        Some((leader, amount)) if leader == player || amount == i64::MAX => Some(Position::Won {
            player: leader,
            amount,
        }),
        Some((_, amount)) => Some(Position::Ask {
            player,
            minimum: amount + 1,
        }),
        None => Some(Position::Ask { player, minimum: 0 }),
    }
}
