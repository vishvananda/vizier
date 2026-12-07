/// Game-owned tests for the trimmed source line at a clause boundary.
#[derive(Debug, Clone, Copy)]
pub enum LinePattern<'a> {
    Any,
    Exact(&'a str),
    Prefix(&'a str),
    Suffix(&'a str),
    PrefixContaining(&'a str, &'a str),
}
impl LinePattern<'_> {
    fn matches(self, line: &str) -> bool {
        match self {
            Self::Any => true,
            Self::Exact(s) => line == s,
            Self::Prefix(s) => line.starts_with(s),
            Self::Suffix(s) => line.ends_with(s),
            Self::PrefixContaining(prefix, part) => line.starts_with(prefix) && line.contains(part),
        }
    }
}
#[derive(Debug, Clone, Copy)]
pub enum Continuation<'a> {
    /// Join exactly the following nonempty line when it matches.
    Next(LinePattern<'a>),
    /// Join one matching header, followed by a run of matching body lines.
    NextThenWhile(LinePattern<'a>, LinePattern<'a>),
    /// Join every immediately following nonempty line that matches.
    While(LinePattern<'a>),
    /// Join a nonempty run, then at most one matching suffix line.
    WhileThenOptional(LinePattern<'a>, LinePattern<'a>),
}
#[derive(Debug, Clone, Copy)]
pub struct JoinRule<'a> {
    pub heads: &'a [LinePattern<'a>],
    pub continuation: Continuation<'a>,
}
/// Segment source with ordered, game-supplied joins. Clauses borrow the exact
/// original byte range, including whitespace and blank lines inside a join.
#[must_use]
pub fn source_clauses<'a>(text: &'a str, rules: &[JoinRule<'_>]) -> Vec<(usize, &'a str)> {
    let mut offset = 0;
    let lines = text
        .split('\n')
        .filter_map(|line| {
            let trimmed = line.trim();
            let start = offset + line.len().saturating_sub(line.trim_start().len());
            offset += line.len() + 1;
            (!trimmed.is_empty()).then_some((start, start + trimmed.len(), trimmed))
        })
        .collect::<Vec<_>>();
    let mut clauses = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let (start, _, line) = lines[index];
        let mut after = index + 1;
        for rule in rules {
            if !rule.heads.iter().any(|head| head.matches(line)) {
                continue;
            }
            match rule.continuation {
                Continuation::NextThenWhile(header, body) => {
                    if lines
                        .get(after)
                        .is_some_and(|(_, _, line)| header.matches(line))
                    {
                        after += 1;
                        while lines
                            .get(after)
                            .is_some_and(|(_, _, line)| body.matches(line))
                        {
                            after += 1;
                        }
                    }
                }
                Continuation::Next(pattern) => {
                    if lines
                        .get(after)
                        .is_some_and(|(_, _, line)| pattern.matches(line))
                    {
                        after += 1;
                    }
                }
                Continuation::While(pattern) | Continuation::WhileThenOptional(pattern, _) => {
                    while lines
                        .get(after)
                        .is_some_and(|(_, _, line)| pattern.matches(line))
                    {
                        after += 1;
                    }
                }
            }
            if after > index + 1 {
                if let Continuation::WhileThenOptional(_, suffix) = rule.continuation
                    && lines
                        .get(after)
                        .is_some_and(|(_, _, line)| suffix.matches(line))
                {
                    after += 1;
                }
                break;
            }
        }
        clauses.push((start, &text[start..lines[after - 1].1]));
        index = after;
    }
    clauses
}
