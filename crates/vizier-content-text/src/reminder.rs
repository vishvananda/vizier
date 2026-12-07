#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReminderError {
    pub start: usize,
    pub end: usize,
    pub detail: String,
}

impl std::fmt::Display for ReminderError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} at {}..{}", self.detail, self.start, self.end)
    }
}

impl std::error::Error for ReminderError {}

/// Remove parenthesized reminders while preserving every source byte offset.
/// # Errors
/// Refuses unmatched opening or closing delimiters.
pub fn strip_reminders(value: &str) -> Result<String, ReminderError> {
    let mut output = String::with_capacity(value.len());
    let mut openers = Vec::new();
    for (offset, character) in value.char_indices() {
        match character {
            '(' => {
                openers.push(offset);
                output.push(' ');
            }
            ')' if openers.pop().is_some() => output.push(' '),
            ')' => {
                return Err(ReminderError {
                    start: offset,
                    end: offset + character.len_utf8(),
                    detail: "unmatched closing reminder delimiter".to_owned(),
                });
            }
            _ if openers.is_empty() => output.push(character),
            _ => output.extend(std::iter::repeat_n(' ', character.len_utf8())),
        }
    }
    if let Some(start) = openers.first().copied() {
        return Err(ReminderError {
            start,
            end: value.len(),
            detail: "unmatched opening reminder delimiter".to_owned(),
        });
    }
    Ok(output)
}
