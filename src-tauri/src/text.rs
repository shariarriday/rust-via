//! What can be done to a piece of text: other cases, and lines made into one. Pure logic;
//! `paste` gets the text from an app and back into it.

/// A way to change the selected text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Nothing is selected or changed: what is in the clipboard loses its formatting.
    Plain,
    Upper,
    Lower,
    Words,
    Sentence,
    Join,
    /// Typed again with the same keys in another keyboard layout, or the last word when
    /// nothing is selected: see `retype`.
    Retype,
}

/// The changes, as the settings file names them.
const CHANGES: [(&str, Change); 7] = [
    ("plain", Change::Plain),
    ("upper", Change::Upper),
    ("lower", Change::Lower),
    ("words", Change::Words),
    ("sentence", Change::Sentence),
    ("join", Change::Join),
    ("retype", Change::Retype),
];

impl Change {
    pub fn parse(text: &str) -> Option<Self> {
        let change = CHANGES.iter().find(|(name, _)| *name == text)?;
        Some(change.1)
    }

    pub fn apply(self, text: &str) -> String {
        match self {
            // That takes more than the text.
            Self::Plain | Self::Retype => text.to_owned(),
            Self::Upper => text.to_uppercase(),
            Self::Lower => text.to_lowercase(),
            Self::Words => words(text),
            Self::Sentence => sentences(text),
            Self::Join => join(text),
        }
    }
}

/// A character as the first of a word: `ß` is `Ss` there, and not `SS`.
fn capital(c: char) -> String {
    match c {
        // Two letters in one character have a form of their own.
        'ǆ' => 'ǅ'.into(),
        'ǉ' => 'ǈ'.into(),
        'ǌ' => 'ǋ'.into(),
        'ǳ' => 'ǲ'.into(),
        // Georgian has capitals, but only for whole words.
        'ა'..='ჿ' => c.into(),
        _ => {
            let mut upper = c.to_uppercase();
            let first = upper.next();
            first
                .into_iter()
                .chain(upper.flat_map(char::to_lowercase))
                .collect()
        }
    }
}

/// Whether a character that is no letter belongs to the word it is in, as in `don't`. An
/// accent may be a character of its own.
fn joins(c: char) -> bool {
    const SOFT_HYPHEN: char = '\u{AD}';
    // The dot is in Catalan words, such as `col·legi`.
    matches!(c, '\'' | '’' | '·' | SOFT_HYPHEN | '\u{300}'..='\u{36F}')
}

fn words(text: &str) -> String {
    let mut inside = false;
    // All at once, as a Greek sigma looks different at the end of a word.
    let lower = text.to_lowercase();
    let mut changed = String::with_capacity(lower.len());
    for c in lower.chars() {
        let begins = !inside && c.is_alphanumeric();
        inside = c.is_alphanumeric() || inside && joins(c);
        match begins {
            true => changed.push_str(&capital(c)),
            false => changed.push(c),
        }
    }
    changed
}

/// A sentence begins with the text, with a line, and with the first word after a full stop
/// and a space.
fn sentences(text: &str) -> String {
    let (mut begins, mut ended) = (true, false);
    let lower = text.to_lowercase();
    let mut changed = String::with_capacity(lower.len());
    for c in lower.chars() {
        if c.is_alphanumeric() {
            match begins {
                true => changed.push_str(&capital(c)),
                false => changed.push(c),
            }
            (begins, ended) = (false, false);
            continue;
        }
        changed.push(c);
        match c {
            // The last one is Armenian.
            '.' | '!' | '?' | '…' | '։' => ended = true,
            _ if is_line_end(c) => begins = true,
            // Quotes and brackets may come in between.
            _ => begins |= ended && c.is_whitespace(),
        }
    }
    changed
}

/// Also the line ends of Word and of the web.
fn is_line_end(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{B}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

fn join(text: &str) -> String {
    let lines = text.split(is_line_end).map(str::trim);
    let lines: Vec<&str> = lines.filter(|line| !line.is_empty()).collect();
    // Whole lines were selected: the one after them stays a line of its own.
    let end = match text.ends_with(is_line_end) {
        true if text.ends_with("\r\n") => "\r\n",
        true => "\n",
        false => "",
    };
    lines.join(" ") + end
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changed(change: Change, cases: &[(&str, &str)]) {
        for (text, wanted) in cases {
            assert_eq!(change.apply(text), *wanted, "{change:?} of {text:?}");
        }
    }

    #[test]
    fn knows_every_change_by_its_name() {
        for (name, change) in CHANGES {
            assert_eq!(Change::parse(name), Some(change));
        }
        assert_eq!(Change::parse("UPPER"), None);
    }

    #[test]
    fn changes_the_case_in_any_language() {
        let upper = [
            ("Straße, élan", "STRASSE, ÉLAN"),
            ("ёлка", "ЁЛКА"),
            ("日本 1a", "日本 1A"),
        ];
        changed(Change::Upper, &upper);
        let lower = [("ÜBER ÉLAN ẞ", "über élan ß"), ("ΟΔΟΣ ΣΑΣ", "οδος σας")];
        changed(Change::Lower, &lower);
    }

    #[test]
    fn capitalises_words() {
        changed(
            Change::Words,
            &[
                ("the QUICK brown fox", "The Quick Brown Fox"),
                ("don’t say 'no', it's l'été", "Don’t Say 'No', It's L'été"),
                ("jean-pierre\n\tünal/özil", "Jean-Pierre\n\tÜnal/Özil"),
                ("the 3rd mp3 (e.g. ßa)", "The 3rd Mp3 (E.G. Ssa)"),
                ("COL·LEGI", "Col·legi"),
                // The accent is a character of its own.
                ("cafe\u{301}s NOE\u{308}L", "Cafe\u{301}s Noe\u{308}l"),
                ("ΟΔΟΣ ΣΑΣ", "Οδος Σας"),
                ("ǆep ﬁn", "ǅep Fin"),
                ("თბილისი", "თბილისი"),
            ],
        );
    }

    #[test]
    fn capitalises_sentences() {
        changed(
            Change::Sentence,
            &[
                (
                    "HELLO THERE. HOW ARE YOU? fine!",
                    "Hello there. How are you? Fine!",
                ),
                ("¿QUÉ TAL? «bien.» sí", "¿Qué tal? «Bien.» Sí"),
                ("see example.com, or 3.5 in.", "See example.com, or 3.5 in."),
                ("one\r\ntwo\n\n- three", "One\r\nTwo\n\n- Three"),
                ("3 Äpfel… und DANN", "3 äpfel… Und dann"),
                ("", ""),
            ],
        );
    }

    #[test]
    fn makes_one_line_of_many() {
        changed(
            Change::Join,
            &[
                ("  A text \r\n\r\n from a\tPDF.  ", "A text from a\tPDF."),
                ("one\ntwo\n", "one two\n"),
                ("one\r\ntwo\r\n", "one two\r\n"),
                ("one\u{2028}two\u{B}three", "one two three"),
                (" one ", "one"),
            ],
        );
    }
}
