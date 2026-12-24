fn party_size(members: impl IntoIterator<Item = u8>) -> u32 {
    super::maximum(members.into_iter().map(Some)).unwrap()
}

#[test]
fn maximum_scans_each_candidate_at_most_once_and_stops_at_four() {
    for n in [50, 200, 800] {
        for (mask, expected, work) in [(1, Some(1), n), (15, Some(4), 4)] {
            let mut visits = 0;
            let members = std::iter::repeat_n(Some(mask), n).inspect(|_| visits += 1);
            assert_eq!(super::maximum(members), expected);
            assert_eq!(visits, work);
        }
    }
    assert_eq!(super::maximum([Some(1), None].into_iter()), None);
}

pub(crate) fn maximum_party_assigns_distinct_creatures_and_reassigns_overlaps() {
    assert_eq!(party_size([]), 0);
    assert_eq!(party_size([0]), 0);
    assert_eq!(party_size([15]), 1);
    assert_eq!(party_size([1, 1, 1, 1]), 1);
    assert_eq!(party_size([3, 1]), 2);
    assert_eq!(party_size([15, 1, 2, 4]), 4);
    assert_eq!(party_size([1, 2, 4, 15]), 4);
    assert_eq!(party_size([3, 3, 3, 3]), 2);
    assert_eq!(party_size([15, 15, 15]), 3);
    assert_eq!(party_size([15; 100]), 4);
}

pub(crate) fn maximum_party_agrees_with_exhaustive_distinct_assignments() {
    fn exhaustive(members: &[u8], assigned: u8) -> u32 {
        let Some((&first, rest)) = members.split_first() else {
            return assigned.count_ones();
        };
        let mut best = exhaustive(rest, assigned);
        for bit in [1, 2, 4, 8] {
            if first & bit != 0 && assigned & bit == 0 {
                best = best.max(exhaustive(rest, assigned | bit));
            }
        }
        best
    }
    for masks in 0_u16..4096 {
        let members = [
            (masks & 15) as u8,
            ((masks >> 4) & 15) as u8,
            ((masks >> 8) & 15) as u8,
        ];
        assert_eq!(party_size(members), exhaustive(&members, 0), "{members:?}");
    }
}
