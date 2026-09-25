//! Minimal `.env` parsing (for import) and rendering (for `envfile`).

use crate::resolve::EnvVar;

/// Parses `KEY=value` lines. Supports `export`, comments, and single/double quotes.
pub fn parse(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((key, raw)) = line.split_once('=') else { continue };
        let key = key.trim();
        if !crate::model::valid_name(key) {
            continue;
        }
        out.push((key.to_string(), parse_value(raw.trim())));
    }
    out
}

fn parse_value(raw: &str) -> String {
    if let Some(inner) = raw.strip_prefix('\'').and_then(|r| r.split_once('\'')).map(|(v, _)| v) {
        return inner.to_string();
    }
    if let Some(rest) = raw.strip_prefix('"') {
        let mut value = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('n') => value.push('\n'),
                    Some('r') => value.push('\r'),
                    Some('t') => value.push('\t'),
                    Some(other) => value.push(other),
                    None => value.push('\\'),
                },
                c => value.push(c),
            }
        }
        return value;
    }
    // Unquoted: an inline comment starts at " #".
    match raw.find(" #") {
        Some(i) => raw[..i].trim_end().to_string(),
        None => raw.to_string(),
    }
}

pub fn render(vars: &[EnvVar], header: &str) -> String {
    let mut out = format!("# {header}\n");
    for v in vars {
        let simple = !v.value.is_empty()
            && v.value.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:/@+=,".contains(c));
        if simple {
            out.push_str(&format!("{}={}\n", v.name, v.value));
        } else {
            let escaped = v
                .value
                .replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('\n', "\\n")
                .replace('\r', "\\r");
            out.push_str(&format!("{}=\"{}\"\n", v.name, escaped));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_forms() {
        let text = "# comment\nA=1\nexport B=two # note\nC=\"with \\\"quotes\\\" and\\nnewline\"\nD='lit $x'\nbad-key=1\n\nE=";
        let got = parse(text);
        assert_eq!(
            got,
            vec![
                ("A".into(), "1".into()),
                ("B".into(), "two".into()),
                ("C".into(), "with \"quotes\" and\nnewline".into()),
                ("D".into(), "lit $x".into()),
                ("E".into(), "".into()),
            ]
        );
    }

    #[test]
    fn render_then_parse_round_trips() {
        let vars: Vec<EnvVar> = [("A", "plain-value"), ("B", "has space \"q\"\nline"), ("C", "")]
            .iter()
            .map(|(n, v)| EnvVar { name: n.to_string(), value: v.to_string(), origin: "global".into() })
            .collect();
        let parsed = parse(&render(&vars, "test"));
        let expected: Vec<(String, String)> = vars.iter().map(|v| (v.name.clone(), v.value.clone())).collect();
        assert_eq!(parsed, expected);
    }
}
