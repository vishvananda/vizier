use super::{decode::ProgramDecoder, token::RulesTextErrorKind};
use crate::ability_contract::marked_land::Contract;
use crate::{AbilityDefinition, BasicLandType, CounterKind, DefinitionCatalog};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("counter-marked land contract")
}

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn marked_land(
        &self,
        catalog: &DefinitionCatalog,
        ability: &AbilityDefinition,
    ) -> Result<(CounterKind, BasicLandType), RulesTextErrorKind> {
        Contract(self.program)
            .marked_land(catalog, ability)
            .map_err(|()| invalid())
    }

    pub(in crate::rules_text) fn marked_land_cleanup(
        &self,
        ability: &AbilityDefinition,
    ) -> Result<CounterKind, RulesTextErrorKind> {
        Contract(self.program)
            .marked_land_cleanup(ability)
            .map_err(|()| invalid())
    }
}
