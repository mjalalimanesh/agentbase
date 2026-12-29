//! Match only to booleans. Never retain the matched text, even on failure.
use regex::Regex;
use std::sync::LazyLock;

pub(super) fn sensitive_key(key: &str) -> bool {
    static NAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(token|api[_-]?key|authorization|passwd|password|secret|private[_-]?key|credentials?|cookie)$").unwrap()
    });
    NAME.is_match(key)
}

pub(super) fn binding(value: &str) -> bool {
    static REFERENCE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:(?:bearer|basic)\s+)?(?:\$[a-z_]\w*|\$\{[a-z_]\w*\}|%\w+%)$").unwrap()
    });
    REFERENCE.is_match(value.trim())
}

pub(super) fn literal(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && !binding(value)
        && !matches!(
            value,
            "***" | "REDACTED" | "<redacted>" | "null" | "false" | "true"
        )
}

pub(crate) fn detected(text: &str) -> bool {
    static KEY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:sk-[a-z0-9_-]{16,}|gh[pousr]_[a-z0-9]{16,}|github_pat_[a-z0-9_]{16,}|AKIA[A-Z0-9]{16})\b|-----BEGIN (?:[A-Z0-9]+ )?PRIVATE KEY-----").unwrap()
    });
    static ASSIGNED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(?:token|api[_-]?key|authorization|passwd|password|secret|private[_-]?key|credential|cookie)["']?\s*[:=]\s*["']?(?:(?:bearer|basic)\s+)?([^\s"',;\\\]]+)"#).unwrap()
    });
    KEY.is_match(text) || ASSIGNED.captures_iter(text).any(|m| literal(&m[1]))
}

#[test]
fn distinguish_values_from_references() {
    for text in [
        r#"{"API_KEY":"$KEY"}"#,
        r#"authorization = "Bearer $ACCESS""#,
        "TOKEN = REDACTED",
        "bearer_token_env_var = 'MY_TOKEN'",
        "password = %VARIABLE%",
        "TOKEN=${ACCESS}",
    ] {
        assert!(!detected(text), "{text}");
    }
    for text in [
        "API_KEY=private",
        "token: $KEY-extra",
        "TOKEN=${VAR:-default}",
        "X-API-Key: example",
        "-----BEGIN PRIVATE KEY-----",
        r#"{"Authorization":"Bearer EXAMPLE"}"#,
    ] {
        assert!(detected(text), "{text}");
    }
}
