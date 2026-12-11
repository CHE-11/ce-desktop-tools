pub mod claude;
pub mod codex;
pub mod copilot;
pub mod cursor;
pub mod gemini;
pub mod grok;
pub mod opencode;

use std::path::Path;
use std::sync::Arc;

use serde_json::Value;

use super::model::Tokens;

/// A number that may be stored as an integer, a float, or a numeric string.
pub fn num(value: &Value, key: &str) -> Option<u64> {
    let field = value.get(key)?;
    field
        .as_u64()
        .or_else(|| {
            field
                .as_f64()
                .filter(|number| number.is_finite())
                .map(|number| number.max(0.0) as u64)
        })
        .or_else(|| field.as_str()?.trim().parse().ok())
}

pub fn first_num(value: &Value, keys: &[&str]) -> Option<u64> {
    keys.iter().find_map(|key| num(value, key))
}

pub fn float(value: &Value, key: &str) -> Option<f64> {
    let field = value.get(key)?;
    field
        .as_f64()
        .or_else(|| field.as_str()?.trim().trim_start_matches('$').parse().ok())
        .filter(|number| number.is_finite())
}

pub fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)?
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

pub fn first_text<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|key| text(value, key))
}

/// Keeps one shared copy of a repeated string, such as the session id on every line of a log.
pub fn reuse(slot: &mut Option<Arc<str>>, value: &str) -> Arc<str> {
    match slot {
        Some(current) if current.as_ref() == value => Arc::clone(current),
        _ => {
            let next: Arc<str> = Arc::from(value);
            *slot = Some(Arc::clone(&next));
            next
        }
    }
}

pub fn file_stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_string()
}

/// Token fields from a usage object in any of the common shapes: Anthropic
/// (`input_tokens`, `cache_read_input_tokens`), OpenAI (`prompt_tokens` that include
/// cached tokens), or camelCase.
pub fn generic_tokens(usage: &Value) -> Option<Tokens> {
    if !usage.is_object() {
        return None;
    }
    let input_raw = first_num(
        usage,
        &[
            "input_tokens",
            "inputTokens",
            "prompt_tokens",
            "promptTokens",
        ],
    );
    let output = first_num(
        usage,
        &[
            "output_tokens",
            "outputTokens",
            "completion_tokens",
            "completionTokens",
        ],
    );
    if input_raw.is_none() && output.is_none() {
        return None;
    }
    let details_cached = ["prompt_tokens_details", "input_tokens_details"]
        .iter()
        .find_map(|key| {
            usage
                .get(*key)
                .and_then(|details| num(details, "cached_tokens"))
        });
    let cached = first_num(
        usage,
        &[
            "cache_read_input_tokens",
            "cached_input_tokens",
            "cacheReadTokens",
            "cacheReadInputTokens",
            "cached_tokens",
            "cachedTokens",
        ],
    )
    .or(details_cached)
    .unwrap_or(0);
    let cache_write = first_num(
        usage,
        &[
            "cache_creation_input_tokens",
            "cache_write_input_tokens",
            "cacheWriteTokens",
            "cacheCreationInputTokens",
        ],
    )
    .unwrap_or(0);
    let reasoning = first_num(
        usage,
        &[
            "reasoning_tokens",
            "reasoningTokens",
            "reasoning_output_tokens",
        ],
    )
    .or_else(|| {
        ["completion_tokens_details", "output_tokens_details"]
            .iter()
            .find_map(|key| {
                usage
                    .get(*key)
                    .and_then(|details| num(details, "reasoning_tokens"))
            })
    })
    .unwrap_or(0);
    let includes_cached = usage.get("prompt_tokens").is_some()
        || usage.get("promptTokens").is_some()
        || usage.get("cached_input_tokens").is_some()
        || details_cached.is_some();
    let input_raw = input_raw.unwrap_or(0);
    Some(Tokens {
        input: if includes_cached {
            input_raw.saturating_sub(cached)
        } else {
            input_raw
        },
        output: output.unwrap_or(0),
        cache_read: cached,
        cache_write,
        reasoning,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn openai_prompt_tokens_include_cached_tokens() {
        let tokens = generic_tokens(&json!({
            "prompt_tokens": 1000,
            "completion_tokens": 50,
            "prompt_tokens_details": { "cached_tokens": 800 },
            "completion_tokens_details": { "reasoning_tokens": 20 }
        }))
        .unwrap();
        assert_eq!(tokens.input, 200);
        assert_eq!(tokens.cache_read, 800);
        assert_eq!(tokens.output, 50);
        assert_eq!(tokens.reasoning, 20);
    }

    #[test]
    fn anthropic_input_tokens_exclude_cached_tokens() {
        let tokens = generic_tokens(&json!({
            "input_tokens": 10,
            "output_tokens": 5,
            "cache_read_input_tokens": 300,
            "cache_creation_input_tokens": 40
        }))
        .unwrap();
        assert_eq!(tokens.input, 10);
        assert_eq!(tokens.cache_read, 300);
        assert_eq!(tokens.cache_write, 40);
        assert_eq!(tokens.total(), 355);
    }

    #[test]
    fn objects_without_token_fields_are_not_usage() {
        assert!(generic_tokens(&json!({ "elapsed_ms": 4 })).is_none());
        assert!(generic_tokens(&json!(3)).is_none());
    }
}
