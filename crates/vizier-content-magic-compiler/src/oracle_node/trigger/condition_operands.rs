use super::{SourceTapCondition, ir};
/// A count of battlefield permanents explicitly excludes the source.
/// Whether the source is tapped or untapped.
pub(super) fn source_tap(condition: &ir::Condition) -> Option<SourceTapCondition> {
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter,
    } = condition
    else {
        return None;
    };
    if matches!(filter, ir::ObjectFilter::Tapped) {
        Some(SourceTapCondition::Tapped)
    } else if let ir::ObjectFilter::Not(inner) = filter
        && matches!(inner.as_ref(), ir::ObjectFilter::Tapped)
    {
        Some(SourceTapCondition::Untapped)
    } else {
        None
    }
}
