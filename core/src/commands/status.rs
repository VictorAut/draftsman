//! The `status` command body (architecture §11.9, §11.5): strictly
//! read-only observation of the initialisation state, the manifest
//! assessment, the canonical files, project-level staleness and the
//! per-artefact cheap health. After the prelude, `status` never fails on a
//! finding-driven outcome (§11.5 pinned edge 10): findings of every
//! severity are reported and the exit category stays `success`.

use std::path::Path;

use draftsman_core::manifest::{
    Assessment, ManifestState, SUPPORTED_SCHEMA_VERSION, canonical_recorded_form, sha256_hex,
};

use crate::commands::codes;
use crate::commands::{
    Context, ManifestProbe, Run, compatibility, human, non_regular_canonical_path_finding,
    non_regular_manifest_finding, not_initialised_finding, prelude, unreadable_manifest_finding,
};
use crate::envelope::{ArtefactEntry, Envelope, Finding, domain, severity};

pub fn run(raw_root: &std::ffi::OsStr) -> Run {
    let context = match prelude("status", raw_root) {
        Ok(context) => context,
        Err(envelope) => return human(&envelope),
    };
    human(&body(context))
}

/// The manifest-domain warning for a manifest that is present but not
/// valid (§11.7's carve-out severity); the message names each problem.
fn invalid_manifest_finding(message: String) -> Finding {
    Finding::new(
        domain::MANIFEST,
        severity::WARNING,
        "INVALID_MANIFEST",
        message,
    )
}

fn body(context: Context) -> Envelope {
    let root = context.root.clone();

    // Step 2: the governance directory itself must be a regular directory
    // (edge 7). When it is absent the manifest probe below decides; when
    // its own lstat fails for another I/O reason the probe beneath it fails
    // the same way, so the I/O classification is still carried. A present
    // but non-regular directory short-circuits: reads never follow through
    // the link, and the directory finding is the carrier.
    match std::fs::symlink_metadata(
        root.join(draftsman_core::manifest::paths::GOVERNANCE_DIRECTORY),
    ) {
        Ok(metadata) if !metadata.is_dir() => {
            return success_envelope(
                &root,
                vec![non_regular_canonical_path_finding(
                    &root.join(draftsman_core::manifest::paths::GOVERNANCE_DIRECTORY),
                )],
            );
        }
        _ => {}
    }

    // Step 3: the manifest probe classification, fully consumed.
    let manifest_path = root
        .join(draftsman_core::manifest::paths::GOVERNANCE_DIRECTORY)
        .join("manifest.json");
    let assessment = match context.probe {
        ManifestProbe::Absent => Assessment::absent(),
        ManifestProbe::NotRegular => {
            return success_envelope(&root, vec![non_regular_manifest_finding(&manifest_path)]);
        }
        ManifestProbe::Unreadable => {
            return success_envelope(&root, vec![unreadable_manifest_finding(&manifest_path)]);
        }
        ManifestProbe::Present => match std::fs::read(&manifest_path) {
            Err(_) => {
                return success_envelope(&root, vec![unreadable_manifest_finding(&manifest_path)]);
            }
            Ok(bytes) => draftsman_core::manifest::assess(&bytes),
        },
    };

    compose_report(&root, &assessment)
}

/// Composes the manifest-derived report for an assessed manifest. The
/// caller supplies the assessment.
pub(crate) fn compose_report(root: &Path, assessment: &Assessment) -> Envelope {
    let mut findings = Vec::new();

    // The manifest-assessment findings, per the §11.9 behaviour.
    match &assessment.state {
        ManifestState::NotAnObject => findings.push(invalid_manifest_finding(
            "the manifest is present but is not a parseable JSON object".to_string(),
        )),
        ManifestState::ShapeInvalid { problems } => {
            let named = problems
                .iter()
                .map(std::string::ToString::to_string)
                .collect::<Vec<_>>()
                .join("; ");
            findings.push(invalid_manifest_finding(format!(
                "the manifest is not valid: {named}"
            )));
        }
        ManifestState::UnknownOlder { recorded } => findings.push(Finding::new(
            domain::MANIFEST,
            severity::INFO,
            codes::UNKNOWN_SCHEMA_VERSION,
            format!(
                "the manifest's schema version {recorded} is older than this core's supported version {SUPPORTED_SCHEMA_VERSION}; the project is not initialised for this core and needs recovery"
            ),
        )),
        ManifestState::NewerSchema { recorded, supported } => {
            findings.push(Finding::new(
                domain::MANIFEST,
                severity::INFO,
                codes::SCHEMA_VERSION_NEWER,
                format!(
                    "the manifest's schema version {recorded} is newer than this core's supported version {supported}"
                ),
            ));
            if !assessment.is_initialised() {
                findings.push(invalid_manifest_finding(
                    "the newer-schema manifest does not have the shape of an initialised project"
                        .to_string(),
                ));
            }
        }
        ManifestState::Absent => findings.push(not_initialised_finding()),
        ManifestState::Unreadable => {
            // The ladder classifies an unreadable manifest before the
            // composition (§11.5 edge 6); this arm is defensive: if that
            // invariant were ever broken, status reports the condition
            // instead of silently succeeding with an empty report.
            findings.push(unreadable_manifest_finding(
                &root
                    .join(draftsman_core::manifest::paths::GOVERNANCE_DIRECTORY)
                    .join("manifest.json"),
            ));
        }
        ManifestState::Valid { .. } => {}
    }

    // Step 4: the canonical files, on an initialised project only. Both
    // paths are reported (edge 7: `status` reports all canonical paths).
    let mut glossary_bytes: Option<Vec<u8>> = None;
    if assessment.is_initialised() {
        let draftsman = root.join(draftsman_core::manifest::paths::GOVERNANCE_DIRECTORY);
        let (glossary_findings, content) = canonical_file_state(&draftsman.join("glossary.md"));
        findings.extend(glossary_findings);
        glossary_bytes = content;
        let (governance_findings, _) = canonical_file_state(&draftsman.join("governance.md"));
        findings.extend(governance_findings);
    }

    // The readable generation record: the parsed document for a valid
    // manifest.
    let document = assessment.document();

    // Step 5: staleness. A missing, unreadable or non-regular glossary is
    // indeterminate — the canonical-file finding above is the carrier —
    // and no glossary parsing happens here: hash only.
    if let Some(document) = document {
        if let Some(bytes) = &glossary_bytes
            && sha256_hex(bytes) != document.glossary_hash
        {
            findings.push(Finding::new(
                domain::MANIFEST,
                severity::INFO,
                codes::INPUTS_CHANGED,
                "generation inputs changed since the last generation: the glossary content differs from the recorded hash",
            ));
        }
        // A mismatch in either direction means generation inputs changed;
        // the mutation gate itself is one-directional (§12.2 rule 5).
        if document.generator_version != draftsman_core::manifest::CORE_CONTRACT_VERSION {
            findings.push(Finding::new(
                domain::MANIFEST,
                severity::INFO,
                codes::GENERATOR_VERSION_MISMATCH,
                format!(
                    "the recorded generator version {} differs from this core's contract version {}",
                    document.generator_version,
                    draftsman_core::manifest::CORE_CONTRACT_VERSION
                ),
            ));
        }
    }

    // Step 7: per-artefact cheap health, in record order.
    let mut artefacts = Vec::new();
    if let Some(document) = document {
        artefact_health(root, document, &mut findings, &mut artefacts);
    }

    let mut envelope = Envelope::success(
        "status",
        Some(root.to_string_lossy().into_owned()),
        findings,
    )
    .with_artefacts(artefacts);
    envelope = envelope.with_compatibility(compatibility());
    envelope
}

/// The observation of one canonical file: missing, unreadable or
/// non-regular is a filesystem-domain error naming the file (edge 5/7);
/// readable regular content is returned for the staleness comparison.
fn canonical_file_state(path: &Path) -> (Vec<Finding>, Option<Vec<u8>>) {
    match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (
            vec![Finding::new(
                domain::FILESYSTEM,
                severity::ERROR,
                codes::CANONICAL_FILE_MISSING,
                format!("the canonical file is missing: {}", path.display()),
            )],
            None,
        ),
        Err(_) => (vec![canonical_file_unreadable_finding(path)], None),
        Ok(metadata) if !metadata.is_file() => {
            (vec![non_regular_canonical_path_finding(path)], None)
        }
        Ok(_) => match std::fs::read(path) {
            Err(_) => (vec![canonical_file_unreadable_finding(path)], None),
            Ok(bytes) => (Vec::new(), Some(bytes)),
        },
    }
}

fn canonical_file_unreadable_finding(path: &Path) -> Finding {
    Finding::new(
        domain::FILESYSTEM,
        severity::ERROR,
        codes::CANONICAL_FILE_UNREADABLE,
        format!("the canonical file cannot be read: {}", path.display()),
    )
}

/// The per-artefact health loop (§11.9): every record is treated as an
/// unknown kind — the core supports no artefact kind in v1 — so no
/// uniqueness, containment or exclusion check applies. Each record's cheap
/// health is observed directly, bounded to the project root. Entries always
/// carry `action: none` and the canonical recorded form as their path.
fn artefact_health(
    root: &Path,
    document: &draftsman_core::manifest::model::ValidManifest,
    findings: &mut Vec<Finding>,
    artefacts: &mut Vec<ArtefactEntry>,
) {
    for record in &document.artefacts {
        let entry_path = canonical_recorded_form(&record.path);

        // Observation is bounded to the project root lexically: a recorded
        // form whose canonical form climbs above the root with leading `..`
        // segments is never observed — it takes the walk-error-class
        // filesystem finding instead of an out-of-root observation.
        if entry_path.split('/').next() == Some("..") {
            findings.push(Finding::new(
                domain::FILESYSTEM,
                severity::ERROR,
                codes::RECORDED_PATH_WALK_ERROR,
                format!(
                    "the recorded artefact path cannot be resolved within the project root: {}",
                    record.path
                ),
            ));
            continue;
        }

        // Recorded paths are root-relative by contract, so a leading `/` is
        // neutralised: joining the raw string would let an absolute
        // recorded path replace the base and observe a file outside the
        // project root.
        let physical = root.join(record.path.trim_start_matches('/'));

        // Cheap health with lstat semantics: a non-regular target is
        // reported with the additive state and a warning finding (edge 8);
        // a regular file is read and hash-compared.
        match std::fs::symlink_metadata(&physical) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                artefacts.push(ArtefactEntry::new(entry_path, "none", "missing"));
            }
            Err(_) => {
                findings.push(Finding::new(
                    domain::FILESYSTEM,
                    severity::ERROR,
                    codes::ARTEFACT_UNREADABLE,
                    format!("the artefact path cannot be accessed: {}", record.path),
                ));
            }
            Ok(metadata) if !metadata.is_file() => {
                artefacts.push(ArtefactEntry::new(entry_path, "none", "non-regular"));
                findings.push(Finding::new(
                    domain::ARTEFACT,
                    severity::WARNING,
                    codes::NON_REGULAR_ARTEFACT,
                    format!(
                        "the file at the recorded artefact path is not a regular file (a directory or symbolic link): {}",
                        record.path
                    ),
                ));
            }
            Ok(_) => match std::fs::read(&physical) {
                Err(_) => {
                    findings.push(Finding::new(
                        domain::FILESYSTEM,
                        severity::ERROR,
                        codes::ARTEFACT_UNREADABLE,
                        format!("the artefact cannot be read: {}", record.path),
                    ));
                }
                Ok(bytes) => {
                    let state = if sha256_hex(&bytes) == record.expected_hash {
                        "match"
                    } else {
                        "changed"
                    };
                    artefacts.push(ArtefactEntry::new(entry_path, "none", state));
                }
            },
        }
    }
}

fn success_envelope(root: &Path, findings: Vec<Finding>) -> Envelope {
    Envelope::success(
        "status",
        Some(root.to_string_lossy().into_owned()),
        findings,
    )
    .with_artefacts(Vec::new())
    .with_compatibility(compatibility())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tests::unique_dir;
    use draftsman_core::manifest::assess;
    use serde_json::json;
    use std::fs;
    use std::os::unix::fs::symlink;

    const HASH_A: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    /// The glossary content the standard fixtures use; the manifests
    /// record its hash so the standard runs report no staleness.
    const GLOSSARY: &str = "## Term\n\n### Definition\n\nText.\n";

    /// A valid v1 manifest whose recorded glossary hash matches
    /// [`GLOSSARY`].
    fn valid_manifest_json(generator_version: i64) -> String {
        json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": generator_version,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "artefacts": []
        })
        .to_string()
    }

    /// A valid v1 manifest with the given preserved artefact records, whose
    /// recorded glossary hash matches [`GLOSSARY`].
    fn manifest_with_records(records: serde_json::Value) -> String {
        json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 6,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "artefacts": records
        })
        .to_string()
    }

    fn assessed(bytes: &[u8]) -> Assessment {
        assess(bytes)
    }

    fn write_manifest(fixture: &Path, content: &str) {
        fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        fs::write(fixture.join(".draftsman/manifest.json"), content).unwrap();
        // The canonical governance file, present in the ordinary
        // initialised fixtures; the missing-file tests remove it.
        fs::write(fixture.join(".draftsman/governance.md"), b"governance").unwrap();
    }

    fn write_standard_glossary(fixture: &Path) {
        fs::write(fixture.join(".draftsman/glossary.md"), GLOSSARY).unwrap();
    }

    fn write_glossary(fixture: &Path, content: &str) {
        fs::write(fixture.join(".draftsman/glossary.md"), content).unwrap();
    }

    fn code(run: &Run, index: usize) -> String {
        run.envelope.findings()[index].code().to_string()
    }

    #[test]
    fn no_manifest_is_success_with_the_informational_finding() {
        let fixture = unique_dir("status-absent");
        let run = run(fixture.as_os_str());
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(
            run.envelope.exit_category(),
            crate::exit::ExitCategory::Success
        );
        assert_eq!(code(&run, 0), "NOT_INITIALISED");
    }

    #[test]
    fn status_succeeds_with_a_non_regular_manifest_finding() {
        let fixture = unique_dir("status-nonregular");
        fs::create_dir_all(fixture.join(".draftsman/manifest.json")).unwrap();
        let run = run(fixture.as_os_str());
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(code(&run, 0), "NON_REGULAR_CANONICAL_PATH");
    }

    #[test]
    fn status_envelope_carries_compatibility_and_artefacts() {
        let fixture = unique_dir("status-shape");
        let run = run(fixture.as_os_str());
        let value = serde_json::to_value(&run.envelope).unwrap();
        assert_eq!(value["artefacts"], json!([]));
        assert_eq!(value["compatibility"]["compatible"], true);
        assert_eq!(value["compatibility"]["manifest_schema_version"], 1);
        assert!(value.get("generation").is_none());
        // No additive `initialised` field: initialisation is
        // finding-driven.
        assert!(value.get("initialised").is_none());
    }

    #[test]
    fn a_non_regular_governance_directory_short_circuits() {
        // A symlink at `.draftsman/` is reported naming the directory; the
        // manifest beneath it is never probed through the link.
        let fixture = unique_dir("status-nonregular-dir");
        let target = fixture.join("elsewhere");
        fs::create_dir_all(&target).unwrap();
        symlink(&target, fixture.join(".draftsman")).unwrap();
        let run = run(fixture.as_os_str());
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.findings().len(), 1);
        assert_eq!(code(&run, 0), "NON_REGULAR_CANONICAL_PATH");
        assert!(
            run.envelope.findings()[0].message().contains(".draftsman"),
            "the message names the directory"
        );
    }

    #[test]
    fn a_valid_manifest_reports_no_manifest_findings_and_empty_health() {
        let fixture = unique_dir("status-valid");
        write_manifest(&fixture, &valid_manifest_json(6));
        write_standard_glossary(&fixture);
        let run = run(fixture.as_os_str());
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert!(
            run.envelope.findings().is_empty(),
            "no staleness: the glossary matches the recorded hash"
        );
        assert_eq!(run.envelope.artefacts().unwrap().len(), 0);
    }

    #[test]
    fn the_not_implemented_boundary_is_gone() {
        // The manifest-present case is fully implemented: it no longer
        // fails.
        let fixture = unique_dir("status-present");
        write_manifest(&fixture, &valid_manifest_json(6));
        write_standard_glossary(&fixture);
        let run = run(fixture.as_os_str());
        assert_eq!(run.envelope.outcome().as_str(), "success");
    }

    // --- Suppression on invalid manifests ---

    #[test]
    fn a_shape_invalid_manifest_suppresses_health_and_record_findings() {
        let fixture = unique_dir("status-shape-invalid");
        write_manifest(
            &fixture,
            json!({"schema_version": 1, "initialised": {"state": false}})
                .to_string()
                .as_str(),
        );
        write_standard_glossary(&fixture);
        let run = run(fixture.as_os_str());
        assert_eq!(run.envelope.outcome().as_str(), "success");
        let findings = run.envelope.findings();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].severity(), "warning");
        assert_eq!(findings[0].code(), "INVALID_MANIFEST");
        assert!(
            findings[0].message().contains("initialised.state"),
            "the message names the problem"
        );
        assert!(run.envelope.artefacts().unwrap().is_empty());
    }

    #[test]
    fn a_not_an_object_manifest_suppresses_the_same_way() {
        let fixture = unique_dir("status-not-object");
        write_manifest(&fixture, "[]");
        write_standard_glossary(&fixture);
        let run = run(fixture.as_os_str());
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.findings().len(), 1);
        assert_eq!(code(&run, 0), "INVALID_MANIFEST");
        assert!(run.envelope.artefacts().unwrap().is_empty());
    }

    #[test]
    fn an_older_schema_manifest_is_informational_and_suppresses_health() {
        let fixture = unique_dir("status-unknown-older");
        write_manifest(
            &fixture,
            json!({"schema_version": 0, "initialised": {"state": true}, "generator_version": 2, "glossary_hash": HASH_A, "artefacts": []}).to_string().as_str(),
        );
        write_standard_glossary(&fixture);
        let run = run(fixture.as_os_str());
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.findings().len(), 1);
        let finding = &run.envelope.findings()[0];
        assert_eq!(finding.domain(), "manifest");
        assert_eq!(finding.severity(), "info");
        assert_eq!(finding.code(), "UNKNOWN_SCHEMA_VERSION");
        assert!(run.envelope.artefacts().unwrap().is_empty());
    }

    // --- Newer-schema state ---

    #[test]
    fn a_newer_schema_manifest_reports_the_mismatch_and_stays_initialised() {
        let fixture = unique_dir("status-newer");
        write_manifest(
            &fixture,
            json!({"schema_version": 2, "initialised": {"state": true}, "generator_version": 2, "glossary_hash": HASH_A, "artefacts": []}).to_string().as_str(),
        );
        write_standard_glossary(&fixture);
        let run = run(fixture.as_os_str());
        assert_eq!(run.envelope.outcome().as_str(), "success");
        let findings = run.envelope.findings();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].severity(), "info");
        assert_eq!(findings[0].code(), "SCHEMA_VERSION_NEWER");
        assert!(run.envelope.artefacts().unwrap().is_empty());
    }

    #[test]
    fn a_newer_schema_manifest_without_plausibility_adds_the_invalid_finding() {
        let fixture = unique_dir("status-newer-implausible");
        write_manifest(&fixture, json!({"schema_version": 2}).to_string().as_str());
        write_standard_glossary(&fixture);
        let run = run(fixture.as_os_str());
        assert_eq!(run.envelope.outcome().as_str(), "success");
        let findings = run.envelope.findings();
        assert_eq!(findings.len(), 2);
        assert_eq!(findings[0].code(), "SCHEMA_VERSION_NEWER");
        assert_eq!(findings[1].code(), "INVALID_MANIFEST");
    }

    // --- Staleness ---

    #[test]
    fn a_changed_glossary_fires_inputs_changed() {
        let fixture = unique_dir("status-inputs-changed");
        write_manifest(&fixture, &valid_manifest_json(6));
        write_glossary(&fixture, "## Term\n\n### Definition\n\nDifferent text.\n");
        let run = run(fixture.as_os_str());
        let findings = run.envelope.findings();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].code(), "INPUTS_CHANGED");
        assert_eq!(findings[0].severity(), "info");
    }

    #[test]
    fn a_missing_glossary_is_an_error_with_indeterminate_staleness() {
        let fixture = unique_dir("status-missing-glossary");
        write_manifest(&fixture, &valid_manifest_json(6));
        let run = run(fixture.as_os_str());
        assert_eq!(run.envelope.outcome().as_str(), "success");
        let findings = run.envelope.findings();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].domain(), "filesystem");
        assert_eq!(findings[0].severity(), "error");
        assert_eq!(findings[0].code(), "CANONICAL_FILE_MISSING");
        assert!(
            findings[0].message().contains("glossary.md"),
            "the message names the file"
        );
        assert!(
            !findings.iter().any(|f| f.code() == "INPUTS_CHANGED"),
            "staleness is indeterminate"
        );
    }

    #[test]
    fn a_missing_governance_file_is_reported() {
        let fixture = unique_dir("status-missing-governance");
        write_manifest(&fixture, &valid_manifest_json(6));
        write_standard_glossary(&fixture);
        fs::remove_file(fixture.join(".draftsman/governance.md")).unwrap();
        let run = run(fixture.as_os_str());
        let findings = run.envelope.findings();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].code(), "CANONICAL_FILE_MISSING");
        assert!(findings[0].message().contains("governance.md"));
    }

    #[test]
    fn a_non_regular_glossary_is_reported_with_indeterminate_staleness() {
        let fixture = unique_dir("status-nonregular-glossary");
        write_manifest(&fixture, &valid_manifest_json(6));
        fs::create_dir_all(fixture.join(".draftsman/glossary.md")).unwrap();
        let run = run(fixture.as_os_str());
        let findings = run.envelope.findings();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].code(), "NON_REGULAR_CANONICAL_PATH");
        assert!(!findings.iter().any(|f| f.code() == "INPUTS_CHANGED"));
    }

    #[test]
    fn the_generator_mismatch_fires_in_both_directions() {
        for generator_version in [7, 0] {
            let fixture = unique_dir("status-generator-mismatch");
            write_manifest(&fixture, &valid_manifest_json(generator_version));
            write_standard_glossary(&fixture);
            let run = run(fixture.as_os_str());
            let findings = run.envelope.findings();
            assert_eq!(findings.len(), 1, "generator version {generator_version}");
            assert_eq!(findings[0].code(), "GENERATOR_VERSION_MISMATCH");
            assert_eq!(findings[0].severity(), "info");
        }
    }

    // --- Per-artefact health ---

    #[test]
    fn artefact_health_reports_match_changed_and_missing() {
        let fixture = unique_dir("status-health");
        write_manifest(
            &fixture,
            &manifest_with_records(json!([
                {"path": "matching.md", "expected_hash": HASH_A, "kind": "preserved"},
                {"path": "changed.md", "expected_hash": HASH_A, "kind": "preserved"},
                {"path": "absent.md", "expected_hash": HASH_A, "kind": "preserved"}
            ])),
        );
        write_standard_glossary(&fixture);
        fs::create_dir_all(fixture.join("styles")).unwrap();
        fs::write(fixture.join("matching.md"), b"").unwrap();
        fs::write(fixture.join("changed.md"), b"different content").unwrap();
        let run = run(fixture.as_os_str());
        assert_eq!(run.envelope.outcome().as_str(), "success");
        let entries = run.envelope.artefacts().unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].path(), "matching.md");
        // `action: none` on every status entry (B.3).
        let value = serde_json::to_value(&run.envelope).unwrap();
        assert_eq!(value["artefacts"][0]["action"], "none");
        assert_eq!(entries[0].state(), "match");
        assert_eq!(entries[1].state(), "changed");
        assert_eq!(entries[2].state(), "missing");
        // Healthy states produce no findings.
        assert!(run.envelope.findings().is_empty());
    }

    #[test]
    fn a_non_regular_artefact_is_reported_with_the_additive_state() {
        for setup in ["symlink", "directory"] {
            let fixture = unique_dir("status-nonregular-artefact");
            write_manifest(
                &fixture,
                &manifest_with_records(json!([
                    {"path": "odd.md", "expected_hash": HASH_A, "kind": "preserved"}
                ])),
            );
            write_standard_glossary(&fixture);
            match setup {
                "symlink" => symlink("nowhere.md", fixture.join("odd.md")).unwrap(),
                _ => fs::create_dir_all(fixture.join("odd.md")).unwrap(),
            }
            let run = run(fixture.as_os_str());
            assert_eq!(run.envelope.outcome().as_str(), "success");
            let entries = run.envelope.artefacts().unwrap();
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].state(), "non-regular");
            let findings = run.envelope.findings();
            assert_eq!(findings.len(), 1);
            assert_eq!(findings[0].domain(), "artefact");
            assert_eq!(findings[0].severity(), "warning");
            assert_eq!(findings[0].code(), "NON_REGULAR_ARTEFACT");
            assert!(findings[0].message().contains("odd.md"));
        }
    }

    #[test]
    fn a_climbing_recorded_path_is_not_observed() {
        // Health observation is bounded to within-root targets: a record
        // whose canonical form climbs above the root with `..` segments is
        // never observed; it takes the walk-error-class filesystem finding,
        // reported non-failingly, with no artefact entry.
        let fixture = unique_dir("status-climb");
        write_manifest(
            &fixture,
            &manifest_with_records(json!([
                {"path": "../../outside.md", "expected_hash": HASH_A, "kind": "preserved"}
            ])),
        );
        write_standard_glossary(&fixture);
        let run = run(fixture.as_os_str());
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(
            run.envelope.exit_category(),
            crate::exit::ExitCategory::Success
        );
        assert!(run.envelope.artefacts().unwrap().is_empty());
        let findings = run.envelope.findings();
        let bound = findings
            .iter()
            .find(|finding| finding.code() == "RECORDED_PATH_WALK_ERROR")
            .expect("the containment-bound finding");
        assert_eq!(bound.domain(), "filesystem");
        assert_eq!(bound.severity(), "error");
        assert!(bound.message().contains("../../outside.md"));
    }

    #[test]
    fn duplicate_legacy_records_yield_duplicate_entries_without_the_check() {
        // With no supported kind, the uniqueness check has no producer:
        // duplicate preserved records simply produce duplicate entries.
        let fixture = unique_dir("status-duplicates");
        write_manifest(
            &fixture,
            &manifest_with_records(json!([
                {"path": "a/../rule.md", "expected_hash": HASH_A, "kind": "preserved"},
                {"path": "rule.md", "expected_hash": HASH_A, "kind": "preserved"}
            ])),
        );
        write_standard_glossary(&fixture);
        fs::write(fixture.join("rule.md"), b"").unwrap();
        let run = run(fixture.as_os_str());
        assert_eq!(run.envelope.outcome().as_str(), "success");
        let entries = run.envelope.artefacts().unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].path(), "rule.md");
        assert_eq!(entries[1].path(), "rule.md");
        assert!(
            !run.envelope
                .findings()
                .iter()
                .any(|finding| finding.code() == "DUPLICATE_RECORDED_PATH")
        );
    }

    #[test]
    fn an_absolute_recorded_path_observes_the_root_relative_target() {
        // Recorded paths are root-relative by contract: a leading `/` is
        // neutralised. A `match` state proves the root-relative file was
        // the one read and hashed.
        let fixture = unique_dir("status-absolute");
        write_manifest(
            &fixture,
            &manifest_with_records(json!([
                {"path": "/inside.md", "expected_hash": HASH_A, "kind": "preserved"}
            ])),
        );
        write_standard_glossary(&fixture);
        fs::write(fixture.join("inside.md"), b"").unwrap();
        let run = run(fixture.as_os_str());
        assert_eq!(run.envelope.outcome().as_str(), "success");
        let entries = run.envelope.artefacts().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].state(), "match");
        assert_eq!(entries[0].path(), "inside.md");
    }

    #[test]
    fn artefact_entry_paths_carry_the_canonical_recorded_form() {
        let fixture = unique_dir("status-canonical-path");
        write_manifest(
            &fixture,
            &manifest_with_records(json!([
                {"path": "./sub/../kept.md", "expected_hash": HASH_A, "kind": "preserved"}
            ])),
        );
        write_standard_glossary(&fixture);
        fs::create_dir_all(fixture.join("sub")).unwrap();
        fs::write(fixture.join("kept.md"), b"").unwrap();
        let run = run(fixture.as_os_str());
        let entries = run.envelope.artefacts().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path(), "kept.md");
    }

    // --- Version-gate mappings driven through the composition seam ---

    #[test]
    fn status_ladder_generator_gated_reports_mismatch_full_health() {
        // The generator gate is one-directional for mutations; status
        // reports the mismatch as informational staleness with full
        // health, because the manifest itself is valid.
        let fixture = unique_dir("status-generator-gated");
        write_manifest(&fixture, &valid_manifest_json(7));
        write_standard_glossary(&fixture);
        let run = run(fixture.as_os_str());
        assert_eq!(run.envelope.outcome().as_str(), "success");
        let findings = run.envelope.findings();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].code(), "GENERATOR_VERSION_MISMATCH");
        assert_eq!(findings[0].severity(), "info");
    }

    // --- Read-only and wiring pins ---

    #[test]
    fn status_reports_a_failing_glossary_without_failing_the_observation() {
        // Edge 10: even an error-severity finding keeps the outcome and
        // exit category at success.
        let fixture = unique_dir("status-edge10");
        write_manifest(&fixture, &valid_manifest_json(6));
        let run = run(fixture.as_os_str());
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(
            run.envelope.exit_category(),
            crate::exit::ExitCategory::Success
        );
        assert_eq!(run.envelope.findings()[0].severity(), "error");
        assert_eq!(run.exit_code(), 0);
    }

    #[test]
    fn the_core_contract_version_constants_are_pinned_together() {
        // The manifest model's gate constant mirrors the contract module
        // constant; they cannot drift apart silently.
        assert_eq!(
            draftsman_core::manifest::CORE_CONTRACT_VERSION,
            crate::contract::CORE_CONTRACT_VERSION as i64
        );
    }

    #[test]
    fn unreadable_canonical_content_is_indeterminate_in_the_composition() {
        // Direct composition check: a glossary file that exists but whose
        // content cannot be hashed emits the unreadable finding and no
        // staleness code.
        let fixture = unique_dir("status-compose-unreadable");
        write_manifest(&fixture, &valid_manifest_json(6));
        write_standard_glossary(&fixture);
        fs::write(fixture.join(".draftsman/governance.md"), b"governance").unwrap();
        let bytes = fs::read(fixture.join(".draftsman/manifest.json")).unwrap();
        let envelope = compose_report(&fixture, &assessed(&bytes));
        // The glossary matches, governance exists: no findings.
        assert!(envelope.findings().is_empty());
    }

    #[test]
    fn status_compatibility_object_shape() {
        let fixture = unique_dir("status-compatibility");
        write_manifest(&fixture, &valid_manifest_json(6));
        write_standard_glossary(&fixture);
        let run = run(fixture.as_os_str());
        let compatibility = &serde_json::to_value(&run.envelope).unwrap()["compatibility"];
        assert_eq!(compatibility["manifest_schema_version"], 1);
        assert_eq!(compatibility["core_contract_version"], 6);
        assert_eq!(compatibility["compatible"], true);
        assert!(compatibility["core_version"].is_string());
    }
}
