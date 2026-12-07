/// The text atom of a game's typed display-token vocabulary.
pub trait TextToken: Sized {
    fn from_text(value: String) -> Self;
    fn text_mut(&mut self) -> Option<&mut String>;
    /// Extract text without erasing other typed atoms.
    /// # Errors
    /// Returns the original atom when it is not plain text.
    fn into_text(self) -> Result<String, Self>;
}
/// Coalesces adjacent text while preserving typed symbol and semantic atoms.
pub struct TokenBuilder<T> {
    tokens: Vec<T>,
}
impl<T> Default for TokenBuilder<T> {
    fn default() -> Self {
        Self { tokens: Vec::new() }
    }
}
impl<T: TextToken> TokenBuilder<T> {
    pub fn text(&mut self, value: impl AsRef<str>) {
        let value = value.as_ref();
        if value.is_empty() {
            return;
        }
        if let Some(existing) = self.tokens.last_mut().and_then(TextToken::text_mut) {
            existing.push_str(value);
        } else {
            self.tokens.push(T::from_text(value.to_owned()));
        }
    }
    pub fn token(&mut self, token: T) {
        self.tokens.push(token);
    }
    pub fn extend(&mut self, tokens: impl IntoIterator<Item = T>) {
        for token in tokens {
            match token.into_text() {
                Ok(text) => self.text(text),
                Err(atom) => self.token(atom),
            }
        }
    }
    #[must_use]
    pub fn as_slice(&self) -> &[T] {
        &self.tokens
    }
    #[must_use]
    pub fn finish(self) -> Vec<T> {
        self.tokens
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty()
    }
}
