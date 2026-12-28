use crate::{Error, Result};

const STANDARD: &str = " .:-=+*#%@";
const DENSE: &str = " .'`^\",:;Il!i><~+_-?][}{1)(|\\/tfjrxnuvczXYUJCLQ0OZmwqpdbkhao*#MW&8%B$@";
const BLOCKS: &str = " ░▒▓█";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Charset {
    ramp: Vec<char>,
}

impl Charset {
    pub fn standard() -> Self {
        Self::from_ramp(STANDARD)
    }

    pub fn dense() -> Self {
        Self::from_ramp(DENSE)
    }

    pub fn blocks() -> Self {
        Self::from_ramp(BLOCKS)
    }

    pub fn custom(ramp: &str) -> Result<Self> {
        if ramp.chars().any(char::is_control) {
            return Err(Error::InvalidCharset("control characters are not allowed"));
        }
        if ramp.chars().nth(1).is_none() {
            return Err(Error::InvalidCharset("at least two characters are needed"));
        }
        Ok(Self::from_ramp(ramp))
    }

    #[must_use]
    pub fn inverted(mut self) -> Self {
        self.ramp.reverse();
        self
    }

    pub fn glyphs(&self) -> &[char] {
        &self.ramp
    }

    pub fn glyph_for(&self, luminance: u8) -> char {
        let last = self.ramp.len().saturating_sub(1);
        let index = (usize::from(luminance) * last + 127) / 255;
        self.ramp.get(index).copied().unwrap_or(' ')
    }

    fn from_ramp(ramp: &str) -> Self {
        Self {
            ramp: ramp.chars().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_spans_dark_to_bright() {
        for (charset, brightest) in [
            (Charset::standard(), '@'),
            (Charset::dense(), '@'),
            (Charset::blocks(), '█'),
        ] {
            assert_eq!(charset.glyph_for(0), ' ');
            assert_eq!(charset.glyph_for(255), brightest);
        }
    }

    #[test]
    fn inversion_swaps_the_ends() {
        let charset = Charset::standard().inverted();
        assert_eq!(charset.glyph_for(0), '@');
        assert_eq!(charset.glyph_for(255), ' ');
    }

    #[test]
    fn custom_ramps_are_validated() {
        assert!(Charset::custom("").is_err());
        assert!(Charset::custom("x").is_err());
        assert!(Charset::custom("a\nb").is_err());
        assert_eq!(Charset::custom("ab").unwrap().glyph_for(200), 'b');
    }
}
