use vizier_engine::bidding::{BidAction, Position, Turn, position};

#[test]
fn raises_reopen_passing_seats_in_rotated_order() {
    use BidAction::{Offer, Pass};
    let seats = [8, 3, 7];
    let turns = [
        Turn {
            player: 7,
            action: Pass,
        },
        Turn {
            player: 8,
            action: Offer(4),
        },
        Turn {
            player: 3,
            action: Pass,
        },
        Turn {
            player: 7,
            action: Offer(50),
        },
        Turn {
            player: 8,
            action: Pass,
        },
        Turn {
            player: 3,
            action: Pass,
        },
    ];
    assert_eq!(
        position(&seats, 3, Some(0), &turns),
        Some(Position::Won {
            player: 7,
            amount: 50
        })
    );
    assert_eq!(
        position(&seats, 3, Some(0), &turns[..3]),
        Some(Position::Ask {
            player: 7,
            minimum: 5
        })
    );
    assert_eq!(position(&seats, 3, Some(0), &turns[1..]), None);
    assert_eq!(position(&seats, 3, None, &turns), None);
}

#[test]
fn empty_singleton_and_unrepresentable_next_raise() {
    use BidAction::{Leave, Offer, Pass};
    assert_eq!(position(&[], 0, None, &[]), None);
    assert_eq!(
        position(&[0], 0, Some(0), &[]),
        Some(Position::Won {
            player: 0,
            amount: 0
        })
    );
    let top = Turn {
        player: 2,
        action: Offer(i64::MAX),
    };
    let skip = Turn {
        player: 1,
        action: Leave,
    };
    assert_eq!(
        position(&[0, 1, 2], 0, Some(0), &[skip, top]),
        Some(Position::Won {
            player: 2,
            amount: i64::MAX
        })
    );
    for action in [Offer(-1), Pass] {
        assert_eq!(
            position(&[2, 1], 2, None, &[Turn { player: 2, action }]),
            None
        );
    }
    assert_eq!(
        position(
            &[2, 1],
            1,
            Some(3),
            &[Turn {
                player: 2,
                action: Offer(3)
            }]
        ),
        None
    );
}
