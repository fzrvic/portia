//! Convert editor SQL into a single dbt model body without changing literals/comments.
pub fn normalize_model_sql(sql: &str) -> Result<String, String> {
    let bytes = sql.as_bytes();
    let mut index = 0;
    let mut delimiters = Vec::new();
    let mut last_delimiter = None;
    let mut trailing_line_comment = false;
    while index < bytes.len() {
        if bytes[index].is_ascii_whitespace() {
            index += 1;
            continue;
        }
        if bytes.get(index..index + 2) == Some(b"--") {
            if let Some(newline) = bytes[index..].iter().position(|byte| *byte == b'\n') {
                index += newline + 1;
            } else {
                trailing_line_comment = true;
                break;
            }
            continue;
        }
        if bytes.get(index..index + 2) == Some(b"/*") {
            index += 2;
            let mut depth = 1;
            while index < bytes.len() && depth > 0 {
                if bytes.get(index..index + 2) == Some(b"/*") {
                    depth += 1;
                    index += 2;
                } else if bytes.get(index..index + 2) == Some(b"*/") {
                    depth -= 1;
                    index += 2;
                } else {
                    index += 1;
                }
            }
            if depth != 0 {
                return Err("Unterminated block comment in dbt model".into());
            }
            continue;
        }
        if bytes.get(index..index + 2) == Some(b"{{") {
            let end = sql[index + 2..]
                .find("}}")
                .ok_or("Unclosed dbt template expression")?;
            if !sql[index + 2..index + 2 + end]
                .trim()
                .starts_with("config(")
            {
                last_delimiter = None;
            }
            index += end + 4;
            continue;
        }
        let quote = bytes[index];
        if quote == b'\'' || quote == b'"' {
            let escaped = quote == b'\''
                && index > 0
                && matches!(bytes[index - 1], b'e' | b'E')
                && (index < 2 || !identifier(bytes[index - 2]));
            last_delimiter = None;
            index += 1;
            let mut closed = false;
            while index < bytes.len() {
                if escaped && bytes[index] == b'\\' {
                    index = (index + 2).min(bytes.len());
                } else if bytes[index] == quote {
                    index += 1;
                    if bytes.get(index) == Some(&quote) {
                        index += 1;
                    } else {
                        closed = true;
                        break;
                    }
                } else {
                    index += 1;
                }
            }
            if !closed {
                return Err("Unterminated quoted value in dbt model".into());
            }
            continue;
        }
        if quote == b'$' && (index == 0 || !identifier(bytes[index - 1])) {
            let mut end = index + 1;
            while bytes
                .get(end)
                .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
            {
                end += 1;
            }
            if bytes.get(end) == Some(&b'$')
                && (end == index + 1 || !bytes[index + 1].is_ascii_digit())
            {
                let delimiter = &sql[index..end + 1];
                let close = sql[end + 1..]
                    .find(delimiter)
                    .ok_or("Unterminated dollar-quoted value in dbt model")?;
                index = end + 1 + close + delimiter.len();
                last_delimiter = None;
                continue;
            }
        }
        if quote == b';' {
            delimiters.push(index);
            last_delimiter = Some(index);
        } else {
            last_delimiter = None;
        }
        index += 1;
    }
    if delimiters.len() > 1
        || (delimiters.len() == 1 && last_delimiter != delimiters.first().copied())
    {
        return Err("A dbt model must contain a single SQL statement".into());
    }
    let mut normalized = sql.to_string();
    if let Some(delimiter) = last_delimiter {
        normalized.remove(delimiter);
    }
    if trailing_line_comment {
        normalized.push('\n');
    }
    Ok(normalized)
}
fn identifier(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || byte >= 128
}

#[cfg(test)]
mod tests {
    use super::normalize_model_sql;
    #[test]
    fn removes_only_a_final_statement_delimiter_and_keeps_comments() {
        assert_eq!(normalize_model_sql("SELECT 42;").unwrap(), "SELECT 42");
        assert_eq!(
            normalize_model_sql("SELECT 42; -- editor comment").unwrap(),
            "SELECT 42 -- editor comment\n"
        );
        assert_eq!(
            normalize_model_sql("SELECT 42; /* nested /* ; */ comment */ ").unwrap(),
            "SELECT 42 /* nested /* ; */ comment */ "
        );
        assert_eq!(
            normalize_model_sql("{{ config(materialized='table') }} SELECT 42;").unwrap(),
            "{{ config(materialized='table') }} SELECT 42"
        );
    }
    #[test]
    fn preserves_quoted_delimiters_unicode_and_escaped_strings() {
        for sql in [
            "SELECT 'café;value'",
            "SELECT 'it''s; fine'",
            "SELECT 1 AS \"semi;colon\"",
            "SELECT $$a;b$$",
            "SELECT $tag$a;b$tag$",
            "SELECT E'it\\'s; fine'",
        ] {
            assert_eq!(normalize_model_sql(sql).unwrap(), sql);
            assert_eq!(normalize_model_sql(&format!("{sql};")).unwrap(), sql);
        }
    }
    #[test]
    fn rejects_multiple_statements_and_unclosed_quoted_values() {
        assert!(normalize_model_sql("SELECT 1; SELECT 2").is_err());
        assert!(normalize_model_sql("SELECT 1;;").is_err());
        assert!(normalize_model_sql("SELECT 'unclosed;").is_err());
        assert!(normalize_model_sql("SELECT $$unclosed;").is_err());
        assert!(normalize_model_sql("SELECT 1 /* unclosed").is_err());
    }
}
