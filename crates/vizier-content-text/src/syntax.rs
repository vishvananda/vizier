//! Immutable, ordered syntax registration. Games retain their recognizers and ASTs.
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
pub struct SyntaxForm<R> {
    pub id: &'static str,
    pub mechanic: &'static str,
    pub recognizer: R,
    /// Game-owned fixture suites that exercise this registration.
    pub fixtures: &'static [&'static str],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistryError {
    EmptyIdentity,
    DuplicateIdentity(&'static str),
    MissingFixtures(&'static str),
}
pub struct SyntaxFormRegistry<R> {
    forms: Vec<SyntaxForm<R>>,
}
pub struct Recognized<'a, R, T> {
    pub form: &'a SyntaxForm<R>,
    pub value: T,
}
/// Registration provenance retained across authoring transformations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyntaxIdentity {
    pub id: &'static str,
    pub mechanic: &'static str,
    pub fixtures: &'static [&'static str],
}
/// A value produced by a registered recognizer. Transformations retain its origin;
/// this alone does not claim that lowering or verification has succeeded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registered<T> {
    identity: SyntaxIdentity,
    value: T,
}
impl<T> Registered<T> {
    #[must_use]
    pub const fn identity(&self) -> SyntaxIdentity {
        self.identity
    }
    #[must_use]
    pub const fn value(&self) -> &T {
        &self.value
    }
    #[must_use]
    pub fn into_value(self) -> T {
        self.value
    }
    #[must_use]
    pub fn as_ref(&self) -> Registered<&T> {
        Registered {
            identity: self.identity,
            value: &self.value,
        }
    }
    pub fn map<U>(self, transform: impl FnOnce(T) -> U) -> Registered<U> {
        Registered {
            identity: self.identity,
            value: transform(self.value),
        }
    }
    /// # Errors
    /// Returns the transformation error without producing a registered result.
    pub fn try_map<U, E>(
        self,
        transform: impl FnOnce(T) -> Result<U, E>,
    ) -> Result<Registered<U>, E> {
        Ok(Registered {
            identity: self.identity,
            value: transform(self.value)?,
        })
    }
}
impl<T: IntoIterator> Registered<T> {
    /// Split a composite recognition into ordered values with the same origin.
    pub fn into_items(self) -> impl Iterator<Item = Registered<T::Item>> {
        self.value.into_iter().map(move |value| Registered {
            identity: self.identity,
            value,
        })
    }
}
impl<R, T> Recognized<'_, R, T> {
    #[must_use]
    pub fn into_registered(self) -> Registered<T> {
        Registered {
            identity: SyntaxIdentity {
                id: self.form.id,
                mechanic: self.form.mechanic,
                fixtures: self.form.fixtures,
            },
            value: self.value,
        }
    }
}
impl<R> SyntaxFormRegistry<R> {
    /// Freeze registration in precedence order. No source text is inspected here.
    /// # Errors
    /// Refuses ambiguous identities and registrations without fixture ownership.
    pub fn new(forms: Vec<SyntaxForm<R>>) -> Result<Self, RegistryError> {
        let mut identities = BTreeSet::new();
        for form in &forms {
            if form.id.is_empty() || form.mechanic.is_empty() {
                return Err(RegistryError::EmptyIdentity);
            }
            if !identities.insert(form.id) {
                return Err(RegistryError::DuplicateIdentity(form.id));
            }
            if form.fixtures.is_empty() || form.fixtures.iter().any(|fixture| fixture.is_empty()) {
                return Err(RegistryError::MissingFixtures(form.id));
            }
        }
        Ok(Self { forms })
    }
    #[must_use]
    pub fn forms(&self) -> &[SyntaxForm<R>] {
        &self.forms
    }
    /// Try registrations in declared order and retain the accepting form.
    /// `None` means no recognition. A recognized failure can be represented by
    /// `Some(Err(...))`; it stops dispatch rather than falling through.
    pub fn recognize<T>(
        &self,
        mut attempt: impl FnMut(&R) -> Option<T>,
    ) -> Option<Recognized<'_, R, T>> {
        self.forms
            .iter()
            .find_map(|form| attempt(&form.recognizer).map(|value| Recognized { form, value }))
    }
}
