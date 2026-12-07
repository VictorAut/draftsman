#!/usr/bin/env python3
"""Generates the vendored Unicode 15.0 tables for glossary identity.

Downloads the pinned UCD 15.0.0 files and emits two Rust modules:

- ``white_space.rs`` — the ``White_Space`` property from ``PropList.txt``
  as ``is_unicode_white_space(char) -> bool``;
- ``case_folding.rs`` — simple case folding (statuses C and S) from
  ``CaseFolding.txt`` as ``simple_case_fold(&str) -> String``.

The generated tables are committed; this script exists for regeneration
under the version-lock rule (A.4's version pinning): bumping the Unicode pin
requires
regenerating both tables in lockstep with the NFC crate. It is not run at
build time (no build.rs, no network at build).

Usage: python3 gen_unicode_tables.py [OUTPUT_DIRECTORY]
"""

from __future__ import annotations

import sys
import urllib.request

UCD_BASE = "https://www.unicode.org/Public/15.0.0/ucd/"
PROPLIST_URL = UCD_BASE + "PropList.txt"
CASEFOLDING_URL = UCD_BASE + "CaseFolding.txt"

# The expected UCD version, asserted against the files' own headers so the
# tables can never silently drift to another Unicode version.
EXPECTED_VERSION = "15.0.0"

HEADER = """\
//! Generated from {source} (Unicode {version}) by
//! `gen_unicode_tables.py`. Do not edit by hand: regenerate under the
//! version-lock rule instead (the pin-assertion test on
//! `UNICODE_VERSION` forces the tables to match the NFC crate's Unicode
//! version).
"""


def fetch(url: str) -> str:
    with urllib.request.urlopen(url) as response:  # noqa: S310 - pinned UCD host
        return response.read().decode("utf-8")


def assert_version(text: str, source: str) -> None:
    # The first line names the file with its version, e.g.
    # `# PropList-15.0.0.txt`.
    first = text.splitlines()[0] if text.splitlines() else ""
    if EXPECTED_VERSION not in first:
        raise SystemExit(f"{source} is not Unicode {EXPECTED_VERSION}: {first!r}")


def parse_code_points(field: str) -> list[int]:
    """Parses a UCD code-point field: a single point or a `First..Last` range."""
    if ".." in field:
        first, last = field.split("..")
        return list(range(int(first, 16), int(last, 16) + 1))
    return [int(field, 16)]


def parse_white_space(text: str) -> list[tuple[int, int]]:
    """Extracts the `White_Space` property ranges from PropList.txt.

    `White_Space` is a unique property name in PropList.txt, so matching the
    property field is sufficient without section tracking.
    """
    ranges: list[tuple[int, int]] = []
    for line in text.splitlines():
        stripped = line.split("#", 1)[0].strip()
        if not stripped:
            continue
        parts = stripped.split(";")
        if len(parts) < 2 or parts[1].strip() != "White_Space":
            continue
        points = parse_code_points(parts[0].strip())
        start = points[0]
        # Contiguous entries merge into one range.
        if ranges and ranges[-1][1] + 1 == start:
            start = ranges.pop()[0]
        ranges.append((start, points[-1]))
    return ranges


def parse_case_folding(text: str) -> list[tuple[int, list[int]]]:
    """Extracts simple case folding (statuses C and S) from CaseFolding.txt."""
    mappings: list[tuple[int, list[int]]] = []
    for line in text.splitlines():
        stripped = line.split("#", 1)[0].strip()
        if not stripped:
            continue
        parts = [p.strip() for p in stripped.split(";")]
        if len(parts) < 4 or parts[1] not in ("C", "S"):
            continue
        code = int(parts[0], 16)
        mapping = [int(p, 16) for p in parts[2].split()]
        mappings.append((code, mapping))
    return mappings


def emit_white_space(ranges: list[tuple[int, int]], version: str, path: str) -> None:
    lines = [
        HEADER.format(source="PropList.txt", version=version),
        f"//! Source property: `White_Space`, Unicode {version}.",
        "",
        "/// The `White_Space` property ranges, ascending and non-overlapping.",
        f"const RANGES: [(u32, u32); {len(ranges)}] = [",
    ]
    for start, end in ranges:
        lines.append(f"    (0x{start:04X}, 0x{end:04X}),")
    lines += [
        "];",
        "",
        "/// Whether `c` has the Unicode `White_Space` property (Unicode",
        f"/// {version}). The identity pipeline uses this instead of",
        "/// `char::is_whitespace`, whose tables follow the Rust toolchain",
        "/// version and are therefore not pinnable.",
        "pub fn is_unicode_white_space(c: char) -> bool {",
        "    let point = c as u32;",
        "    RANGES.iter().any(|&(start, end)| point >= start && point <= end)",
        "}",
        "",
    ]
    with open(path, "w", encoding="utf-8") as handle:
        handle.write("\n".join(lines))


def emit_case_folding(mappings: list[tuple[int, list[int]]], version: str, path: str) -> None:
    lines = [
        HEADER.format(source="CaseFolding.txt", version=version),
        "//!",
        "//! Simple case folding only (statuses C and S); full folding (F) is",
        "//! not part of the identity pipeline.",
        "",
        "/// Simple case folding: code point to folded code points (statuses C",
        "/// and S), ascending by code point. A `static` because the table is",
        "/// large.",
        f"static FOLDINGS: [(u32, &[u32]); {len(mappings)}] = [",
    ]
    for code, mapping in mappings:
        points = ", ".join(f"0x{p:04X}" for p in mapping)
        lines.append(f"    (0x{code:04X}, &[{points}]),")
    lines += [
        "];",
        "",
        "/// Unicode simple case folding of `text`, character by character",
        f"/// (statuses C and S, Unicode {version}). Characters without a",
        "/// mapping pass through unchanged.",
        "pub fn simple_case_fold(text: &str) -> String {",
        "    let mut folded = String::with_capacity(text.len());",
        "    for c in text.chars() {",
        "        match FOLDINGS.binary_search_by(|probe| probe.0.cmp(&(c as u32))) {",
        "            Ok(index) => {",
        "                for point in FOLDINGS[index].1 {",
        "                    folded.push(char::from_u32(*point).expect(\"table points are valid\"));",
        "                }",
        "            }",
        "            Err(_) => folded.push(c),",
        "        }",
        "    }",
        "    folded",
        "}",
        "",
    ]
    with open(path, "w", encoding="utf-8") as handle:
        handle.write("\n".join(lines))


def main() -> None:
    out_dir = sys.argv[1] if len(sys.argv) > 1 else "."
    prop_list = fetch(PROPLIST_URL)
    case_folding = fetch(CASEFOLDING_URL)
    assert_version(prop_list, "PropList.txt")
    assert_version(case_folding, "CaseFolding.txt")
    emit_white_space(parse_white_space(prop_list), EXPECTED_VERSION, out_dir + "/white_space.rs")
    emit_case_folding(parse_case_folding(case_folding), EXPECTED_VERSION, out_dir + "/case_folding.rs")
    print(f"generated white_space.rs and case_folding.rs (Unicode {EXPECTED_VERSION}) in {out_dir}")


if __name__ == "__main__":
    main()
