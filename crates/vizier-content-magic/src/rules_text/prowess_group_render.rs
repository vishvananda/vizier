use super::super::token::TermCase;
use super::{
    AbilityDefId, AbilityKind, CanonicalAbility, ReminderPolicy, RulesTextBlock,
    RulesTextBlockSource, RulesTextErrorKind, RulesTextRenderer, RulesTextToken,
};

pub(super) fn render_group(
    renderer: &RulesTextRenderer<'_>,
    ability_ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    if ability_ids.len() < 2 {
        return Ok(None);
    }
    let abilities = ability_ids
        .iter()
        .map(|id| renderer.catalog.ability(*id))
        .collect::<Option<Vec<_>>>()
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    let first = abilities[0];
    if abilities.iter().any(|ability| {
        ability.owner != first.owner
            || ability.ordinal != first.ordinal
            || ability.kind != AbilityKind::Triggered
    }) {
        return Ok(None);
    }
    let mut prowess_count = 0;
    let mut ward_count = 0;
    for ability in &abilities {
        match renderer.mechanic_name(ability) {
            Some("keyword.prowess") => prowess_count += 1,
            Some("ward.counter_unless_paid") => ward_count += 1,
            _ => return Ok(None),
        }
    }
    if prowess_count == 0 || ward_count > 1 {
        return Ok(None);
    }
    if ward_count == 1 {
        return render_with_ward(renderer, ability_ids, &abilities, prowess_count).map(Some);
    }
    for ability in &abilities {
        renderer.render_prowess(&CanonicalAbility::from(*ability), ability)?;
    }
    let keyword = renderer
        .catalog
        .registries
        .keywords
        .id_for("Prowess")
        .ok_or(RulesTextErrorKind::MissingMechanic)?;
    let mut tokens = Vec::with_capacity(ability_ids.len().saturating_mul(2) + 1);
    for (index, _) in ability_ids.iter().enumerate() {
        if index != 0 {
            tokens.push(RulesTextToken::Text(", ".to_owned()));
        }
        tokens.push(RulesTextToken::Keyword(
            keyword,
            if index == 0 {
                TermCase::Canonical
            } else {
                TermCase::Lowercase
            },
        ));
    }
    if renderer.reminder_policy() == ReminderPolicy::Standard {
        let repetition = if ability_ids.len() == 2 {
            "twice".to_owned()
        } else {
            format!("{} times", ability_ids.len())
        };
        tokens.push(RulesTextToken::Text(format!(
            " (Whenever you cast a noncreature spell, this creature gets +1/+1 until end of turn {repetition}.)"
        )));
    }
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ability_ids.to_vec()),
        tokens,
    }))
}

fn render_with_ward(
    renderer: &RulesTextRenderer<'_>,
    ability_ids: &[AbilityDefId],
    abilities: &[&crate::AbilityDefinition],
    prowess_count: usize,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let without_reminders = RulesTextRenderer::new(renderer.catalog, ReminderPolicy::None);
    let mut tokens = Vec::new();
    for (index, ability) in abilities.iter().enumerate() {
        let is_prowess = renderer.mechanic_name(ability) == Some("keyword.prowess");
        let mut clause = if is_prowess && prowess_count > 1 {
            without_reminders.render_prowess(&CanonicalAbility::from(*ability), ability)?
        } else {
            renderer.render_ability(ability)?
        };
        if index > 0 {
            lowercase_first_term(&mut clause.tokens);
            tokens.push(RulesTextToken::Text(", ".to_owned()));
        }
        tokens.extend(clause.tokens);
    }
    if prowess_count > 1 && renderer.reminder_policy() == ReminderPolicy::Standard {
        tokens.push(RulesTextToken::Text(
            " (Each instance of prowess triggers separately.)".to_owned(),
        ));
    }
    Ok(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ability_ids.to_vec()),
        tokens,
    })
}

fn lowercase_first_term(tokens: &mut [RulesTextToken]) {
    for token in tokens {
        if let RulesTextToken::Keyword(_, case) = token {
            *case = TermCase::Lowercase;
            return;
        }
        if let RulesTextToken::Text(text) = token
            && !text.is_empty()
        {
            if let Some(first) = text.chars().next()
                && first.is_ascii_uppercase()
            {
                text.replace_range(..first.len_utf8(), &first.to_ascii_lowercase().to_string());
            }
            return;
        }
    }
}
