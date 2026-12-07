use std::collections::BTreeSet;

use vizier_content_magic::BasicLandType;
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;

pub(super) fn operands(values: &[proto::Value]) -> Result<Vec<BasicLandType>, ComplianceError> {
    let count = values.len();
    let values = values
        .iter()
        .map(operand)
        .collect::<Result<BTreeSet<_>, _>>()?;
    if values.len() != count {
        return Err(ComplianceError::invalid(
            "local destroy basic land types must be unique",
        ));
    }
    Ok(values.into_iter().collect())
}

pub(super) fn operand(value: &proto::Value) -> Result<BasicLandType, ComplianceError> {
    let Some(proto::value::Kind::Subtype(value)) = value.kind.as_ref() else {
        return Err(ComplianceError::invalid(
            "local basic land operand must be a subtype",
        ));
    };
    match value.as_str() {
        "plains" => Ok(BasicLandType::Plains),
        "island" => Ok(BasicLandType::Island),
        "swamp" => Ok(BasicLandType::Swamp),
        "mountain" => Ok(BasicLandType::Mountain),
        "forest" => Ok(BasicLandType::Forest),
        _ => Err(ComplianceError::unsupported(
            "local subtype is outside the implemented basic land vocabulary",
        )),
    }
}
