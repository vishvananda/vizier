use vizier_rules::ActionKind;

use super::{ProgramDecoder, RulesTextErrorKind};

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn optional_life_gain(&self) -> Result<i64, RulesTextErrorKind> {
        let [player, amount] = self.unique_action(ActionKind::OptionalLifeGain)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "optional life-gain player and amount",
            ));
        };
        self.require_player_parameter(*player)?;
        self.integer(*amount)
    }
}
