//! Block parser (architecture A.1): a hand-rolled, line-based
//! parser recognising exactly four block constructs — ATX headings, fenced
//! code blocks, unordered list items (only in sections that parse them) and
//! prose. Everything else is verbatim prose.
//!
//! Deviations from CommonMark that the grammar fixes (A.1): setext
//! underlines are plain text; inside term sections the continuation rule
//! wins over the indented-code-block rule and fence semantics do not apply
//! (a fence opened before a term section stays open across it); nested
//! bullets inside term sections become multi-line items, which is how "no
//! nested lists" is enforced mechanically.

use super::findings::{GlossaryFinding, GlossarySeverity};
use super::model::{
    Entry, GlossaryDocument, ListItem, ProseLine, Section, SectionKind, Vocabulary,
};
use super::source::{SourceLine, trim_white_space};
use super::{codes, identity};

/// A detected ATX heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    /// 1–6.
    pub level: u8,
    /// The raw content after the `#` run and its mandatory space (or the
    /// empty string for a bare heading), before any trimming.
    pub text: String,
}

/// Recognises an ATX heading (A.1): 0–3 leading spaces, a run of 1–6 `#`
/// characters, then a space or end of line. Four or more leading spaces (a
/// leading tab counts as four columns) make the line inert; 7+ `#`
/// characters or `#Term` without a following space are plain text. A
/// trailing `#` run preceded by a space is stripped.
pub fn recognize_heading(line: &str) -> Option<Heading> {
    if columns_of(line) > 3 {
        return None;
    }
    let trimmed_start = line.trim_start_matches(' ');
    let hash_count = trimmed_start.chars().take_while(|&c| c == '#').count();
    if hash_count == 0 || hash_count > 6 {
        return None;
    }
    let rest = &trimmed_start[hash_count..];
    // A space or end of line must follow the `#` run.
    if !rest.is_empty() && !rest.starts_with(' ') {
        return None;
    }
    let text = strip_trailing_hashes(rest).to_string();
    Some(Heading {
        level: hash_count as u8,
        text,
    })
}

/// Strips a trailing `#` run preceded by a space (ATX closing sequence).
fn strip_trailing_hashes(text: &str) -> &str {
    let without_hashes = text.trim_end_matches('#');
    if without_hashes.len() < text.len()
        && (without_hashes.is_empty() || without_hashes.ends_with(' '))
    {
        without_hashes.trim_end_matches(' ')
    } else {
        text
    }
}

/// The indentation of a line in columns: a space is one column, a tab
/// counts as four columns (CommonMark's conservative approximation).
pub fn columns_of(line: &str) -> u32 {
    let mut columns = 0;
    for c in line.chars() {
        match c {
            ' ' => columns += 1,
            '\t' => columns += 4,
            _ => break,
        }
    }
    columns
}

/// The content after the leading whitespace.
fn content_of(line: &str) -> &str {
    line.trim_start_matches([' ', '\t'])
}

/// A bullet line: 0–3 leading spaces, first non-space character is `-`, `*`
/// or `+` followed by whitespace or end of line. Returns the bullet column
/// and the item text: everything after the bullet marker (the bullet
/// character and its one following whitespace character), raw and
/// untrimmed. Keeping the remainder raw is what makes the A.3 empty-old-side
/// case (`-  → Target`) reachable.
pub fn recognize_bullet(line: &str) -> Option<(u32, &str)> {
    let columns = columns_of(line);
    if columns > 3 {
        return None;
    }
    let content = content_of(line);
    let mut chars = content.chars();
    let bullet = chars.next()?;
    if !matches!(bullet, '-' | '*' | '+') {
        return None;
    }
    let after_bullet = chars.as_str();
    // A bullet must be followed by whitespace or end of line.
    if !after_bullet.is_empty() && !after_bullet.starts_with([' ', '\t']) {
        return None;
    }
    // The marker consumes exactly one whitespace character.
    let text = if after_bullet.is_empty() {
        ""
    } else {
        &after_bullet[after_bullet.chars().next().unwrap().len_utf8()..]
    };
    Some((columns, text))
}

/// Fence state for an open fenced code block.
#[derive(Debug, Clone)]
struct OpenFence {
    fence_char: char,
    length: usize,
    /// 1-based line of the opening fence (for the `UNCLOSED_FENCE` finding).
    line: u32,
}

/// Detects an opening fence line (CommonMark semantics, A.1): ≤3
/// leading spaces, a run of ≥3 backticks or tildes, an info string allowed
/// on the opening fence (backtick fences' info string must not contain
/// backticks).
fn recognize_opening_fence(line: &str) -> Option<(char, usize)> {
    if columns_of(line) > 3 {
        return None;
    }
    let content = content_of(line);
    let fence_char = content.chars().next()?;
    if fence_char != '`' && fence_char != '~' {
        return None;
    }
    let length = content.chars().take_while(|&c| c == fence_char).count();
    if length < 3 {
        return None;
    }
    let info = &content[length..];
    if fence_char == '`' && info.contains('`') {
        return None;
    }
    Some((fence_char, length))
}

/// Whether the line closes the given fence: same character, a run at least
/// as long as the opening fence, ≤3 leading spaces, no info string.
fn closes_fence(line: &str, fence: &OpenFence) -> bool {
    if columns_of(line) > 3 {
        return false;
    }
    let content = content_of(line);
    let run = content
        .chars()
        .take_while(|&c| c == fence.fence_char)
        .count();
    run >= fence.length && content[run..].chars().all(|c| c == ' ' || c == '\t')
}

/// Which block new content currently belongs to.
enum Block {
    /// Before the first `##`.
    DocPreamble,
    /// Inside an entry, before its first `###`.
    EntryPreamble(usize),
    /// Inside a section of an entry.
    InSection(usize, usize),
}

/// Tracks an open list item inside a term section or `Related`.
struct OpenItem {
    bullet_column: u32,
    start_line: u32,
    end_line: u32,
    /// The item text so far: the first line's text, then continuation lines
    /// joined with `\n` (verbatim).
    text: String,
    is_multi_line: bool,
}

/// The parser state machine over the source lines.
struct Parser<'a> {
    lines: &'a [SourceLine],
    findings: &'a mut Vec<GlossaryFinding>,
    document: GlossaryDocument,
    block: Block,
    fence: Option<OpenFence>,
    open_item: Option<OpenItem>,
    /// Known-vocabulary sections seen in the current entry (for
    /// `DUPLICATE_SECTION`), keyed by vocabulary name.
    seen_vocabulary: Vec<Vocabulary>,
}

impl<'a> Parser<'a> {
    fn new(lines: &'a [SourceLine], findings: &'a mut Vec<GlossaryFinding>) -> Self {
        Parser {
            lines,
            findings,
            document: GlossaryDocument {
                entries: Vec::new(),
                doc_preamble: Vec::new(),
            },
            block: Block::DocPreamble,
            fence: None,
            open_item: None,
            seen_vocabulary: Vec::new(),
        }
    }

    fn run(mut self) -> GlossaryDocument {
        for line in self.lines {
            self.process_line(line);
        }
        self.close_item();
        if let Some(fence) = &self.fence {
            // An unclosed fence extends to EOF with its contents inert
            // throughout (A.1); parsing continues so all other findings are
            // still reported.
            self.findings.push(GlossaryFinding::new(
                GlossarySeverity::Error,
                codes::UNCLOSED_FENCE,
                "a fenced code block is never closed; its contents to the end of the file are inert",
                super::findings::Location::at(fence.line),
            ));
        }
        self.document
    }

    fn process_line(&mut self, line: &SourceLine) {
        // Fenced code block contents are inert throughout; a fence opened
        // outside a term section stays open across a term section and
        // can only be closed by a valid closing fence.
        if let Some(fence) = self.fence.clone() {
            if closes_fence(&line.text, &fence) {
                self.fence = None;
            } else {
                self.push_prose(line);
            }
            return;
        }

        // Blank lines terminate an open item and carry no content (A.1).
        if is_blank(&line.text) {
            self.close_item();
            return;
        }

        // Inside a term section or `Related` with an open item, any
        // non-blank line indented beyond the item's bullet column is a
        // continuation of it — winning over the indented-code-block rule
        // and over heading recognition (A.1; tabs count as four columns,
        // beyond the column).
        if let Some(item) = &self.open_item
            && columns_of(&line.text) > item.bullet_column
        {
            self.continue_item(line);
            return;
        }

        if let Some(heading) = recognize_heading(&line.text) {
            self.process_heading(&heading, line);
            return;
        }

        if self.in_list_section() {
            self.process_list_section_line(line);
            return;
        }

        // Outside list sections: fences apply (also inside `Related`,
        // Appendix A.1/A.6) and indented code lines are inert.
        if let Some((fence_char, length)) = recognize_opening_fence(&line.text) {
            self.fence = Some(OpenFence {
                fence_char,
                length,
                line: line.number,
            });
            return;
        }
        self.push_prose(line);
    }

    fn process_heading(&mut self, heading: &Heading, line: &SourceLine) {
        match heading.level {
            2 => {
                // An entry begins at a level-2 heading and ends at the next
                // one or the end of the file (A.1).
                self.close_item();
                self.document.entries.push(Entry {
                    canonical_raw: trim_white_space(&heading.text),
                    heading_line: line.number,
                    preamble: Vec::new(),
                    sections: Vec::new(),
                });
                self.block = Block::EntryPreamble(self.document.entries.len() - 1);
                self.seen_vocabulary.clear();
            }
            3 => {
                let entry_index = match self.block {
                    Block::InSection(index, _) | Block::EntryPreamble(index) => Some(index),
                    Block::DocPreamble => None,
                };
                let Some(entry_index) = entry_index else {
                    // An H3 before any entry carries no structural meaning.
                    self.push_prose(line);
                    return;
                };
                self.close_item();
                self.start_section(entry_index, &heading.text, line.number);
            }
            // H1, H4–H6 are preserved prose carrying no structural meaning
            // (A.1): an H1 inside an entry does not end it; an H4+
            // inside a term section does not end the section and carries no
            // `TERM_SECTION_NON_LIST` warning.
            _ => self.push_prose(line),
        }
    }

    fn start_section(&mut self, entry_index: usize, name: &str, line: u32) {
        let name_raw = trim_white_space(name);
        let kind = if let Some(vocabulary) = Vocabulary::from_exact_name(&name_raw) {
            if self.seen_vocabulary.contains(&vocabulary) {
                self.findings.push(GlossaryFinding::new(
                    GlossarySeverity::Error,
                    codes::DUPLICATE_SECTION,
                    format!("two `{}` sections in one entry", vocabulary.name()),
                    super::findings::Location::at(line),
                ));
            } else {
                self.seen_vocabulary.push(vocabulary);
            }
            SectionKind::Known(vocabulary)
        } else if Vocabulary::all().iter().any(|vocabulary| {
            identity::folded_key(&identity::identity_key(vocabulary.name()))
                == identity::folded_key(&identity::identity_key(&name_raw))
        }) {
            // Case-insensitive vocabulary match but not exact: a warning,
            // and the section is treated as unknown (A.2).
            self.findings.push(GlossaryFinding::new(
                GlossarySeverity::Warning,
                codes::SECTION_CASE_NEAR_MISS,
                format!(
                    "section name `{name_raw}` matches a vocabulary name only case-insensitively; it is treated as an unknown section"
                ),
                super::findings::Location::at(line),
            ));
            SectionKind::NearMiss
        } else {
            SectionKind::Unknown
        };
        self.document.entries[entry_index].sections.push(Section {
            name_raw,
            kind,
            items: Vec::new(),
            prose: Vec::new(),
            start_line: line,
        });
        self.block = Block::InSection(
            entry_index,
            self.document.entries[entry_index].sections.len() - 1,
        );
    }

    /// Whether the current section parses unordered list items: the three
    /// term sections and `Related` (A.1, A.6).
    fn in_list_section(&self) -> bool {
        match &self.block {
            Block::InSection(entry_index, section_index) => {
                matches!(
                    self.document.entries[*entry_index].sections[*section_index].kind,
                    SectionKind::Known(
                        Vocabulary::Aliases
                            | Vocabulary::Deprecated
                            | Vocabulary::Historical
                            | Vocabulary::Related
                    )
                )
            }
            _ => false,
        }
    }

    /// Whether the current section is a known-vocabulary term section — the
    /// scope of the `TERM_SECTION_NON_LIST` warning and the
    /// `MULTILINE_TERM_ITEM` error.
    fn in_known_term_section(&self) -> bool {
        match &self.block {
            Block::InSection(entry_index, section_index) => matches!(
                self.document.entries[*entry_index].sections[*section_index].kind,
                SectionKind::Known(Vocabulary::Aliases)
                    | SectionKind::Known(Vocabulary::Deprecated)
                    | SectionKind::Known(Vocabulary::Historical)
            ),
            _ => false,
        }
    }

    fn process_list_section_line(&mut self, line: &SourceLine) {
        if let Some((bullet_column, text)) = recognize_bullet(&line.text) {
            // A bullet line at an indentation at or below the open item's
            // bullet column starts a new item (Appendix A.1).
            self.close_item();
            self.open_item = Some(OpenItem {
                bullet_column,
                start_line: line.number,
                end_line: line.number,
                text: text.to_string(),
                is_multi_line: false,
            });
            return;
        }
        // Fence semantics still apply in `Related` (A.1) while no
        // item is open; with an open item, the line is non-list content.
        if !self.in_known_term_section()
            && self.open_item.is_none()
            && let Some((fence_char, length)) = recognize_opening_fence(&line.text)
        {
            self.fence = Some(OpenFence {
                fence_char,
                length,
                line: line.number,
            });
            return;
        }
        // Non-list content: warned inside known term sections (A.4 table),
        // preserved as prose everywhere; the open item stays open
        // (Appendix A.1).
        if self.in_known_term_section() {
            self.findings.push(GlossaryFinding::new(
                GlossarySeverity::Warning,
                codes::TERM_SECTION_NON_LIST,
                format!(
                    "non-list content inside a term section is not parsed as terminology: {}",
                    line.text.trim()
                ),
                super::findings::Location::at(line.number),
            ));
        }
        self.push_prose(line);
    }

    fn continue_item(&mut self, line: &SourceLine) {
        let in_term_section = self.in_known_term_section();
        let item = self.open_item.as_mut().expect("open item exists");
        if !item.text.is_empty() {
            item.text.push('\n');
        }
        item.text.push_str(&line.text);
        item.end_line = line.number;
        if !item.is_multi_line {
            item.is_multi_line = true;
            // In term sections a multi-line item is the A.4 error and no
            // term is extracted from it; in `Related` continuations
            // are not errors.
            if in_term_section {
                self.findings.push(GlossaryFinding::new(
                    GlossarySeverity::Error,
                    codes::MULTILINE_TERM_ITEM,
                    "a term item spans multiple lines; no term is parsed from it",
                    super::findings::Location::at(item.start_line),
                ));
            }
        }
    }

    /// Closes the open item, if any, into its section.
    fn close_item(&mut self) {
        if let Some(item) = self.open_item.take()
            && let Block::InSection(entry_index, section_index) = self.block
        {
            self.document.entries[entry_index].sections[section_index]
                .items
                .push(ListItem {
                    text: item.text,
                    bullet_column: item.bullet_column,
                    start_line: item.start_line,
                    end_line: item.end_line,
                    is_multi_line: item.is_multi_line,
                });
        }
    }

    fn push_prose(&mut self, line: &SourceLine) {
        let prose = ProseLine {
            line: line.number,
            text: line.text.clone(),
        };
        match &mut self.block {
            Block::DocPreamble => self.document.doc_preamble.push(prose),
            Block::EntryPreamble(index) => self.document.entries[*index].preamble.push(prose),
            Block::InSection(entry_index, section_index) => self.document.entries[*entry_index]
                .sections[*section_index]
                .prose
                .push(prose),
        }
    }
}

/// A blank line: only whitespace (by the White_Space property). It
/// terminates an open item and carries no content.
fn is_blank(line: &str) -> bool {
    line.chars().all(super::unicode15::is_unicode_white_space)
}

pub(crate) fn parse(lines: &[SourceLine], findings: &mut Vec<GlossaryFinding>) -> GlossaryDocument {
    Parser::new(lines, findings).run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_recognition_accepts_one_to_six_hashes_with_a_space() {
        for level in 1..=6 {
            let line = format!("{}{} Term", " ".repeat(level.min(3)), "#".repeat(level));
            let heading = recognize_heading(&line).expect("a heading");
            assert_eq!(heading.level, level as u8);
            assert_eq!(heading.text, " Term");
        }
    }

    #[test]
    fn heading_at_end_of_line_without_text() {
        let heading = recognize_heading("###").expect("bare heading");
        assert_eq!(heading.level, 3);
        assert_eq!(heading.text, "");
    }

    #[test]
    fn seven_hashes_are_plain_text() {
        assert!(recognize_heading("####### Term").is_none());
    }

    #[test]
    fn hash_without_following_space_is_plain_text() {
        assert!(recognize_heading("#Term").is_none());
    }

    #[test]
    fn four_leading_spaces_make_the_line_inert() {
        assert!(recognize_heading("    ## Term").is_none());
    }

    #[test]
    fn a_leading_tab_counts_as_four_columns_and_is_inert() {
        assert!(recognize_heading("\t## Term").is_none());
    }

    #[test]
    fn trailing_hash_run_preceded_by_a_space_is_stripped() {
        assert_eq!(recognize_heading("## Term ##").unwrap().text, " Term");
        assert_eq!(recognize_heading("## Term #").unwrap().text, " Term");
        assert_eq!(recognize_heading("## Term#").unwrap().text, " Term#");
    }

    #[test]
    fn setext_underlines_are_not_headings() {
        assert!(recognize_heading("===").is_none());
        assert!(recognize_heading("---").is_none());
    }

    #[test]
    fn bullets_require_a_following_whitespace_or_end_of_line() {
        assert_eq!(recognize_bullet("- Foo"), Some((0, "Foo")));
        assert_eq!(recognize_bullet("* Foo"), Some((0, "Foo")));
        assert_eq!(recognize_bullet("+ Foo"), Some((0, "Foo")));
        assert_eq!(recognize_bullet("-"), Some((0, "")));
        assert_eq!(recognize_bullet("- "), Some((0, "")));
        // The marker consumes exactly one whitespace character; the rest
        // stays raw (untrimmed item text).
        assert_eq!(recognize_bullet("-  Foo"), Some((0, " Foo")));
        assert_eq!(recognize_bullet("  - Foo"), Some((2, "Foo")));
        assert_eq!(recognize_bullet("-Foo"), None, "no whitespace after bullet");
        assert_eq!(recognize_bullet("    - Foo"), None, "four spaces inert");
        assert_eq!(recognize_bullet("\t- Foo"), None, "tab counts four columns");
    }

    #[test]
    fn fence_recognition() {
        assert_eq!(recognize_opening_fence("```rust"), Some(('`', 3)));
        assert_eq!(recognize_opening_fence("~~~"), Some(('~', 3)));
        assert_eq!(recognize_opening_fence("````"), Some(('`', 4)));
        assert_eq!(recognize_opening_fence("``"), None, "too short");
        assert_eq!(
            recognize_opening_fence("`` ` info"),
            None,
            "backtick in info string"
        );
        assert_eq!(
            recognize_opening_fence("~~~ ``` "),
            Some(('~', 3)),
            "tildes allow anything"
        );
    }

    #[test]
    fn closing_fence_requires_same_char_and_length_and_no_info() {
        let fence = OpenFence {
            fence_char: '`',
            length: 3,
            line: 1,
        };
        assert!(closes_fence("```", &fence));
        assert!(closes_fence("`````", &fence));
        assert!(closes_fence("  ```  ", &fence));
        assert!(!closes_fence("~~~", &fence), "different character");
        assert!(!closes_fence("``", &fence), "too short");
        assert!(!closes_fence("``` rust", &fence), "info string not allowed");
        assert!(!closes_fence("    ```", &fence), "too deep");
    }
}
