//! Rules text reconstructed from plot's typed cost, count and trigger.
use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, ActivationTiming, DefinitionCatalog,
};
use vizier_rules::{ActionKind, ProposalKind};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    mechanic: &str,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape("plot program"))?;
    let decoder = ProgramDecoder::new(program)?;
    let mut output = TokenBuilder::default();
    match mechanic {
        "casting.plot" => {
            decoder.require_action(ActionKind::PlotCard)?;
            let activation = ability
                .activation
                .as_ref()
                .ok_or(RulesTextErrorKind::InvalidProgramShape("plot cost"))?;
            if ability.kind != AbilityKind::Activated
                || ability.active_zones.zones != [AbilityZone::Hand]
                || activation.timing != ActivationTiming::Sorcery
                || activation.taps_source
                || !ability.targets.is_empty()
                || !ability.additional_costs.is_empty()
            {
                return Err(RulesTextErrorKind::InvalidProgramShape("plot hand action"));
            }
            let cost = activation
                .mana_cost
                .ok_or(RulesTextErrorKind::InvalidProgramShape("plot mana cost"))?;
            let mut tokens = super::fragments::mana_cost_tokens(catalog, cost)?;
            if tokens.is_empty() {
                tokens.push(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(0)));
            }
            output.text("Plot ");
            for token in &tokens {
                output.token(token.clone());
            }
            if reminder {
                output.text(" (You may pay ");
                for token in tokens {
                    output.token(token);
                }
                output.text(" and exile this card from your hand. Cast it as a sorcery on a later turn without paying its mana cost. Plot only as a sorcery.)");
            }
        }
        "casting.plot_library" => {
            let [_, count] = decoder.unique_action(ActionKind::PlotLibraryTop)? else {
                return Err(RulesTextErrorKind::InvalidProgramShape("plot count"));
            };
            output.text("Look at the top ");
            output.token(RulesTextToken::Number(NumberToken {
                expression: decoder.number(*count)?,
                style: NumberStyle::Word,
            }));
            output.text(" cards of your library. You may exile a nonland card from among them. If you do, it becomes plotted. Put the rest into your hand.");
            if reminder {
                output.text(
                    " (You may cast it as a sorcery on a later turn without paying its mana cost.)",
                );
            }
        }
        "trigger.plotted_damage" => {
            if ability.trigger.as_ref().is_none_or(|trigger| {
                trigger.event != crate::TriggerEventKind::BecomesPlotted
                    || trigger.subject != crate::TriggerSubject::Source
            }) {
                return Err(RulesTextErrorKind::InvalidProgramShape("plotted trigger"));
            }
            let [_, amount] = decoder.unique_proposal(ProposalKind::Damage)? else {
                return Err(RulesTextErrorKind::InvalidProgramShape("plotted damage"));
            };
            output.text("When this card becomes plotted, it deals ");
            output.token(RulesTextToken::Number(NumberToken {
                expression: decoder.number(*amount)?,
                style: NumberStyle::Digits,
            }));
            output.text(" damage to any target.");
        }
        _ => return Err(RulesTextErrorKind::InvalidProgramShape("plot mechanic")),
    }
    Ok(output.finish())
}
