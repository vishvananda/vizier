use super::RulesQuery;
use vizier_core::ObjectId;

impl RulesQuery<'_> {
    pub(in crate::game) fn object_is_commander(&self, object: ObjectId) -> bool {
        self.object(object)
            .is_some_and(|state| crate::state::commander::is_commander(self.state, state))
    }
}
