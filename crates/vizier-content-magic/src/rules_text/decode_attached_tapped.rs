use super::{ProgramDecoder, RulesTextErrorKind};
use vizier_rules::ActionKind;

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn has_attached_object_tap_action(&self) -> bool {
        self.program.operations.iter().any(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: ActionKind::AttachmentTapState,
                    ..
                }
            )
        })
    }

    pub(in crate::rules_text) fn attached_object_tapped(&self) -> Result<bool, RulesTextErrorKind> {
        let [tapped] = self.action(ActionKind::AttachmentTapState)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "attached-object tapped state",
            ));
        };
        self.boolean(*tapped)
    }
}
