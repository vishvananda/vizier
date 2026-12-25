//! Cardinality and repetition for choices from an ordered domain.

/// A bounded choice contract. Repetition changes multiplicity, never membership.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionPolicy {
    pub minimum: u32,
    pub maximum: u32,
    pub allow_repetition: bool,
}

impl SelectionPolicy {
    /// Validate an answer independently of the game's identifiers and storage.
    #[must_use]
    pub fn accepts<T: Eq>(self, domain: &[T], answer: &[T]) -> bool {
        let Ok(count) = u32::try_from(answer.len()) else {
            return false;
        };
        self.minimum <= self.maximum
            && count >= self.minimum
            && count <= self.maximum
            && answer.iter().enumerate().all(|(index, value)| {
                domain.contains(value)
                    && (self.allow_repetition || !answer[..index].contains(value))
            })
    }

    /// Enumerate multisets in domain order, retaining at most `limit` answers.
    /// The boolean says whether the complete domain was visited. Different
    /// permutations of one answer are represented once. Invalid domains fail
    /// before any output is returned.
    ///
    /// # Errors
    /// Rejects inverted bounds and duplicate identifiers in the domain.
    pub fn enumerate<T: Eq + Clone>(
        self,
        domain: &[T],
        limit: usize,
    ) -> Result<(Vec<Vec<T>>, bool), InvalidSelectionDomain> {
        self.enumerate_within(domain, None, limit)
    }

    /// As `enumerate`, retaining only the answers within `budget`.
    ///
    /// # Errors
    /// Also rejects a budget whose weights do not match the domain.
    pub fn enumerate_within<T: Eq + Clone>(
        self,
        domain: &[T],
        budget: Option<&WeightBudget>,
        limit: usize,
    ) -> Result<(Vec<Vec<T>>, bool), InvalidSelectionDomain> {
        if budget.is_some_and(|budget| budget.weights.len() != domain.len())
            || self.minimum > self.maximum
            || domain
                .iter()
                .enumerate()
                .any(|(i, item)| domain[..i].contains(item))
        {
            return Err(InvalidSelectionDomain);
        }
        let mut answers = Vec::new();
        let maximum = if self.allow_repetition && !domain.is_empty() {
            self.maximum as usize
        } else {
            (self.maximum as usize).min(domain.len())
        };
        for size in self.minimum as usize..=maximum {
            let mut indices: Vec<_> = if self.allow_repetition {
                vec![0; size]
            } else {
                (0..size).collect()
            };
            loop {
                if budget.is_none_or(|budget| budget.holds(indices.iter().copied())) {
                    if answers.len() == limit {
                        return Ok((answers, false));
                    }
                    answers.push(indices.iter().map(|index| domain[*index].clone()).collect());
                }
                if !advance(&mut indices, domain.len(), self.allow_repetition) {
                    break;
                }
            }
        }
        Ok((answers, true))
    }
}

/// A weight for each option and the most that the chosen options may weigh.
/// An option that is chosen again counts again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeightBudget {
    pub total: u32,
    /// Parallel to the domain.
    pub weights: Vec<u32>,
}

impl WeightBudget {
    /// Whether the chosen options of `domain` are within the total.
    #[must_use]
    pub fn accepts<T: Eq>(&self, domain: &[T], answer: &[T]) -> bool {
        self.weights.len() == domain.len()
            && answer
                .iter()
                .map(|value| domain.iter().position(|option| option == value))
                .collect::<Option<Vec<_>>>()
                .is_some_and(|indices| self.holds(indices.into_iter()))
    }

    fn holds(&self, mut chosen: impl Iterator<Item = usize>) -> bool {
        chosen
            .try_fold(0_u32, |sum, index| sum.checked_add(self.weights[index]))
            .is_some_and(|sum| sum <= self.total)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidSelectionDomain;

fn advance(indices: &mut [usize], count: usize, repeat: bool) -> bool {
    for index in (0..indices.len()).rev() {
        let ceiling = if repeat {
            count - 1
        } else {
            count - indices.len() + index
        };
        if indices[index] < ceiling {
            indices[index] += 1;
            for next in index + 1..indices.len() {
                indices[next] = indices[next - 1] + usize::from(!repeat);
            }
            return true;
        }
    }
    false
}
