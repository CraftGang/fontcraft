//! Unicode character names, for the Glyphs tab's card, cell tooltips and search.
//!
//! The names come from the `unicode_names2` crate.

/// The Unicode name of `c`; none for a character without one (controls, private use, unassigned).
pub fn name_of(c: char) -> Option<String> {
    if let Some(name) = unicode_names2::name(c) {
        return Some(name.to_string());
    }
    // The crate builds no names for the Tangut ranges, so they are derived here.
    let code = u32::from(c);
    if matches!(code, 0x17000..=0x187FF | 0x18D00..=0x18D1E) {
        return Some(format!("TANGUT IDEOGRAPH-{code:X}"));
    }
    None
}

/// Whether `query`'s words are all words of the name of `c`, ignoring case. `words` are lower case.
pub fn matches(c: char, words: &[String]) -> bool {
    let Some(name) = name_of(c) else { return false };
    let name = name.to_lowercase();
    words.iter().all(|word| name.split(|ch: char| !ch.is_alphanumeric()).any(|have| have == word))
}

/// The words of a search query, lower case.
pub fn query_words(query: &str) -> Vec<String> {
    query.to_lowercase().split(|ch: char| !ch.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cover_table_ranges_and_hangul() {
        assert_eq!(name_of('&').as_deref(), Some("AMPERSAND"));
        assert_eq!(name_of('á').as_deref(), Some("LATIN SMALL LETTER A WITH ACUTE"));
        assert_eq!(name_of('中').as_deref(), Some("CJK UNIFIED IDEOGRAPH-4E2D"));
        assert_eq!(name_of('한').as_deref(), Some("HANGUL SYLLABLE HAN"));
        assert_eq!(name_of('\u{17000}').as_deref(), Some("TANGUT IDEOGRAPH-17000"));
        assert_eq!(name_of('\u{187FF}').as_deref(), Some("TANGUT IDEOGRAPH-187FF"));
        assert_eq!(name_of('\u{18D1E}').as_deref(), Some("TANGUT IDEOGRAPH-18D1E"));
        assert_eq!(name_of('\u{18D00}').as_deref(), Some("TANGUT IDEOGRAPH-18D00"));
        assert_eq!(name_of('\u{0}'), None);
        assert_eq!(name_of('\u{E000}'), None);
    }
}
