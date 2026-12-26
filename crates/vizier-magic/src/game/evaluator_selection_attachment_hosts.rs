//! The objects that can take every attachment of a set, for a choice of the
//! host (rule 608.2d).
//!
//! Work: one legality read for each pair of a host and an attachment; both
//! sets are bounded.
use vizier_rules::{Register, SelectorKind};

use super::{
    EvaluationError, RegisterFile, RuntimeQueries, RuntimeValue, bounded, object_set_value,
};

pub(super) fn select(
    queries: &dyn RuntimeQueries,
    hosts: Register,
    attachments: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let selector = SelectorKind::ObjectsInSetAbleToHost;
    let hosts = object_set_value(registers, hosts.index)?;
    let attachments = object_set_value(registers, attachments.index)?;
    let mut able = Vec::new();
    if !attachments.is_empty() {
        for host in hosts {
            let mut all = true;
            for attachment in attachments {
                all &= queries
                    .object_can_host(host, attachment)
                    .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
            }
            if all {
                able.push(host.clone());
            }
        }
    }
    Ok(RuntimeValue::ObjectSet(bounded(able, maximum)?))
}
