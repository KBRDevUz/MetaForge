use crate::engine::{Difference, Report};
use serde::Serialize;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Json,
    Csv,
    Text,
    Markdown,
}
impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Csv => "csv",
            Self::Text => "txt",
            Self::Markdown => "md",
        }
    }
}

pub fn encode(reports: &[Report], format: Format) -> Result<Vec<u8>, String> {
    match format {
        Format::Json => serde_json::to_vec_pretty(reports).map_err(|e| e.to_string()),
        Format::Csv => {
            let mut w = csv::Writer::from_writer(Vec::new());
            w.write_record(["file", "format", "field", "value"])
                .map_err(|e| e.to_string())?;
            for r in reports {
                let path = r.path.to_string_lossy();
                for (field, value) in &r.fields {
                    w.write_record([
                        safe_cell(&path),
                        safe_cell(&r.format),
                        safe_cell(field),
                        safe_cell(&value.to_string()),
                    ])
                    .map_err(|e| e.to_string())?;
                }
                for warning in &r.warnings {
                    w.write_record([
                        safe_cell(&path),
                        safe_cell(&r.format),
                        "WARNING".into(),
                        safe_cell(warning),
                    ])
                    .map_err(|e| e.to_string())?;
                }
            }
            w.into_inner().map_err(|e| e.to_string())
        }
        Format::Text | Format::Markdown => {
            let mut out = String::new();
            for r in reports {
                if format == Format::Markdown {
                    out.push_str("## File report\n\n    ");
                }
                out.push_str(&single_line(&r.path.to_string_lossy()));
                out.push('\n');
                out.push_str(&format!(
                    "{}Format: {}\n",
                    if format == Format::Markdown {
                        "    "
                    } else {
                        ""
                    },
                    single_line(&r.format)
                ));
                for (field, value) in &r.fields {
                    out.push_str(&format!(
                        "{}{}: {}\n",
                        if format == Format::Markdown {
                            "    "
                        } else {
                            ""
                        },
                        single_line(field),
                        single_line(&value.to_string())
                    ));
                }
                for warning in &r.warnings {
                    out.push_str(&format!(
                        "{}Warning: {}\n",
                        if format == Format::Markdown {
                            "    "
                        } else {
                            ""
                        },
                        single_line(warning)
                    ));
                }
                out.push('\n');
            }
            Ok(out.into_bytes())
        }
    }
}

fn single_line(s: &str) -> String {
    s.replace('\r', "\\r").replace('\n', "\\n")
}

fn safe_cell(s: &str) -> String {
    if s.trim_start().starts_with(['=', '+', '-', '@']) || s.starts_with(['\t', '\r', '\n']) {
        format!("'{s}")
    } else {
        s.to_owned()
    }
}

pub fn comparison_json(differences: &[Difference]) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(differences).map_err(|e| e.to_string())
}

pub fn privacy_json<T: Serialize>(data: &T) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(data).map_err(|e| e.to_string())
}

pub fn encode_comparison(
    before: &Path,
    after: &Path,
    differences: &[Difference],
    format: Format,
) -> Result<Vec<u8>, String> {
    let before_path = before.to_string_lossy();
    let after_path = after.to_string_lossy();
    if format == Format::Json {
        return serde_json::to_vec_pretty(&serde_json::json!({
            "before_file": before_path, "after_file": after_path, "differences": differences,
            "note": "Not observed does not prove a metadata value is absent."
        }))
        .map_err(|e| e.to_string());
    }
    if format == Format::Csv {
        let mut w = csv::Writer::from_writer(Vec::new());
        w.write_record([
            "before_file",
            "after_file",
            "field",
            "status",
            "before",
            "after",
        ])
        .map_err(|e| e.to_string())?;
        for d in differences {
            let old = d
                .before
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_else(|| "[not observed]".into());
            let new = d
                .after
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_else(|| "[not observed]".into());
            w.write_record([
                safe_cell(&before_path),
                safe_cell(&after_path),
                safe_cell(&d.field),
                comparison_status(d).to_owned(),
                safe_cell(&old),
                safe_cell(&new),
            ])
            .map_err(|e| e.to_string())?;
        }
        return w.into_inner().map_err(|e| e.to_string());
    }
    let indent = if format == Format::Markdown {
        "    "
    } else {
        ""
    };
    let mut text = if format == Format::Markdown {
        "# Comparison report\n\n".to_owned()
    } else {
        "Comparison report\n".to_owned()
    };
    text.push_str(&format!(
        "{indent}Before: {}\n{indent}After: {}\n{indent}Not observed does not prove absence.\n",
        single_line(&before_path),
        single_line(&after_path)
    ));
    for d in differences {
        let old = d
            .before
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_else(|| "[not observed]".into());
        let new = d
            .after
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_else(|| "[not observed]".into());
        text.push_str(&format!(
            "{indent}{} [{}]: {} -> {}\n",
            single_line(&d.field),
            comparison_status(d),
            single_line(&old),
            single_line(&new)
        ));
    }
    Ok(text.into_bytes())
}
fn comparison_status(d: &Difference) -> &'static str {
    match (&d.before, &d.after) {
        (Some(a), Some(b)) if a == b => "unchanged",
        (Some(_), Some(_)) => "changed",
        (None, Some(_)) => "newly observed",
        (Some(_), None) => "no longer observed",
        (None, None) => "not observed",
    }
}
pub fn encode_privacy(report: &Report, format: Format) -> Result<Vec<u8>, String> {
    let candidates = crate::engine::privacy_candidates(report);
    let mut filtered = report.clone();
    filtered.fields.retain(|key, _| candidates.contains(key));
    filtered.warnings.push("This scan reports observed, supported sensitive fields only. No complete anonymization guarantee.".into());
    if format == Format::Json {
        return serde_json::to_vec_pretty(&serde_json::json!({
            "file": filtered.path, "format": filtered.format,
            "observed_sensitive_fields": filtered.fields, "warnings": filtered.warnings,
            "complete_anonymization": false
        }))
        .map_err(|e| e.to_string());
    }
    encode(&[filtered], format)
}
