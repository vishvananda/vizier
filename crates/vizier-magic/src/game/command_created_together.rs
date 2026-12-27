//! Permanents that one instruction creates enter at the same time (rule
//! 603.6a), so each of them sees all of them enter. Their creations are
//! separate events in a row; the triggers are observed after the last one.

use vizier_core::{EventSeq, ObjectId};

use crate::game::EngineFault;
use crate::game::triggers::ObservedTrigger;
use crate::state::{CharacteristicRules, MagicEventKind, MagicState, ObjectRole};

#[derive(Default)]
pub(in crate::game) struct Creations {
    held: Vec<(ObjectId, EventSeq)>,
    /// Whether the next event of the transaction creates a permanent too.
    pub(super) another_follows: bool,
}

pub(super) fn follows(next: Option<&MagicEventKind>) -> bool {
    matches!(next, Some(MagicEventKind::ObjectCreated { object, .. })
        if matches!(object.role, ObjectRole::Permanent(_)))
}

impl Creations {
    /// Observe the object of one creation, or keep it until the last creation
    /// of its group. The work is linear in the number of created objects.
    pub(super) fn observe(
        &mut self,
        state: &MagicState,
        pack: &crate::CardPack,
        rules: &CharacteristicRules,
        created: (ObjectId, EventSeq),
        output: &mut Vec<ObservedTrigger>,
    ) -> Result<Vec<MagicEventKind>, EngineFault> {
        self.held.push(created);
        if self.another_follows {
            return Ok(Vec::new());
        }
        let created = std::mem::take(&mut self.held);
        crate::game::triggers::collect_created_triggers(state, pack, rules, &created, output)
    }
}
