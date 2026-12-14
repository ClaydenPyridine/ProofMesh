//! Provenance and path-safety primitives shared by parity-lab reports and bulk runs.
//!
//! Three digests are kept strictly separate:
//!
//! * `source_sha256` — the source artifact (engine version id for numerical
//!   probes, or a caller-supplied Lean source file for reduction certificates);
//! * `config_sha256` — the normalised candidate JSON bytes;
//! * `report_sha256` — the canonical compact JSON of the generated report with
//!   the `report_sha256` field itself removed.
//!
//! All three normalise `\r\n` to `\n` before hashing.

use crate::json::Json;
use crate::sha256::{is_sha256_hex, normalize_crlf, sha256_hex, sha256_normalized_hex};
use crate::{LabError, LabResult};

/// Canonical identity of the numerical probe engine (not a proof source).
pub const ENGINE_SOURCE_TEXT: &str =
    "pm-parity-lab/engine-v1\nalgorithm=segmented-liouville-spf-odd-support\n\
     probes=reflection_mobius,bilinear_type2,short_interval_entropy\n\
     controls=prime,global-nu-plus,rough-even-omega,low-conductor-characters\n";

pub fn engine_source_sha256() -> String {
    sha256_normalized_hex(ENGINE_SOURCE_TEXT.as_bytes())
}

pub fn validate_sha256_hex(field: &str, value: &str) -> LabResult<()> {
    if is_sha256_hex(value) {
        Ok(())
    } else {
        Err(LabError::Invalid(format!(
            "{field} must be 64 lowercase hexadecimal characters"
        )))
    }
}

/// Canonical digest of a report object, excluding the digest field itself.
pub fn report_sha256(report: &Json) -> LabResult<String> {
    if report.as_object().is_none() {
        return Err(LabError::Invalid("report must be a JSON object".into()));
    }
    let mut copy = report.clone();
    copy.remove_key("report_sha256");
    let canonical = copy.to_compact_sorted_string();
    Ok(sha256_hex(canonical.as_bytes()))
}

pub fn source_sha256_for_bytes(bytes: &[u8]) -> String {
    sha256_normalized_hex(bytes)
}

pub fn text_sha256(bytes: &[u8]) -> String {
    let normalized = normalize_crlf(bytes);
    sha256_normalized_hex(&normalized)
}

/// Byte-for-byte port of `pm_service::mcp::signatures::contains_local_path`.
/// It accepts only `&str` and never panics on UTF-8 input because every slice
/// boundary is an ASCII byte.
pub fn contains_local_path(value: &str) -> bool {
    if value.contains("file://") {
        return true;
    }
    let bytes = value.as_bytes();
    let len = bytes.len();
    for index in 0..len {
        let at_boundary = index == 0
            || bytes[index - 1].is_ascii_whitespace()
            || matches!(bytes[index - 1], b'(' | b'"' | b'\'' | b'=');
        if !at_boundary {
            continue;
        }
        // Windows drive path: `C:\...` or `C:/...`
        if index + 2 < len
            && bytes[index].is_ascii_alphabetic()
            && bytes[index + 1] == b':'
            && matches!(bytes[index + 2], b'\\' | b'/')
            && index + 3 < len
            && !bytes[index + 3].is_ascii_whitespace()
        {
            return true;
        }
        // UNC path: `\\host\share`
        if index + 2 < len
            && bytes[index] == b'\\'
            && bytes[index + 1] == b'\\'
            && !bytes[index + 2].is_ascii_whitespace()
        {
            let rest = &value[index + 2..];
            let token = rest.split(char::is_whitespace).next().unwrap_or("");
            if token.contains('\\') {
                return true;
            }
        }
        // POSIX absolute path: `/dir/...` (not `//`) or `/file.ext`
        if bytes[index] == b'/'
            && index + 1 < len
            && !bytes[index + 1].is_ascii_whitespace()
            && bytes[index + 1] != b'/'
        {
            let rest = &value[index + 1..];
            let token = rest.split(char::is_whitespace).next().unwrap_or("");
            if let Some((first_segment, _)) = token.split_once('/') {
                if !first_segment.is_empty() {
                    return true;
                }
            }
            if [".lean", ".json", ".md", ".toml", ".txt", ".yaml", ".yml"]
                .iter()
                .any(|extension| token.ends_with(extension))
            {
                return true;
            }
        }
    }
    false
}

pub fn validate_candidate_id(id: &str) -> LabResult<()> {
    let bytes = id.as_bytes();
    let valid = (1..=128).contains(&bytes.len())
        && bytes[0].is_ascii_alphanumeric()
        && bytes[1..]
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'));
    if valid {
        Ok(())
    } else {
        Err(LabError::Invalid("invalid catalog id".into()))
    }
}

pub fn validate_catalog_text(value: &str, field: &str, limit: usize) -> LabResult<()> {
    if value.trim().is_empty() || value.len() > limit || contains_local_path(value) {
        Err(LabError::Invalid(format!("invalid catalog {field}")))
    } else {
        Ok(())
    }
}

pub fn validate_toolchain(value: &str) -> LabResult<()> {
    let bytes = value.as_bytes();
    if (1..=128).contains(&bytes.len())
        && bytes[0].is_ascii_alphanumeric()
        && bytes.iter().all(|byte| {
            byte.is_ascii_alphanumeric()
                || matches!(byte, b'.' | b'_' | b':' | b'/' | b'+' | b' ' | b'-')
        })
    {
        Ok(())
    } else {
        Err(LabError::Invalid(
            "lean_toolchain must match the ToolkitCatalog toolchain contract".into(),
        ))
    }
}

pub fn validate_catalog_pins(
    revision: Option<&str>,
    lean_toolchain: Option<&str>,
    mathlib_rev: Option<&str>,
) -> LabResult<()> {
    let revision = revision.ok_or_else(|| {
        LabError::Invalid("revision must be a lowercase 40-character Git SHA".into())
    })?;
    if revision.len() != 40
        || !revision
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(LabError::Invalid(
            "revision must be a lowercase 40-character Git SHA".into(),
        ));
    }
    if let Some(mathlib_rev) = mathlib_rev {
        if mathlib_rev.len() != 40
            || !mathlib_rev
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(LabError::Invalid(
                "mathlib_rev must be a lowercase 40-character Git SHA".into(),
            ));
        }
    }
    let lean_toolchain =
        lean_toolchain.ok_or_else(|| LabError::Invalid("lean_toolchain is required".into()))?;
    validate_toolchain(lean_toolchain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sha256::normalize_crlf;

    #[test]
    fn crlf_normalisation_and_three_way_digest_separation() {
        assert_eq!(normalize_crlf(b"x\r\ny"), b"x\ny");
        assert_eq!(
            text_sha256(b"{\r\n  \"a\": 1\r\n}\r\n"),
            text_sha256(b"{\n  \"a\": 1\n}\n")
        );
        let source = source_sha256_for_bytes(b"lean source\n");
        let config = text_sha256(b"{\"id\":\"x\"}\n");
        let report = Json::object(vec![("a", Json::Int(1))]);
        let report_digest = report_sha256(&report).unwrap();
        assert_eq!(source.len(), 64);
        assert_eq!(config.len(), 64);
        assert_eq!(report_digest.len(), 64);
        assert_ne!(source, config);
        assert_ne!(config, report_digest);
        validate_sha256_hex("source_sha256", &source).unwrap();
        assert!(validate_sha256_hex("source_sha256", &source.to_uppercase()).is_err());
    }

    #[test]
    fn report_digest_ignores_existing_digest_field() {
        let mut report = Json::object(vec![("schema_version", Json::Int(2))]);
        let first = report_sha256(&report).unwrap();
        report.set("report_sha256", Json::String("placeholder".into()));
        assert_eq!(report_sha256(&report).unwrap(), first);
    }

    #[test]
    fn local_path_detection_matches_rust_validator_edges() {
        for path in [
            "/etc/passwd",
            "See /etc/passwd",
            "See (/etc/passwd)",
            "path=/etc/passwd",
            "x \"C:/secret.txt\"",
            "See \\\\host\\share\\x",
            "file:///tmp/a",
        ] {
            assert!(contains_local_path(path), "{path}");
        }
        for safe in ["Goldbach gap 1/2", "ratio // 2", "n/m <= 1", "a/b"] {
            assert!(!contains_local_path(safe), "{safe}");
        }
    }

    #[test]
    fn catalog_pin_validation_is_strict() {
        validate_catalog_pins(
            Some(&"a".repeat(40)),
            Some("leanprover/lean4:v4.36.0"),
            Some(&"b".repeat(40)),
        )
        .unwrap();
        assert!(validate_catalog_pins(None, Some("leanprover/lean4:v4.36.0"), None).is_err());
        assert!(validate_catalog_pins(
            Some(&"A".repeat(40)),
            Some("leanprover/lean4:v4.36.0"),
            None
        )
        .is_err());
        assert!(validate_catalog_pins(Some(&"a".repeat(40)), Some("bad!toolchain"), None).is_err());
    }
}
