fn decode_match_id(value: core::MatchId) -> Result<MatchId, WireError> {
    value
        .value
        .try_into()
        .map(MatchId)
        .map_err(|_| WireError::new(super::WireErrorKind::InvalidId, "match_id"))
}
