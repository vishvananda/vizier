//! Ordered cost-option expansion over game-owned requirements and arithmetic.

#[path = "cost_options_repeated.rs"]
mod repeated;
pub use repeated::combine_repeated;

/// Extend a prospective cost by one choice. A game may omit an unrepresentable
/// combination or refuse the entire calculation; these are distinct results.
pub trait CombinationRules {
    type Cost;
    type Choice;
    type Error;

    /// Return a complete combined cost, or `None` to omit just this branch.
    /// Inputs are borrowed so one combination cannot consume another's base.
    /// # Errors
    /// Returns the game's refusal for the whole calculation.
    fn combine(
        &self,
        base: &Self::Cost,
        choice: &Self::Choice,
    ) -> Result<Option<Self::Cost>, Self::Error>;
}

/// Supply the choices for each term in a declared cost, in preference order.
pub trait ExpansionRules: CombinationRules {
    type Term;

    /// # Errors
    /// Returns the game's refusal for an invalid or unbound term.
    fn choices(&self, term: &Self::Term) -> Result<Vec<Self::Choice>, Self::Error>;
}

/// Extend each base by every choice, keeping base order before choice order.
/// Preserve equal results and do not rank or deduplicate them. Empty bases or
/// choices produce no options. The game owns quantities and branch admission.
/// # Errors
/// Stops on the first fatal combination error, returning no partial option list.
pub fn combine<R: CombinationRules>(
    rules: &R,
    bases: Vec<R::Cost>,
    choices: &[R::Choice],
) -> Result<Vec<R::Cost>, R::Error> {
    let mut next = Vec::new();
    for base in bases {
        for choice in choices {
            if let Some(combined) = rules.combine(&base, choice)? {
                next.push(combined);
            }
        }
    }
    Ok(next)
}

/// Expand declared terms in order from one initial cost. An empty declaration
/// retains the initial cost. Every term is validated, even after a prior term
/// has exhausted the options. Ranking remains a game-owned final step.
/// # Errors
/// Returns the first term or combination error without a partial result.
pub fn expand<R: ExpansionRules>(
    rules: &R,
    initial: R::Cost,
    terms: &[R::Term],
) -> Result<Vec<R::Cost>, R::Error> {
    let mut options = vec![initial];
    for term in terms {
        let choices = rules.choices(term)?;
        options = combine(rules, options, &choices)?;
    }
    Ok(options)
}

#[cfg(test)]
#[path = "cost_options_tests.rs"]
mod tests;
