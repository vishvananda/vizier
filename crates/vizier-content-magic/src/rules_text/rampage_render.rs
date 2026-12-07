use super::super::decode::ProgramDecoder;
use super::super::token::{
    RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
};
use super::{CanonicalAbility, RulesTextRenderer};
use crate::{AbilityDefinition, AbilityKind};

impl RulesTextRenderer<'_> {
    pub(super) fn render_blocked_count_pump(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let trigger = ability
            .trigger
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "blocked-count trigger",
            ))?;
        if canonical.kind != AbilityKind::Triggered
            || trigger.event != crate::TriggerEventKind::BecomesBlocked
            || trigger.subject != crate::TriggerSubject::Source
            || !ability
                .active_zones
                .zones
                .contains(&crate::AbilityZone::Battlefield)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "blocked-count triggered ability",
            ));
        }
        let program = ability
            .programs
            .resolution
            .and_then(|id| self.catalog.program(id))
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "blocked-count resolution program",
            ))?;
        let (power, toughness) = ProgramDecoder::new(program)?.blocked_count_pump_modification()?;
        let mut tokens = vec![RulesTextToken::Text(
            "Whenever this creature becomes blocked, it gets ".to_owned(),
        )];
        tokens.extend(signed_amount_tokens(power));
        tokens.push(RulesTextToken::Text("/".to_owned()));
        tokens.extend(signed_amount_tokens(toughness));
        tokens.push(RulesTextToken::Text(
            " until end of turn for each creature blocking it beyond the first.".to_owned(),
        ));
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens,
        })
    }

    pub(super) fn render_rampage(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let amount = if canonical.mechanic
            == self
                .catalog
                .registries
                .mechanics
                .id_for("keyword.rampage")
                .ok_or(RulesTextErrorKind::MissingMechanic)?
        {
            crate::decode_rampage_keyword(self.catalog, ability)
                .map(|keyword| keyword.amount)
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "intrinsic rampage graph",
                ))?
        } else {
            self.rampage_amount(ability)?
        };
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: rampage_tokens(amount),
        })
    }

    pub(super) fn render_rampage_spell(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let (amount, only_if_no_rampage) = crate::rampage::decode_spell(self.catalog, ability)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "targeted first-strike and rampage graph",
            ))?;
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: rapid_fire_tokens(amount, only_if_no_rampage),
        })
    }

    fn rampage_amount(&self, ability: &AbilityDefinition) -> Result<i64, RulesTextErrorKind> {
        crate::rampage::decode_rampage_trigger(self.catalog, ability).ok_or(
            RulesTextErrorKind::InvalidProgramShape("rampage trigger graph"),
        )
    }
}

fn amount_token(amount: i64) -> RulesTextToken {
    RulesTextToken::Number(super::super::token::NumberToken {
        expression: crate::NumberExpr::Constant(amount),
        style: super::super::token::NumberStyle::Digits,
    })
}

fn signed_amount_tokens(amount: i64) -> Vec<RulesTextToken> {
    let mut tokens = Vec::new();
    if amount >= 0 {
        tokens.push(RulesTextToken::Text("+".to_owned()));
    }
    tokens.push(amount_token(amount));
    tokens
}

pub(super) fn rampage_tokens(amount: i64) -> Vec<RulesTextToken> {
    vec![
        RulesTextToken::Text("Rampage ".to_owned()),
        amount_token(amount),
        RulesTextToken::Text(" (Whenever this creature becomes blocked, it gets +".to_owned()),
        amount_token(amount),
        RulesTextToken::Text("/+".to_owned()),
        amount_token(amount),
        RulesTextToken::Text(
            " until end of turn for each creature blocking it beyond the first.)".to_owned(),
        ),
    ]
}

fn rapid_fire_tokens(amount: i64, only_if_no_rampage: bool) -> Vec<RulesTextToken> {
    vec![
        RulesTextToken::Text(
            if only_if_no_rampage {
                "Target creature gains first strike until end of turn. If it doesn't have rampage, that creature gains rampage "
            } else {
                "Target creature gains first strike until end of turn. That creature gains rampage "
            }.to_owned(),
        ),
        amount_token(amount),
        RulesTextToken::Text(
            " until end of turn. (Whenever the creature becomes blocked, it gets +".to_owned(),
        ),
        amount_token(amount),
        RulesTextToken::Text("/+".to_owned()),
        amount_token(amount),
        RulesTextToken::Text(
            " until end of turn for each creature blocking it beyond the first.)".to_owned(),
        ),
    ]
}
