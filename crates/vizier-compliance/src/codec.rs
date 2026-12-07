use vizier_protocol::serialize_proto_json;
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;

const INPUT_MESSAGE: &str = "vizier.test.compliance.v1.ComplianceInput";
pub const COMPLIANCE_SCHEMA_VERSION: u32 = 1;

/// Encodes a fully elaborated typed input for the diagnostic `expand` command.
///
/// Adapter execution never uses this JSON codec. Successful execution emits
/// observation facts directly from the in-memory state.
///
/// # Errors
///
/// Returns an engine-fault error if the generated type and descriptor differ.
pub fn serialize_input(input: &proto::ComplianceInput) -> Result<String, ComplianceError> {
    serialize_proto_json(INPUT_MESSAGE, input)
        .map_err(|error| ComplianceError::fault(format!("serialize compliance input: {error}")))
}
