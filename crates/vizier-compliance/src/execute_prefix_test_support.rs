//! Native prefixes retain the next scripted choice while stopping at its boundary.
//! The focused fixtures using this helper have no automatic payment choices.
use super::{ActionStatus, Driver};
use crate::{BuiltFixture, ComplianceError};
use vizier_protocol::vizier::test::compliance::v1 as proto;

pub(crate) fn native_prefix(
    mut fixture: BuiltFixture,
    input: &proto::ComplianceInput,
    count: usize,
) -> Result<BuiltFixture, ComplianceError> {
    let lineages =
        fixture
            .objects
            .iter()
            .map(|(alias, id)| {
                let object =
                    fixture.engine.state().objects().get(*id).ok_or_else(|| {
                        ComplianceError::fault("prefix fixture object disappeared")
                    })?;
                Ok((alias.clone(), object.provenance.lineage))
            })
            .collect::<Result<_, ComplianceError>>()?;
    let mut driver = Driver::new(fixture.players.clone(), lineages);
    for (index, action) in input.actions.iter().take(count).enumerate() {
        let next = input
            .actions
            .iter()
            .skip(index + 1)
            .find(|next| !matches!(next.kind, Some(proto::action::Kind::Runner(_))))
            .and_then(|next| next.kind.as_ref());
        let status = driver.execute(&mut fixture.engine, action, next)?;
        assert!(
            matches!(status, ActionStatus::Committed | ActionStatus::Suspended),
            "prefix action {index} was rejected"
        );
        assert!(
            fixture.engine.pending_payment().is_none(),
            "prefix helper requires explicit payment fixtures"
        );
    }
    Ok(fixture)
}
