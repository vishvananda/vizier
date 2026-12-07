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
        if self.minimum > self.maximum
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
                if answers.len() == limit {
                    return Ok((answers, false));
                }
                answers.push(indices.iter().map(|index| domain[*index].clone()).collect());
                if !advance(&mut indices, domain.len(), self.allow_repetition) {
                    break;
                }
            }
        }
        Ok((answers, true))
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
