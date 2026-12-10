//! Public list prices, USD per million tokens. Costs are estimates of what the same
//! tokens would cost through the provider's API, not what a subscription charges.

use super::model::Tokens;

struct Price {
    prefix: &'static str,
    input: f64,
    output: f64,
    cache_read: f64,
    cache_write: f64,
}

const fn price(prefix: &'static str, input: f64, output: f64, cache_read: f64, cache_write: f64) -> Price {
    Price {
        prefix,
        input,
        output,
        cache_read,
        cache_write,
    }
}

const PRICES: &[Price] = &[
    // Anthropic
    price("claude-opus-4-5", 5.0, 25.0, 0.5, 6.25),
    price("claude-opus-4-6", 5.0, 25.0, 0.5, 6.25),
    price("claude-opus-4-1", 15.0, 75.0, 1.5, 18.75),
    price("claude-opus-4", 15.0, 75.0, 1.5, 18.75),
    price("claude-3-opus", 15.0, 75.0, 1.5, 18.75),
    price("claude-opus", 5.0, 25.0, 0.5, 6.25),
    price("claude-sonnet", 3.0, 15.0, 0.3, 3.75),
    price("claude-3-7-sonnet", 3.0, 15.0, 0.3, 3.75),
    price("claude-3-5-sonnet", 3.0, 15.0, 0.3, 3.75),
    price("claude-haiku-4", 1.0, 5.0, 0.1, 1.25),
    price("claude-3-5-haiku", 0.8, 4.0, 0.08, 1.0),
    price("claude-3-haiku", 0.25, 1.25, 0.03, 0.3),
    price("claude-haiku", 1.0, 5.0, 0.1, 1.25),
    // OpenAI, short-context Standard rates; cache writes use the 30-minute write price
    price("gpt-6-2-astra", 8.0, 40.0, 0.4, 10.0),
    price("gpt-6-2-sol", 2.0, 10.0, 0.1, 2.5),
    price("gpt-6-1-sol", 2.0, 10.0, 0.1, 2.5),
    price("gpt-6-1-terra", 1.0, 5.0, 0.05, 1.25),
    price("gpt-6-astra", 10.0, 50.0, 1.0, 12.5),
    price("gpt-6-sol", 2.0, 10.0, 0.2, 2.5),
    price("gpt-6-luna", 0.1, 0.5, 0.01, 0.125),
    price("gpt-5-6-sol", 5.0, 30.0, 0.5, 6.25),
    price("gpt-5-6-terra", 2.0, 12.0, 0.2, 2.5),
    price("gpt-5-6-luna", 0.2, 1.2, 0.02, 0.25),
    price("gpt-5-5-pro", 30.0, 180.0, 0.0, 0.0),
    price("gpt-5-5", 5.0, 30.0, 0.5, 0.0),
    price("gpt-5-4-pro", 30.0, 180.0, 0.0, 0.0),
    price("gpt-5-4-mini", 0.75, 4.5, 0.075, 0.0),
    price("gpt-5-4-nano", 0.2, 1.25, 0.02, 0.0),
    price("gpt-5-4", 2.5, 15.0, 0.25, 0.0),
    price("gpt-5-2-pro", 21.0, 168.0, 0.0, 0.0),
    price("gpt-5-2", 1.75, 14.0, 0.175, 0.0),
    price("gpt-5-1", 1.25, 10.0, 0.125, 0.0),
    price("gpt-5-pro", 15.0, 120.0, 0.0, 0.0),
    price("gpt-5-mini", 0.25, 2.0, 0.025, 0.0),
    price("gpt-5-nano", 0.05, 0.4, 0.005, 0.0),
    price("gpt-5", 1.25, 10.0, 0.125, 0.0),
    price("o3-pro", 20.0, 80.0, 0.0, 0.0),
    price("gpt-4-1-mini", 0.4, 1.6, 0.1, 0.0),
    price("gpt-4-1-nano", 0.1, 0.4, 0.025, 0.0),
    price("gpt-4-1", 2.0, 8.0, 0.5, 0.0),
    price("gpt-4o-mini", 0.15, 0.6, 0.075, 0.0),
    price("gpt-4o", 2.5, 10.0, 1.25, 0.0),
    price("o4-mini", 1.1, 4.4, 0.275, 0.0),
    price("o3-mini", 1.1, 4.4, 0.55, 0.0),
    price("o3", 2.0, 8.0, 0.5, 0.0),
    price("codex-mini", 1.5, 6.0, 0.375, 0.0),
    // Google
    price("gemini-3-pro", 2.0, 12.0, 0.2, 0.0),
    price("gemini-3-flash", 0.5, 3.0, 0.05, 0.0),
    price("gemini-2-5-pro", 1.25, 10.0, 0.31, 0.0),
    price("gemini-2-5-flash-lite", 0.1, 0.4, 0.025, 0.0),
    price("gemini-2-5-flash", 0.3, 2.5, 0.075, 0.0),
    price("gemini-2-0-flash-lite", 0.075, 0.3, 0.019, 0.0),
    price("gemini-2-0-flash", 0.1, 0.4, 0.025, 0.0),
    // xAI
    price("grok-code-fast", 0.2, 1.5, 0.02, 0.0),
    price("grok-4-fast", 0.2, 0.5, 0.05, 0.0),
    price("grok-4-1-fast", 0.2, 0.5, 0.05, 0.0),
    price("grok-4", 3.0, 15.0, 0.75, 0.0),
    price("grok-3-mini", 0.3, 0.5, 0.075, 0.0),
    price("grok-3", 3.0, 15.0, 0.75, 0.0),
    // DeepSeek and others that turn up through OpenCode
    price("deepseek-chat", 0.28, 0.42, 0.028, 0.0),
    price("deepseek-reasoner", 0.28, 0.42, 0.028, 0.0),
    price("kimi-k2", 0.6, 2.5, 0.15, 0.0),
    price("glm-4-6", 0.6, 2.2, 0.11, 0.0),
    price("qwen3-coder", 0.45, 1.8, 0.0, 0.0),
];

/// Lower-cases a model name, drops a provider prefix such as `anthropic/` or
/// `anthropic.`, and turns dots into dashes so `claude-opus-4.5` and `claude-opus-4-5` match.
pub fn normalize(model: &str) -> String {
    let lower = model.trim().to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower).replace(['.', '_'], "-");
    match name.strip_prefix("anthropic-") {
        Some(rest) => rest.to_string(),
        None => name,
    }
}

fn find(model: &str) -> Option<&'static Price> {
    let name = normalize(model);
    if name.is_empty() {
        return None;
    }
    let mut best: Option<&Price> = None;
    for price in PRICES {
        if starts_with_word(&name, price.prefix)
            && best.is_none_or(|current| price.prefix.len() > current.prefix.len())
        {
            best = Some(price);
        }
    }
    best
}

/// `gpt-5` matches `gpt-5-codex` and `gpt-5-2025-08-07`, but `gpt-5-2` does not match `gpt-5-2025-08-07`.
fn starts_with_word(name: &str, prefix: &str) -> bool {
    let Some(rest) = name.strip_prefix(prefix) else {
        return false;
    };
    rest.is_empty() || rest.starts_with('-')
}

/// Estimated cost in USD, or `None` for a model that is not in the table.
pub fn cost(model: &str, tokens: &Tokens) -> Option<f64> {
    let price = find(model)?;
    let cache_write_rate = if price.cache_write > 0.0 {
        price.cache_write
    } else {
        price.input
    };
    Some(
        (tokens.input as f64 * price.input
            + tokens.output as f64 * price.output
            + tokens.cache_read as f64 * price.cache_read
            + tokens.cache_write as f64 * cache_write_rate)
            / 1_000_000.0,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(input: u64, output: u64, cache_read: u64, cache_write: u64) -> Tokens {
        Tokens {
            input,
            output,
            cache_read,
            cache_write,
            reasoning: 0,
        }
    }

    #[test]
    fn the_longest_prefix_wins() {
        let million = tokens(1_000_000, 0, 0, 0);
        assert_eq!(cost("claude-opus-4-1-20250805", &million), Some(15.0));
        assert_eq!(cost("claude-opus-4-20250514", &million), Some(15.0));
        assert_eq!(cost("claude-opus-4-5-20251101", &million), Some(5.0));
        assert_eq!(cost("gpt-5-2025-08-07", &million), Some(1.25));
        assert_eq!(cost("gpt-5.2-codex", &million), Some(1.75));
        assert_eq!(cost("claude-opus-4.5", &million), Some(5.0));
        assert_eq!(cost("gpt-5-mini", &million), Some(0.25));
        assert_eq!(cost("gpt-5-codex", &million), Some(1.25));
        assert_eq!(cost("gemini-2.5-flash-lite", &million), Some(0.1));
        assert_eq!(cost("anthropic/claude-sonnet-4-5", &million), Some(3.0));
        assert_eq!(cost("gpt-6.1-sol", &million), Some(2.0));
        assert_eq!(cost("gpt-6-astra", &million), Some(10.0));
        assert_eq!(cost("gpt-6-luna", &million), Some(0.1));
        assert_eq!(cost("gpt-5.5", &million), Some(5.0));
        assert_eq!(cost("gpt-5.4-mini", &million), Some(0.75));
    }

    #[test]
    fn unknown_models_have_no_price() {
        assert_eq!(cost("my-local-model", &tokens(10, 10, 0, 0)), None);
        assert_eq!(cost("", &tokens(10, 10, 0, 0)), None);
    }

    #[test]
    fn cache_tokens_use_their_own_rate() {
        let cost = cost("claude-sonnet-4", &tokens(0, 0, 1_000_000, 1_000_000)).unwrap();
        assert!((cost - 4.05).abs() < 1e-9);
    }
}
