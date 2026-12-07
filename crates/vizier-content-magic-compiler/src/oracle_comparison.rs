//! Presentation-only normalization for source-blind renderer evidence.

#[path = "oracle_comparison_afterlife.rs"]
mod afterlife;
#[path = "oracle_comparison_devour.rs"]
mod devour;
#[path = "oracle_comparison_entry.rs"]
mod entry;
#[path = "oracle_comparison_hexproof_from.rs"]
mod hexproof_from;
#[path = "oracle_comparison_self_abilities.rs"]
mod self_abilities;
#[path = "oracle_comparison_soulshift.rs"]
pub(crate) mod soulshift;
#[path = "oracle_comparison_spacing.rs"]
mod spacing;
#[path = "oracle_comparison_web_slinging.rs"]
mod web_slinging;

/// Normalize reminders, whitespace, keyword separators and keyword-only lines.
///
/// Commas and semicolons are equivalent only between complete source keywords.
/// Plain instruction paragraphs may wrap across lines. Ability paragraphs retain
/// their boundaries; this policy preserves clause wording, punctuation and order.
/// It never supplies source text to the renderer or changes compiled rules.
///
/// # Errors
///
/// Rejects unbalanced reminder delimiters using the compiler's source policy.
pub fn normalize_oracle_for_comparison(
    text: &str,
    keywords: &[String],
) -> Result<String, crate::ReminderError> {
    let stripped = crate::compiler_reminder::strip(text)?;
    let mut lines: Vec<String> = Vec::new();
    let mut previous_keywordish = false;
    let mut previous_protection = false;
    for raw in stripped.lines() {
        let line = spacing::prose_whitespace(raw);
        let line = crate::compiler_saga::comparison_line(&line).unwrap_or(line);
        if line.is_empty() {
            continue;
        }
        if let Some((before, colors)) = line.split_once(", protection from ") {
            let keyword_parts = before.split([',', ';']).map(str::trim).collect::<Vec<_>>();
            let protection = format!("Protection from {colors}");
            if keyword_parts.iter().all(|word| {
                keywords
                    .iter()
                    .any(|keyword| keyword.eq_ignore_ascii_case(word))
            }) && is_protection_keyword_part(&protection, keywords)
            {
                lines.push(format!(
                    "{}; {protection}",
                    keyword_parts.join(", ").to_lowercase()
                ));

                previous_keywordish = true;
                previous_protection = true;
                continue;
            }
        }
        let keyword_parts = hexproof_from::parts(&line, keywords);
        let keyword_line = keyword_parts.iter().all(|word| {
            !word.is_empty()
                && (afterlife::is_keyword_part(word, keywords)
                    || soulshift::is_keyword_part(word, keywords)
                    || hexproof_from::is_keyword_part(word, keywords))
        });
        let protection_part = is_protection_keyword_part(&keyword_parts[0], keywords);
        let mixed_keyword_line = protection_part
            && keyword_parts.len() > 1
            && keyword_parts[1..].iter().all(|word| {
                keywords
                    .iter()
                    .any(|keyword| keyword.eq_ignore_ascii_case(word))
            });
        if mixed_keyword_line {
            let keywords = keyword_parts[1..]
                .iter()
                .map(|word| word.to_ascii_lowercase())
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!("{}; {keywords}", keyword_parts[0]));

            previous_keywordish = true;
            previous_protection = false;
        } else if protection_part {
            if previous_keywordish {
                if let Some(previous) = lines.last_mut() {
                    previous.push_str("; ");
                    previous.push_str(&line);
                }
            } else {
                lines.push(line);
            }
            previous_keywordish = true;
            previous_protection = true;
        } else if keyword_line {
            let line = keyword_parts.join(", ").to_lowercase();
            if previous_keywordish {
                if let Some(previous) = lines.last_mut() {
                    previous.push_str(if previous_protection { "; " } else { ", " });
                    previous.push_str(&line);
                }
            } else {
                lines.push(line);
            }
            previous_keywordish = true;
            previous_protection = false;
        } else {
            if !previous_keywordish
                && is_instruction_paragraph(&line)
                && let Some(previous) = lines.last_mut()
                && is_instruction_paragraph(previous)
            {
                previous.push(' ');
                previous.push_str(&line);
            } else {
                lines.push(line);
            }
            previous_keywordish = false;
            previous_protection = false;
        }
    }
    Ok(lines.join("\n"))
}

/// Normalize a recognized self-reference using the printed subject identity.
///
/// Recognized source clauses may use a card name or the corresponding source
/// noun. Foreign names and the printed instructions remain exact.
///
/// # Errors
/// Rejects unbalanced reminder delimiters as the source comparison does.
pub fn normalize_oracle_for_card_comparison(
    text: &str,
    keywords: &[String],
    card_name: &str,
) -> Result<String, crate::ReminderError> {
    let normalized = normalize_oracle_for_comparison(&entry::normalize(text), keywords)?;
    let prefix =
        format!("As long as {card_name} is paired with another creature, each of those creatures ");
    Ok(normalized
        .lines()
        .map(|line| {
            if let Some(entry) = self_abilities::normalize(card_name, line)
                .or_else(|| web_slinging::normalize(card_name, line))
            {
                entry
            } else if let Some(payload) = line.strip_prefix(&prefix)
                && (payload.starts_with("has ") || payload.starts_with("gets "))
            {
                format!(
                    "As long as this creature is paired with another creature, each of those creatures {payload}"
                )
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

fn is_numbered_keyword(part: &str, keyword: &str, keywords: &[String]) -> bool {
    let Some((word, digits)) = part.split_once(' ') else {
        return false;
    };
    word.eq_ignore_ascii_case(keyword)
        && !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && digits.parse::<u32>().is_ok()
        && keywords
            .iter()
            .any(|name| name.eq_ignore_ascii_case(keyword))
}

// Conservatively recognize imperative instructions, not arbitrary non-keyword
// text: a newline after an activated, triggered or static ability can change
// which ability owns the following sentence. Colons also fence modal costs and
// quoted activations. Unknown spellings retain their original paragraph layout.
fn is_instruction_paragraph(line: &str) -> bool {
    line.ends_with('.')
        && !line.contains(':')
        && line.split(". ").all(|sentence| {
            if sentence.starts_with("You gain ") || sentence.starts_with("You lose ") {
                return true;
            }
            matches!(
                sentence.split_whitespace().next(),
                Some(
                    "Add"
                        | "Attach"
                        | "Counter"
                        | "Create"
                        | "Destroy"
                        | "Discard"
                        | "Draw"
                        | "Exile"
                        | "Investigate"
                        | "Investigate."
                        | "Mill"
                        | "Put"
                        | "Return"
                        | "Sacrifice"
                        | "Scry"
                        | "Search"
                        | "Shuffle"
                        | "Surveil"
                        | "Tap"
                        | "Target"
                        | "Untap"
                )
            )
        })
}

fn is_protection_keyword_part(part: &str, keywords: &[String]) -> bool {
    keywords
        .iter()
        .any(|keyword| keyword.eq_ignore_ascii_case("Protection"))
        && part.strip_prefix("Protection from ").is_some_and(|colors| {
            colors
                .split(" and from ")
                .all(|color| matches!(color, "white" | "blue" | "black" | "red" | "green"))
        })
}

#[cfg(test)]
mod tests {
    use super::normalize_oracle_for_comparison as normalize;

    #[test]
    fn accepts_reminders_and_keyword_line_layout() {
        super::self_abilities::assert_source_names_preserve_subject_and_payload();
        super::entry::assert_entry_layout_preserves_domains_and_order();
        super::spacing::assert_reminder_gap_contract();
        prose_layout_preserves_instructions_and_keyword_boundaries();
        let keywords = vec!["Flying".to_owned(), "Trample".to_owned()];
        assert_eq!(
            normalize("Flying (An explanation.)\nTrample\nDraw a card.", &keywords),
            normalize("Flying, trample\nDraw a card.", &keywords)
        );
    }

    fn prose_layout_preserves_instructions_and_keyword_boundaries() {
        let expected = "Target player mills two cards. Draw two cards.";
        for text in [expected, "Target player mills two cards.\nDraw two cards."] {
            assert_eq!(normalize(text, &["Mill".to_owned()]).unwrap(), expected);
        }
        for changed in [
            "Draw two cards.\nTarget player mills two cards.",
            "Target player mills a card.\nDraw two cards.",
            "Target player mills two cards.\nDraw two cards.\nDraw two cards.",
            "Target player mills two cards;\nDraw two cards.",
        ] {
            assert_ne!(normalize(changed, &[]).unwrap(), expected);
        }
        let keywords = vec!["Ascend".to_owned()];
        assert_eq!(
            normalize("Ascend\nYou gain 1 life.\nDraw a card.", &keywords).unwrap(),
            "ascend\nYou gain 1 life. Draw a card."
        );
        assert_ne!(
            normalize("Ascend\nYou gain 1 life.", &keywords),
            normalize("Ascend You gain 1 life.", &keywords)
        );
    }

    #[test]
    fn accepts_only_complete_keyword_list_separators() {
        let keywords = vec!["First strike".to_owned(), "Banding".to_owned()];
        for text in [
            "First strike; banding (A keyword reminder.)",
            "First strike;Banding",
            "First strike , Banding",
            "First strike\nBanding (A keyword reminder.)",
            "First strike (A reminder.); banding",
        ] {
            assert_eq!(normalize(text, &keywords).unwrap(), "first strike, banding");
        }
        let keywords = vec![
            "Flying".to_owned(),
            "Trample".to_owned(),
            "Haste".to_owned(),
        ];
        assert_eq!(
            normalize("Flying; trample, haste\nDraw a card.", &keywords).unwrap(),
            "flying, trample, haste\nDraw a card."
        );
        let keywords = vec!["Protection".to_owned(), "Banding".to_owned()];
        assert_eq!(
            normalize("Protection from red; banding", &keywords).unwrap(),
            normalize("Protection from red\nBanding", &keywords).unwrap()
        );
        assert_eq!(
            normalize("Banding\nProtection from red", &keywords).unwrap(),
            "banding; Protection from red"
        );
        let keywords = vec!["First strike".to_owned(), "Protection".to_owned()];
        assert_eq!(
            normalize(
                "First strike, protection from black and from red (A reminder.)",
                &keywords,
            ),
            normalize(
                "First strike\nProtection from black and from red",
                &keywords,
            )
        );
        assert_ne!(
            normalize("First strike, protection from black", &keywords),
            normalize(
                "First strike\nProtection from black and from red",
                &keywords
            )
        );
    }

    #[test]
    fn preserves_non_keyword_semicolons_and_malformed_lists() {
        let keywords = vec!["Flying".to_owned(), "Trample".to_owned()];
        for text in [
            "Flying; vigilance",
            "Flying; draw a card.",
            "Target creature gains flying; trample until end of turn.",
            "Flying; trample.",
            "Flying;; trample",
            ";Flying; trample",
            "Flying; trample;",
            "Flying,; trample",
        ] {
            assert_eq!(normalize(text, &keywords).unwrap(), text);
        }
        assert_eq!(
            normalize("Flying; trample", &[]).unwrap(),
            "Flying; trample"
        );
        assert_eq!(
            normalize(
                "Ward {2}; flying",
                &["Ward".to_owned(), "Flying".to_owned()]
            )
            .unwrap(),
            "Ward {2}; flying"
        );
    }

    #[test]
    fn retains_keyword_order_and_multiplicity_across_separators() {
        let keywords = vec!["Flying".to_owned(), "Trample".to_owned()];
        let expected = normalize("Flying, trample", &keywords).unwrap();
        for changed in ["Trample; flying", "Flying; trample; trample", "Flying"] {
            assert_ne!(normalize(changed, &keywords).unwrap(), expected);
        }
    }

    #[test]
    fn preserves_rule_wording_numbers_punctuation_and_order() {
        super::web_slinging::assert_self_reference_preserves_payload_and_condition();
        preserves_ability_scope_across_paragraphs();
        let keywords = vec!["Flying".to_owned(), "Trample".to_owned()];
        for changed in ["Draw two cards.", "Draw a card", "Discard a card."] {
            assert_ne!(normalize("Draw a card.", &[]), normalize(changed, &[]));
        }
        assert_ne!(
            normalize("Flying, trample", &keywords),
            normalize("Trample, flying", &keywords)
        );
        assert_ne!(
            normalize("Flying\nDraw a card.", &keywords),
            normalize("Draw a card.\nFlying", &keywords)
        );

        let scry_keywords = vec!["Scry".to_owned()];
        assert_eq!(
            normalize(
                "Destroy target creature with power 3 or greater.\nScry 1.",
                &scry_keywords,
            ),
            normalize(
                "Destroy target creature with power 3 or greater. Scry 1. (Look at the top card of your library. You may put that card on the bottom.)",
                &scry_keywords,
            )
        );
        assert_ne!(
            normalize(
                "Destroy target creature with power 3 or greater.\nScry 1.",
                &scry_keywords,
            ),
            normalize(
                "Scry 1.\nDestroy target creature with power 3 or greater.",
                &scry_keywords,
            )
        );
    }

    #[test]
    fn rejects_unbalanced_reminders() {
        let opening = normalize("Flying (unclosed", &[]).expect_err("unclosed reminder");
        assert_eq!((opening.start, opening.end), (7, 16));
        let closing = normalize("Flying )", &[]).expect_err("unmatched closing delimiter");
        assert_eq!((closing.start, closing.end), (7, 8));
    }

    fn preserves_ability_scope_across_paragraphs() {
        for prefix in [
            "{T}: Draw a card.",
            "When this creature enters, draw a card.",
            "Whenever you cast a spell, draw a card.",
            "At the beginning of your upkeep, draw a card.",
            "Creatures you control get +1/+1.",
            "• Draw a card.",
            "Exile target creature. At the beginning of the next end step, return it to the battlefield.",
        ] {
            let separate = format!("{prefix}\nScry 1.");
            let combined = format!("{prefix} Scry 1.");
            assert_ne!(normalize(&separate, &[]), normalize(&combined, &[]));
            let separate = format!("Scry 1.\n{prefix}");
            let combined = format!("Scry 1. {prefix}");
            assert_ne!(normalize(&separate, &[]), normalize(&combined, &[]));
        }
    }
}
