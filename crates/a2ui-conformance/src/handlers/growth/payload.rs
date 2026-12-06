//! A timing case's payload template, written out at one size.

use serde_json::Value;

/// The text of `template` at size `n`: strings as they are, each `repeat` written `n` times.
///
/// Each `{i}` in a `repeat` becomes the number of its copy, counting from 0, with `separator`
/// (empty when absent) between the copies.
pub fn expand(template: &Value, n: u64, at: &str) -> Result<String, String> {
    let segments = template
        .as_array()
        .filter(|segments| !segments.is_empty())
        .ok_or_else(|| format!("{at}: `payload` must be a non-empty list of segments"))?;
    let mut text = String::new();
    for segment in segments {
        match segment {
            Value::String(literal) => text.push_str(literal),
            Value::Object(repeated) => {
                if let Some(key) = repeated
                    .keys()
                    .find(|key| !["repeat", "separator"].contains(&key.as_str()))
                {
                    return Err(format!("{at}: unknown key '{key}' in a `payload` segment"));
                }
                let repeat = string_of(repeated.get("repeat"), "repeat", at)?
                    .ok_or_else(|| format!("{at}: a `payload` segment needs `repeat`"))?;
                let separator =
                    string_of(repeated.get("separator"), "separator", at)?.unwrap_or("");
                for copy in 0..n {
                    if copy > 0 {
                        text.push_str(separator);
                    }
                    text.push_str(&repeat.replace("{i}", &copy.to_string()));
                }
            }
            other => {
                return Err(format!(
                    "{at}: a `payload` segment is a string or a mapping, got {other}"
                ));
            }
        }
    }
    Ok(text)
}

/// `value` as a string, or an error naming `key`.
fn string_of<'a>(value: Option<&'a Value>, key: &str, at: &str) -> Result<Option<&'a str>, String> {
    value
        .map(|value| {
            value
                .as_str()
                .ok_or_else(|| format!("{at}: `{key}` must be a string, got {value}"))
        })
        .transpose()
}

#[cfg(test)]
#[path = "payload_tests.rs"]
mod tests;
