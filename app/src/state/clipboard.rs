//! Whether text read from the clipboard is a new copy (no GTK types)

/// The text read last, where the desktop does not report copies.
#[derive(Debug, Default)]
pub struct LastRead(Option<String>);

impl LastRead {
    /// Whether `text`, read now, is not what was read before. The same again was
    /// not copied in between, and its row may have been deleted since.
    pub fn is_new(&mut self, text: &str) -> bool {
        let new = self.0.as_deref() != Some(text);
        if new {
            self.0 = Some(text.to_owned());
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_text_read_again_is_not_a_copy() {
        let mut last = LastRead::default();
        assert!(last.is_new("a"));
        assert!(!last.is_new("a"));
        assert!(last.is_new("b"));
        assert!(!last.is_new("b"));
        assert!(last.is_new("a"), "copied again after another");
    }
}
