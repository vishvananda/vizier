//! Resolve a prepared-copy cast to the engine's linked exile object.

use super::{ComplianceError, Driver, MagicEngine, ObjectId};

impl Driver {
    pub(super) fn prepared_cast_source(
        &self,
        engine: &MagicEngine,
        alias: &str,
    ) -> Result<Option<(ObjectId, bool)>, ComplianceError> {
        let (alias, prepared) = match alias.strip_suffix("#prepared") {
            Some(alias) => (alias, true),
            None => (alias, false),
        };
        let (alias, back) = match alias.strip_suffix("#back") {
            Some(alias) => (alias, true),
            None => (alias, false),
        };
        let source = self.object(engine, alias)?;
        let object = if prepared {
            let Some(copy) = engine.prepared_spell_copy(source) else {
                return Ok(None);
            };
            copy
        } else {
            source
        };
        Ok(Some((object, back)))
    }
}
