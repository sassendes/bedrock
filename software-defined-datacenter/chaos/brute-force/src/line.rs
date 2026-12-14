use std::fmt::Write;

pub type Fields = Vec<(&'static str, String)>;

pub fn render(fields: &[(&str, String)]) -> String {
    let mut out = String::new();
    for (i, (key, value)) in fields.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(key);
        out.push('=');
        out.push_str(&quote(value));
    }
    out.push('\n');
    out
}

pub fn quote(value: &str) -> String {
    let plain = !value.is_empty()
        && value
            .chars()
            .all(|c| !c.is_whitespace() && !c.is_control() && c != '"' && c != '=' && c != '\\');
    if plain {
        return value.to_string();
    }
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_values_stay_bare_and_odd_ones_get_quoted() {
        let line = render(&[
            ("weapon", String::from("signal")),
            ("path", String::from("/var/lib/a b")),
            ("empty", String::new()),
            ("odd", String::from("x=\"y\"\n")),
        ]);
        assert_eq!(
            line,
            "weapon=signal path=\"/var/lib/a b\" empty=\"\" odd=\"x=\\\"y\\\"\\n\"\n"
        );
    }
}
