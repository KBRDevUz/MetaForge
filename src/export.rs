use crate::engine::{Difference, Report};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format { Json, Csv, Text, Markdown }

pub fn encode(reports: &[Report], format: Format) -> Result<Vec<u8>, String> {
    match format {
        Format::Json => serde_json::to_vec_pretty(reports).map_err(|e| e.to_string()),
        Format::Csv => {
            let mut w = csv::Writer::from_writer(Vec::new());
            w.write_record(["file", "format", "field", "value"]).map_err(|e| e.to_string())?;
            for r in reports {
                let path = r.path.to_string_lossy();
                for (field, value) in &r.fields {
                    w.write_record([safe_cell(&path), safe_cell(&r.format), safe_cell(field), safe_cell(&value.to_string())]).map_err(|e| e.to_string())?;
                }
                for warning in &r.warnings {
                    w.write_record([safe_cell(&path), safe_cell(&r.format), "WARNING".into(), safe_cell(warning)]).map_err(|e| e.to_string())?;
                }
            }
            w.into_inner().map_err(|e| e.to_string())
        }
        Format::Text | Format::Markdown => {
            let mut out = String::new();
            for r in reports {
                if format == Format::Markdown { out.push_str("## "); }
                out.push_str(&single_line(&r.path.to_string_lossy()));
                out.push('\n');
                out.push_str(&format!("Format: {}\n", r.format));
                for (field, value) in &r.fields {
                    out.push_str(&format!("{}: {}\n", single_line(field), single_line(&value.to_string())));
                }
                for warning in &r.warnings { out.push_str(&format!("Warning: {}\n", single_line(warning))); }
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
    } else { s.to_owned() }
}

pub fn comparison_json(differences: &[Difference]) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(differences).map_err(|e| e.to_string())
}

pub fn privacy_json<T: Serialize>(data: &T) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(data).map_err(|e| e.to_string())
}
