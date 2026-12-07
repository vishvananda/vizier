//! Compliance spelling for casting the copy attached to a prepared permanent.

use super::{ComplianceError, Cursor, invalid_at, proto};

pub(super) fn cast_source(
    cursor: &mut Cursor<'_>,
) -> Result<proto::ObjectSourceRef, ComplianceError> {
    let prepared = if cursor.peek_word() == Some("prepared") {
        cursor.expect_word("prepared")?;
        true
    } else {
        false
    };
    let mut source = if cursor.peek_word() == Some("oracle") {
        cursor.oracle_source()?
    } else {
        cursor.object_source()?
    };
    if prepared {
        let Some(proto::object_source_ref::Kind::Object(alias)) = source.kind.as_mut() else {
            return Err(invalid_at(
                cursor.span(),
                "prepared cast needs a permanent alias",
            ));
        };
        alias.push_str("#prepared");
    }
    Ok(source)
}
