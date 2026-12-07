//! Canonical, validated replicate elections shared by checkpoints and recipient roots.
use super::{WireError, WireErrorKind};
use std::collections::BTreeMap;
use vizier_content_magic::AbilityDefId;
use vizier_protocol::vizier::mtg::v2::ReplicateElection;

pub(super) fn encode_elections(elections: &BTreeMap<AbilityDefId, u32>) -> Vec<ReplicateElection> {
    elections
        .iter()
        .map(|(ability, count)| ReplicateElection {
            ability: ability.index(),
            count: *count,
        })
        .collect()
}

pub(super) fn decode_elections(
    elections: Vec<ReplicateElection>,
) -> Result<BTreeMap<AbilityDefId, u32>, WireError> {
    if elections.len() > 32 {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "replicate.instances",
        ));
    }
    let mut result = BTreeMap::new();
    for election in elections {
        if election.count == 0 || election.count > u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
            return Err(WireError::new(
                WireErrorKind::InvalidDomain,
                "replicate.count",
            ));
        }
        if result
            .insert(AbilityDefId::from_index(election.ability), election.count)
            .is_some()
        {
            return Err(WireError::new(
                WireErrorKind::DuplicateKey,
                "replicate.instance",
            ));
        }
    }
    Ok(result)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn elections_roundtrip_and_refuse_ambiguous_counts() {
        let payments = BTreeMap::from([
            (AbilityDefId::from_index(2), 3),
            (AbilityDefId::from_index(5), 1),
        ]);
        assert_eq!(
            decode_elections(encode_elections(&payments)).unwrap(),
            payments
        );
        assert!(
            decode_elections(vec![ReplicateElection {
                ability: 2,
                count: 0
            }])
            .is_err()
        );
        assert!(
            decode_elections(vec![
                ReplicateElection {
                    ability: 2,
                    count: 1
                };
                2
            ])
            .is_err()
        );
    }
}
