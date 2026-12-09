//! The Vale rule generator (§13.4): the content side of the generation
//! engine's provider seam (§11.8 step 4). From the parsed glossary document
//! it derives the emittable entries — deprecated terminology only — and
//! plans the two fixed-name rule files of the `Draftsman` style directory,
//! `DeprecatedSubstitution.yml` and `DeprecatedExistence.yml`, each holding
//! exactly one rule that carries every emittable term of its kind. A kind's
//! file is planned only when at least one emittable entry of that kind
//! exists.
//!
//! Construction (§13.4): the match side of every entry is built from the
//! deprecated term's normalised identity — boundary assertions on exactly
//! the edges whose character is an ASCII word character, internal
//! whitespace as `\s+`, every ASCII punctuation character backslash-escaped,
//! characters outside YAML's printable set hex-escaped — and is
//! regex-escaped *before* YAML single-quote serialisation. The
//! replacement-value side is the resolved canonical heading text verbatim,
//! never regex-escaped. Both kinds are `suggestion`-level and
//! case-sensitive; the substitution rule sets `nonword: true`, the
//! existence rule uses Vale's `raw` construction with a single alternation
//! entry (multiple `raw` entries are concatenated by Vale, not alternated).
//!
//! Ordering and deduplication (§11.8, §13.4): all emittable entries are
//! ordered by the normative four-level key — the deprecated term's
//! normalised identity, the replacement part's identity, the original text
//! bytes, emission order — and identical emitted entries are then
//! deduplicated, keeping the first.
//!
//! The YAML is emitted by hand-rolled string building (§11.8's canonical
//! serialisation binds the bytes) so the layout is exactly the pinned one:
//! fixed key order, two-space indent, single-quoted scalars with internal
//! single quotes doubled, LF-only, UTF-8, one trailing LF.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use draftsman_core::glossary::{
    DeprecatedDeclaration, GlossaryDocument, IdentityKey, extract, identity_key,
};

use crate::generate::provider::PlannedArtefact;

/// The fixed rule-file names inside the `Draftsman` style directory
/// (§13.4): the rule's identity is the file name, and the fixed identifiers
/// `Draftsman.DeprecatedSubstitution` / `Draftsman.DeprecatedExistence` are
/// stable across versions.
const SUBSTITUTION_FILE: &str = "DeprecatedSubstitution.yml";
const EXISTENCE_FILE: &str = "DeprecatedExistence.yml";

/// The fixed message templates (§13.4). For the substitution message the
/// first `%s` is bound by Vale to the swap value — the resolved canonical
/// term's original heading text — and the second to the matched deprecated
/// text; the existence message's single `%s` shows the matched deprecated
/// term.
const SUBSTITUTION_MESSAGE: &str = "Use the canonical term %s instead of the deprecated term %s.";
const EXISTENCE_MESSAGE: &str =
    "The term %s is deprecated; consult the glossary for current terminology.";

/// One emittable rule entry (§13.4): a substitution swap entry or an
/// existence alternation member, carrying the normative ordering keys of
/// §11.8's rule-entry sort.
struct RuleEntry {
    /// Sort key 1: the deprecated term's normalised identity.
    deprecated_identity: String,
    /// Sort key 2: the replacement part's identity; an existence entry has
    /// no replacement part and sorts as the empty string.
    replacement_identity: String,
    /// Sort key 3: the declared deprecated term's verbatim trimmed text.
    declared_text: String,
    /// Sort key 4: emission order (document order of the declaring item).
    order: usize,
    kind: EntryKind,
}

enum EntryKind {
    /// A `swap` entry: the match pattern built from the deprecated
    /// identity, and the resolved canonical heading text verbatim.
    Substitution { pattern: String, value: String },
    /// An existence alternation member: the match pattern.
    Existence { pattern: String },
}

impl RuleEntry {
    /// The emitted content that decides deduplication (§13.4: identical
    /// duplicate rule entries are emitted once): for a substitution entry
    /// the (swap key, swap value) pair, for an existence entry the
    /// pattern.
    fn emitted_identity(&self) -> (u8, String, String) {
        match &self.kind {
            EntryKind::Substitution { pattern, value } => (0, pattern.clone(), value.clone()),
            EntryKind::Existence { pattern } => (1, pattern.clone(), String::new()),
        }
    }
}

/// The shipped rule-content provider: a pure, deterministic function of the
/// parsed glossary document (§11.8 step 4).
#[derive(Debug, Clone, Copy, Default)]
pub struct ValeRuleProvider;

impl ValeRuleProvider {
    /// The rule-content plan: a pure, deterministic function of the parsed
    /// glossary document returning the intended artefact set (possibly
    /// empty). The returned artefacts are all of manifest kind `vale-rule`;
    /// the `kind` field is carried by the engine, not the provider.
    pub fn plan(&self, glossary: &GlossaryDocument) -> Vec<PlannedArtefact> {
        let entries = ordered_unique_entries(derive_entries(glossary));
        let mut substitution = Vec::new();
        let mut existence = Vec::new();
        for entry in &entries {
            match entry.kind {
                EntryKind::Substitution { .. } => substitution.push(entry),
                EntryKind::Existence { .. } => existence.push(entry),
            }
        }
        // A kind's file is planned only when at least one emittable entry
        // of that kind exists (§13.4); the plan order follows the fixed
        // file naming of §13.4.
        let mut planned = Vec::new();
        if !substitution.is_empty() {
            planned.push(PlannedArtefact {
                relative_path: SUBSTITUTION_FILE.to_string(),
                content: emit_substitution_file(&substitution),
            });
        }
        if !existence.is_empty() {
            planned.push(PlannedArtefact {
                relative_path: EXISTENCE_FILE.to_string(),
                content: emit_existence_file(&existence),
            });
        }
        planned
    }
}

/// Derives the emittable entries from the parsed document (§13.4): a
/// canonical term, an accepted alias or a historical term never generates a
/// rule; a deprecated declaration without a replacement contributes an
/// existence entry, and one with a replacement contributes a substitution
/// entry — unless the resolved canonical heading text cannot be emitted as
/// a swap value (a `$` or `|`, which Vale reads as expansion/alternation,
/// or a character outside YAML's printable set), in which case the term
/// still contributes an existence entry so the deprecated term remains
/// flagged. Identity collisions with accepted aliases or historical terms
/// (the warning-level A.4 collisions) generate normally: no suppression.
///
/// The provider runs only after the glossary validation aborted on every
/// error-severity finding (§11.8 steps 3–4), so replacement resolution
/// cannot fail in a valid glossary; an unreachable failure panics rather
/// than silently dropping a rule.
fn derive_entries(glossary: &GlossaryDocument) -> Vec<RuleEntry> {
    // The canonical index: each entry's normalised identity maps to its
    // original heading text, verbatim and un-normalised (§13.4).
    let canonical_index: HashMap<String, String> = glossary
        .entries
        .iter()
        .map(|entry| {
            (
                identity_key(&entry.canonical_raw).0,
                entry.canonical_raw.clone(),
            )
        })
        .collect();

    let mut entries = Vec::new();
    for (order, declaration) in extract(glossary)
        .deprecated_declarations
        .into_iter()
        .enumerate()
    {
        let old_key = identity_key(&declaration.declared);
        let entry = match &declaration.replacement {
            None => existence_entry(&old_key, &declaration, order),
            Some(replacement) => {
                let replacement_key = identity_key(replacement);
                let Some(canonical_raw) = canonical_index.get(&replacement_key.0) else {
                    panic!(
                        "internal error: the replacement `{replacement}` of the deprecated term `{}` does not resolve to a canonical term",
                        declaration.declared
                    );
                };
                if canonical_raw.contains('$')
                    || canonical_raw.contains('|')
                    || canonical_raw.chars().any(|c| !is_yaml_printable(c))
                {
                    existence_entry(&old_key, &declaration, order)
                } else {
                    RuleEntry {
                        deprecated_identity: old_key.0.clone(),
                        replacement_identity: replacement_key.0,
                        declared_text: declaration.declared.clone(),
                        order,
                        kind: EntryKind::Substitution {
                            pattern: match_pattern(&old_key),
                            value: canonical_raw.clone(),
                        },
                    }
                }
            }
        };
        entries.push(entry);
    }
    entries
}

/// The existence entry a deprecated term contributes when it has no
/// replacement, or when its replacement cannot be emitted as a swap value.
fn existence_entry(
    old_key: &IdentityKey,
    declaration: &DeprecatedDeclaration,
    order: usize,
) -> RuleEntry {
    RuleEntry {
        deprecated_identity: old_key.0.clone(),
        replacement_identity: String::new(),
        declared_text: declaration.declared.clone(),
        order,
        kind: EntryKind::Existence {
            pattern: match_pattern(old_key),
        },
    }
}

/// Orders the entries by the normative four-level key (§11.8: the
/// deprecated term's normalised identity, then the replacement part's
/// identity, then the original text bytes, then emission order) and
/// deduplicates identical emitted entries, keeping the first. In a valid
/// glossary the first key is unique after dedup; the remaining keys are
/// defensive determinism.
fn ordered_unique_entries(mut entries: Vec<RuleEntry>) -> Vec<RuleEntry> {
    entries.sort_by(|left, right| {
        left.deprecated_identity
            .cmp(&right.deprecated_identity)
            .then_with(|| left.replacement_identity.cmp(&right.replacement_identity))
            .then_with(|| left.declared_text.cmp(&right.declared_text))
            .then_with(|| left.order.cmp(&right.order))
    });
    let mut seen = HashSet::with_capacity(entries.len());
    let mut unique = Vec::with_capacity(entries.len());
    for entry in entries {
        if seen.insert(entry.emitted_identity()) {
            unique.push(entry);
        }
    }
    unique
}

/// Builds a term's match pattern from its normalised identity (§13.4):
/// coverage follows the glossary's own identity semantics, so edges,
/// whitespace and characters are all judged on the identity, and the
/// original spelling of the term never reaches the match side. The regex
/// escaping runs before any YAML quoting.
fn match_pattern(identity: &IdentityKey) -> String {
    let chars: Vec<char> = identity.0.chars().collect();
    let mut pattern = String::with_capacity(identity.0.len() + 8);
    if chars.first().is_some_and(|&c| is_ascii_word_char(c)) {
        pattern.push_str("\\b");
    }
    for &c in &chars {
        match c {
            // The only whitespace an identity can contain (internal
            // whitespace runs are collapsed to U+0020) matches any
            // whitespace run, so a phrase wrapped across a line break is
            // still matched (§13.4).
            ' ' => pattern.push_str("\\s+"),
            // Every ASCII punctuation character is backslash-escaped, so
            // the pattern is regex-flavour-agnostic and matches literally.
            c if is_ascii_punctuation(c) => {
                pattern.push('\\');
                pattern.push(c);
            }
            // A character outside YAML's printable set (reachable today
            // only as U+007F, since the A.5 constraint excludes C0
            // controls) is hex-escaped so the YAML scalar stays valid.
            c if !is_yaml_printable(c) => {
                if (c as u32) <= 0xFF {
                    let _ = write!(pattern, "\\x{:02X}", c as u32);
                } else {
                    let _ = write!(pattern, "\\x{{{:X}}}", c as u32);
                }
            }
            // ASCII alphanumerics and all other non-ASCII characters are
            // literal.
            c => pattern.push(c),
        }
    }
    if chars.last().is_some_and(|&c| is_ascii_word_char(c)) {
        pattern.push_str("\\b");
    }
    pattern
}

/// The ASCII word characters Vale's `\b` is defined over (§13.4:
/// `[A-Za-z0-9_]`). A term edged by a non-word ASCII character (`C++`) or
/// by a non-ASCII word character (`Café`) gets no assertion on that edge.
fn is_ascii_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The 32 ASCII punctuation characters, every one of which is
/// backslash-escaped on the match side (§13.4), the escape itself being
/// valid in Vale's regex engine.
fn is_ascii_punctuation(c: char) -> bool {
    c.is_ascii_punctuation()
}

/// YAML's printable character set: the characters a single-line
/// single-quoted scalar can carry. On the match side a character outside it
/// is hex-escaped; on the replacement side a canonical heading containing
/// one cannot be emitted as a swap value, so the substitution entry is
/// dropped and the existence entry stands (§13.4).
fn is_yaml_printable(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{85}')
        || ('\u{20}'..='\u{7E}').contains(&c)
        || ('\u{A0}'..='\u{D7FF}').contains(&c)
        || ('\u{E000}'..='\u{FFFD}').contains(&c)
        || ('\u{10000}'..='\u{10FFFF}').contains(&c)
}

/// The single-quoted YAML scalar: the only interpretation inside it is the
/// doubled single quote, so the regex escapes pass through literally and
/// any internal `'` is doubled (§13.4). Applied after regex escaping.
fn single_quoted(text: &str) -> String {
    let mut scalar = String::with_capacity(text.len() + 2);
    scalar.push('\'');
    for c in text.chars() {
        if c == '\'' {
            scalar.push_str("''");
        } else {
            scalar.push(c);
        }
    }
    scalar.push('\'');
    scalar
}

/// Emits `DeprecatedSubstitution.yml`: the substitution rule with every
/// swap entry in the normative order (§13.4, §11.8). `nonword: true`
/// removes Vale's unconditional `\b` wrapping of swap keys, so the
/// generator-written per-edge assertions are the only boundaries.
fn emit_substitution_file(entries: &[&RuleEntry]) -> Vec<u8> {
    let mut lines = vec![
        "extends: substitution".to_string(),
        format!("message: {}", single_quoted(SUBSTITUTION_MESSAGE)),
        "level: suggestion".to_string(),
        "nonword: true".to_string(),
        "swap:".to_string(),
    ];
    for entry in entries {
        let EntryKind::Substitution { pattern, value } = &entry.kind else {
            unreachable!("only substitution entries reach the substitution file");
        };
        // The replacement value is the canonical heading text verbatim,
        // never regex-escaped (§13.4); the quoting layer is its safety
        // treatment.
        lines.push(format!(
            "  {}: {}",
            single_quoted(pattern),
            single_quoted(value)
        ));
    }
    finish_file(lines)
}

/// Emits `DeprecatedExistence.yml`: the existence rule whose single `raw`
/// entry holds one non-capturing alternation of all term patterns
/// (§13.4). `raw` is taken verbatim — boundaries and all — so the file
/// omits `nonword` and the patterns carry their own selective assertions.
fn emit_existence_file(entries: &[&RuleEntry]) -> Vec<u8> {
    let members: Vec<&str> = entries
        .iter()
        .map(|entry| match &entry.kind {
            EntryKind::Existence { pattern } => pattern.as_str(),
            EntryKind::Substitution { .. } => {
                unreachable!("only existence entries reach the existence file")
            }
        })
        .collect();
    let alternation = format!("(?:{})", members.join("|"));
    let lines = vec![
        "extends: existence".to_string(),
        format!("message: {}", single_quoted(EXISTENCE_MESSAGE)),
        "level: suggestion".to_string(),
        "raw:".to_string(),
        format!("  - {}", single_quoted(&alternation)),
    ];
    finish_file(lines)
}

/// Joins the lines with LF and adds the single trailing LF (§11.8's
/// canonical serialisation: LF-only, UTF-8, one trailing newline).
fn finish_file(lines: Vec<String>) -> Vec<u8> {
    let mut text = lines.join("\n");
    text.push('\n');
    text.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftsman_core::glossary::{GlossarySeverity, validate_glossary};

    /// Parses and validates a fixture glossary. Error-severity findings
    /// would abort generation before the provider runs (§11.8 steps 3–4),
    /// so fixtures must be free of them; warning-level findings (the A.4
    /// collisions and duplicate declarations) are valid glossary state the
    /// provider must tolerate.
    fn document(source: &str) -> GlossaryDocument {
        let (document, findings) = validate_glossary(source.as_bytes());
        let document = document.expect("the fixture is valid UTF-8");
        assert!(
            !findings
                .iter()
                .any(|finding| finding.severity == GlossarySeverity::Error),
            "the fixture must have no error findings: {findings:?}"
        );
        document
    }

    fn plan(source: &str) -> Vec<PlannedArtefact> {
        ValeRuleProvider.plan(&document(source))
    }

    fn content_of<'a>(planned: &'a [PlannedArtefact], name: &str) -> &'a [u8] {
        planned
            .iter()
            .find(|artefact| artefact.relative_path == name)
            .map(|artefact| artefact.content.as_slice())
            .unwrap_or_else(|| panic!("no artefact `{name}` was planned"))
    }

    fn text<'a>(planned: &'a [PlannedArtefact], name: &str) -> std::borrow::Cow<'a, str> {
        String::from_utf8_lossy(content_of(planned, name))
    }

    const SUBSTITUTION_ONLY: &str = "\
## API Gateway

### Definition

The front door for HTTP APIs.

### Deprecated

- API Front Door → API Gateway
";

    const SUBSTITUTION_ONLY_YAML: &str = "\
extends: substitution
message: 'Use the canonical term %s instead of the deprecated term %s.'
level: suggestion
nonword: true
swap:
  '\\bAPI\\s+Front\\s+Door\\b': 'API Gateway'
";

    const EXISTENCE_ONLY: &str = "\
## Terminal Mode

### Definition

An old mode.

### Deprecated

- Legacy Mode
";

    const EXISTENCE_ONLY_YAML: &str = "\
extends: existence
message: 'The term %s is deprecated; consult the glossary for current terminology.'
level: suggestion
raw:
  - '(?:\\bLegacy\\s+Mode\\b)'
";

    const MIXED: &str = "\
## API Gateway

### Definition

The front door for HTTP APIs.

### Deprecated

- API Front Door → API Gateway

## Terminal Mode

### Definition

An old mode.

### Deprecated

- Legacy Mode
";

    // --- AC 1: byte-exact fixtures ---

    #[test]
    fn substitution_only_glossary_produces_exact_yaml() {
        let planned = plan(SUBSTITUTION_ONLY);
        assert_eq!(planned.len(), 1, "only the substitution file is planned");
        assert_eq!(
            content_of(&planned, SUBSTITUTION_FILE),
            SUBSTITUTION_ONLY_YAML.as_bytes()
        );
    }

    #[test]
    fn existence_only_glossary_produces_exact_yaml() {
        let planned = plan(EXISTENCE_ONLY);
        assert_eq!(planned.len(), 1, "only the existence file is planned");
        assert_eq!(
            content_of(&planned, EXISTENCE_FILE),
            EXISTENCE_ONLY_YAML.as_bytes()
        );
    }

    #[test]
    fn mixed_glossary_produces_both_files_byte_exact() {
        let planned = plan(MIXED);
        assert_eq!(planned.len(), 2);
        assert_eq!(
            content_of(&planned, SUBSTITUTION_FILE),
            SUBSTITUTION_ONLY_YAML.as_bytes()
        );
        assert_eq!(
            content_of(&planned, EXISTENCE_FILE),
            EXISTENCE_ONLY_YAML.as_bytes()
        );
    }

    #[test]
    fn zero_deprecated_terms_plan_no_artefacts() {
        // Canonical, alias and historical terms never generate rules
        // (§13.4's table).
        let planned = plan(
            "\
## Service Mesh

### Definition

The mesh that governs service-to-service traffic.

### Aliases

- Mesh

### Historical

- Old Mesh
",
        );
        assert!(planned.is_empty(), "zero artefacts planned");
    }

    // --- AC 2: escaping and quoting ---

    #[test]
    fn single_quotes_in_terms_are_escaped_then_doubled() {
        // The regex escape runs first (`\'`), then the YAML layer doubles
        // the quote (`\''`) — the order is normative (§13.4).
        let planned = plan(
            "\
## It Is

### Definition

Text.

### Deprecated

- it's → It Is
",
        );
        assert_eq!(
            text(&planned, SUBSTITUTION_FILE),
            "\
extends: substitution
message: 'Use the canonical term %s instead of the deprecated term %s.'
level: suggestion
nonword: true
swap:
  '\\bit\\''s\\b': 'It Is'
"
        );
    }

    #[test]
    fn all_ascii_punctuation_is_regex_escaped() {
        // Every one of the 32 ASCII punctuation characters is
        // backslash-escaped on the match side, `\_` included; letters and
        // digits are never escaped.
        for c in [
            '!', '"', '#', '$', '%', '&', '\'', '(', ')', '*', '+', ',', '-', '.', '/', ':', ';',
            '<', '=', '>', '?', '@', '[', '\\', ']', '^', '_', '`', '{', '|', '}', '~',
        ] {
            let identity = IdentityKey(format!("x{c}y"));
            let expected = format!("\\bx\\{c}y\\b");
            assert_eq!(match_pattern(&identity), expected, "character {c:?}");
        }
        // A full byte-exact fixture over the whole punctuation set, with
        // the regex escaping applied before the YAML quote doubling.
        let planned = plan(
            "\
## Canonical

### Definition

Text.

### Deprecated

- a!b\"c#d$e%f&g'h(i)j*k+l,m-n.o/p:q;r<s=t>u?v@w[x\\y]z^A_B{C|D}E~F → Canonical
",
        );
        assert_eq!(
            text(&planned, SUBSTITUTION_FILE),
            "\
extends: substitution
message: 'Use the canonical term %s instead of the deprecated term %s.'
level: suggestion
nonword: true
swap:
  '\\ba\\!b\\\"c\\#d\\$e\\%f\\&g\\''h\\(i\\)j\\*k\\+l\\,m\\-n\\.o\\/p\\:q\\;r\\<s\\=t\\>u\\?v\\@w\\[x\\\\y\\]z\\^A\\_B\\{C\\|D\\}E\\~F\\b': 'Canonical'
"
        );
    }

    #[test]
    fn multi_word_whitespace_becomes_s_plus() {
        // Internal whitespace in multi-word terms is `\s+` in both rule
        // kinds (§13.4); the identity collapses whitespace runs first.
        let substitution = plan(
            "\
## API Gateway

### Definition

Text.

### Deprecated

- API   Front Door → API Gateway
",
        );
        assert!(text(&substitution, SUBSTITUTION_FILE).contains("'\\bAPI\\s+Front\\s+Door\\b'"));
        let existence = plan(
            "\
## Legacy

### Definition

Text.

### Deprecated

- Legacy   Mode
",
        );
        assert!(text(&existence, EXISTENCE_FILE).contains("\\bLegacy\\s+Mode\\b"));
    }

    #[test]
    fn non_word_ascii_edge_has_no_assertion() {
        // `C++`: the leading edge is a word character, the trailing edge is
        // not — exactly one assertion (§13.4).
        let planned = plan(
            "\
## Modern

### Definition

Text.

### Deprecated

- C++ → Modern
",
        );
        assert!(text(&planned, SUBSTITUTION_FILE).contains("'\\bC\\+\\+': 'Modern'"));
    }

    #[test]
    fn non_ascii_edge_has_no_assertion() {
        // `Café`: no assertion on the non-ASCII trailing edge; the é is
        // literal (§13.4; the over-match inside longer words is the
        // documented limitation).
        let planned = plan(
            "\
## Coffee

### Definition

Text.

### Deprecated

- Café → Coffee
",
        );
        assert!(text(&planned, SUBSTITUTION_FILE).contains("'\\bCafé': 'Coffee'"));
    }

    #[test]
    fn word_edges_get_assertions() {
        assert_eq!(
            match_pattern(&identity_key("API Gateway")),
            "\\bAPI\\s+Gateway\\b"
        );
        assert_eq!(match_pattern(&identity_key("x")), "\\bx\\b");
    }

    #[test]
    fn dollar_replacement_yields_existence_only() {
        // A `$` in the canonical replacement cannot be a swap value
        // (§13.4); the term contributes an existence entry instead, so only
        // the existence file is planned.
        let planned = plan(
            "\
## Cost$

### Definition

Text.

### Deprecated

- Old Name → Cost$
",
        );
        assert_eq!(planned.len(), 1, "only the existence file is planned");
        assert_eq!(
            text(&planned, EXISTENCE_FILE),
            "\
extends: existence
message: 'The term %s is deprecated; consult the glossary for current terminology.'
level: suggestion
raw:
  - '(?:\\bOld\\s+Name\\b)'
"
        );
    }

    #[test]
    fn pipe_replacement_yields_existence_only() {
        // A `|` in the canonical replacement separates alternatives in
        // Vale's swap-value syntax, so the substitution entry is dropped
        // (§13.4).
        let planned = plan(
            "\
## This|That

### Definition

Text.

### Deprecated

- Old Name → This|That
",
        );
        assert_eq!(planned.len(), 1, "only the existence file is planned");
        assert!(text(&planned, EXISTENCE_FILE).contains("'(?:\\bOld\\s+Name\\b)'"));
    }

    #[test]
    fn replacement_side_is_not_regex_escaped() {
        // The swap value is displayed literally by Vale, so escaping it
        // would corrupt the suggestion; only the match key is escaped
        // (§13.4).
        let planned = plan(
            "\
## Node.js

### Definition

Text.

### Deprecated

- NJS → Node.js
",
        );
        assert!(text(&planned, SUBSTITUTION_FILE).contains("'\\bNJS\\b': 'Node.js'"));
    }

    #[test]
    fn non_yaml_printable_characters_are_hex_escaped() {
        // U+007F (DEL) passes the A.5 constraint (C0 controls only) and is
        // hex-escaped so the YAML scalar stays valid; a value beyond
        // U+00FF would take the braced form.
        assert_eq!(match_pattern(&identity_key("a\u{7F}b")), "\\ba\\x7Fb\\b");
    }

    // --- AC 3: derivation, ordering and dedup ---

    #[test]
    fn only_deprecated_terms_generate_rules() {
        // Canonical, alias and historical terms contribute no entry; only
        // the deprecated declaration does (§13.4's table).
        let planned = plan(
            "\
## Canonical

### Definition

Text.

### Aliases

- Canonical Alias

### Historical

- Canonical Relic

### Deprecated

- The Old One → Canonical
",
        );
        assert_eq!(planned.len(), 1);
        assert_eq!(
            text(&planned, SUBSTITUTION_FILE),
            "\
extends: substitution
message: 'Use the canonical term %s instead of the deprecated term %s.'
level: suggestion
nonword: true
swap:
  '\\bThe\\s+Old\\s+One\\b': 'Canonical'
"
        );
    }

    #[test]
    fn identity_collision_with_alias_still_generates() {
        // The A.4 deprecated-vs-alias collision is a warning; the rule is
        // generated normally, with no suppression (§13.4).
        let planned = plan(
            "\
## Widget

### Definition

A thing.

### Aliases

- Gadget

### Deprecated

- Gadget
",
        );
        assert!(text(&planned, EXISTENCE_FILE).contains("'(?:\\bGadget\\b)'"));
    }

    #[test]
    fn identity_collision_with_historical_still_generates() {
        // The A.4 deprecated-vs-historical collision is a warning; the
        // rule is generated normally (§13.4).
        let planned = plan(
            "\
## Widget

### Definition

A thing.

### Historical

- Gadget

### Deprecated

- Gadget
",
        );
        assert!(text(&planned, EXISTENCE_FILE).contains("'(?:\\bGadget\\b)'"));
    }

    #[test]
    fn replacement_resolves_to_canonical_heading_text_verbatim() {
        // The swap value is the canonical heading text verbatim and
        // un-normalised (§13.4): internal whitespace survives, while the
        // resolution runs on the identity.
        let planned = plan(
            "\
## Foo  Bar

### Definition

Text.

### Deprecated

- The Old Name → Foo  Bar
",
        );
        assert!(
            text(&planned, SUBSTITUTION_FILE).contains("'\\bThe\\s+Old\\s+Name\\b': 'Foo  Bar'")
        );
    }

    #[test]
    fn entries_sorted_by_deprecated_identity() {
        // The swap lines follow the normative order: the deprecated term's
        // normalised identity, byte-wise (§11.8) — document order does not
        // decide.
        let planned = plan(
            "\
## Canonical

### Definition

Text.

### Deprecated

- Zebra Striping → Canonical
- Alpha Code → Canonical
",
        );
        let content = text(&planned, SUBSTITUTION_FILE);
        let alpha = content
            .find("'\\bAlpha\\s+Code\\b'")
            .expect("the Alpha entry");
        let zebra = content
            .find("'\\bZebra\\s+Striping\\b'")
            .expect("the Zebra entry");
        assert!(alpha < zebra, "entries are ordered by identity: {content}");
    }

    #[test]
    fn identical_entries_deduplicated_to_one() {
        // Duplicate deprecated declarations (the warning-level A.4
        // duplicates) emit one entry (§13.4).
        let planned = plan(
            "\
## Canonical

### Definition

Text.

### Deprecated

- Duplicate Term → Canonical
- Duplicate Term → Canonical
",
        );
        let content = text(&planned, SUBSTITUTION_FILE);
        assert_eq!(
            content.matches("'\\bDuplicate\\s+Term\\b'").count(),
            1,
            "one entry survives: {content}"
        );
    }

    #[test]
    fn dedup_survivor_is_first_after_sort() {
        // Two raw spellings sharing one identity and disposition emit
        // identical entries; exactly one survives, deterministically the
        // first after the normative sort (§11.8's tie-break chain).
        let planned = plan(
            "\
## Canonical

### Definition

Text.

### Deprecated

- foo  bar → Canonical
- foo bar → Canonical
",
        );
        let content = text(&planned, SUBSTITUTION_FILE);
        assert_eq!(
            content.matches("'\\bfoo\\s+bar\\b'").count(),
            1,
            "one entry survives: {content}"
        );
    }

    // --- Emission invariants ---

    #[test]
    fn yaml_scalar_doubling_round_trips() {
        // The quoting rule: wrap in single quotes, double every internal
        // single quote (§13.4).
        assert_eq!(single_quoted("plain"), "'plain'");
        assert_eq!(single_quoted("a'b'c"), "'a''b''c'");
        assert_eq!(single_quoted(""), "''");
        // A lone quote is carried doubled inside the delimiters.
        assert_eq!(single_quoted("'"), "''''");
    }

    #[test]
    fn files_end_with_single_trailing_lf() {
        for source in [SUBSTITUTION_ONLY, EXISTENCE_ONLY, MIXED] {
            for artefact in plan(source) {
                let content = String::from_utf8_lossy(&artefact.content).into_owned();
                assert!(content.ends_with('\n'), "{artefact:?}");
                assert!(!content.ends_with("\n\n"), "{artefact:?}");
                assert!(!content.contains('\r'), "{artefact:?}");
            }
        }
    }

    #[test]
    fn provider_is_deterministic() {
        // Identical documents yield identical plans: same order, same
        // bytes (§11.8).
        let first = plan(MIXED);
        let second = plan(MIXED);
        assert_eq!(first, second);
    }
}
