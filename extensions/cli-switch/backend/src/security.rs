use crate::model::{
    AuthMode, BackupFileSummary, BackupSnapshot, BackupView, ProfileView, StoreData, StoredProfile,
};
use base64::Engine;
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Compute lowercase hex SHA-256 digest.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Short non-reversible fingerprint (first 12 chars of SHA-256 hex).
pub fn fingerprint(raw: &str) -> String {
    sha256_hex(raw.as_bytes())[..12].to_string()
}

/// Mask an API key for UI display without exposing the secret.
pub fn mask_api_key(secret: &str) -> String {
    let trimmed = secret.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    if chars.len() <= 8 {
        return "••••••••".to_string();
    }
    let prefix: String = chars[..3].iter().collect();
    let suffix: String = chars[chars.len() - 4..].iter().collect();
    format!("{prefix}••••{suffix}")
}

/// Mask OAuth credentials: NEVER reveal any substring of access/refresh token.
pub fn mask_oauth_secret(raw: &str) -> String {
    format!("oauth#{}", &fingerprint(raw)[..8])
}

/// Collect all known secrets from the store and extra strings so they can be stripped from any error/output.
pub fn collect_known_secrets(store: &StoreData) -> Vec<String> {
    let mut secrets = Vec::new();
    for profile in &store.profiles {
        if let Some(key) = &profile.secret.api_key {
            if key.len() >= 6 {
                secrets.push(key.clone());
            }
        }
        if let Some(raw) = &profile.secret.oauth_raw {
            extract_secret_tokens_from_raw(raw, &mut secrets);
        }
    }
    secrets
}

pub fn extract_secret_tokens_from_raw(raw: &str, out: &mut Vec<String>) {
    let trimmed = raw.trim();
    if trimmed.len() >= 8 {
        out.push(trimmed.to_string());
    }
    if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
        collect_json_secret_strings(&val, out);
    }
}

fn collect_json_secret_strings(val: &Value, out: &mut Vec<String>) {
    match val {
        Value::Object(map) => {
            for (k, v) in map {
                let lower = k.to_ascii_lowercase();
                let is_non_secret_meta = matches!(
                    lower.as_str(),
                    "id_token_email"
                        | "token_type"
                        | "tokentype"
                        | "token_uri"
                        | "token_endpoint"
                        | "auth_method"
                        | "auth_mode"
                        | "expiry"
                        | "expires_in"
                        | "expires_at"
                        | "expiresat"
                        | "writer_id"
                );
                let is_secret_key = !is_non_secret_meta
                    && (lower.contains("token")
                        || lower.contains("secret")
                        || lower.contains("key")
                        || lower.contains("password")
                        || lower.contains("credential")
                        || lower.contains("authorization"));
                if is_secret_key {
                    if let Some(s) = v.as_str() {
                        if s.len() >= 6 {
                            out.push(s.to_string());
                        }
                    }
                }
                collect_json_secret_strings(v, out);
            }
        }
        Value::Array(arr) => {
            for item in arr {
                collect_json_secret_strings(item, out);
            }
        }
        _ => {}
    }
}

/// Format a `toml_edit::TomlError` safely with ONLY error type and 1-based line/column,
/// NEVER including raw file content or parser source snippets (prevents secret leakage on corrupted files).
pub fn format_toml_parse_error(raw: &str, err: &toml_edit::TomlError) -> String {
    if let Some(span) = err.span() {
        let mut offset = span.start.min(raw.len());
        while offset > 0 && !raw.is_char_boundary(offset) {
            offset -= 1;
        }
        let prefix = &raw[..offset];
        let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
        let line_start = prefix.rfind('\n').map(|i| i + 1).unwrap_or(0);
        let col = prefix[line_start..].chars().count() + 1;
        format!("TOML syntax error at line {line}, column {col}")
    } else {
        "TOML syntax error".to_string()
    }
}

/// Format a `serde_json::Error` safely with ONLY error category and 1-based line/column,
/// NEVER echoing raw file values.
pub fn format_json_parse_error(err: &serde_json::Error) -> String {
    let kind = match err.classify() {
        serde_json::error::Category::Eof => "unexpected end of JSON",
        serde_json::error::Category::Syntax => "JSON syntax error",
        serde_json::error::Category::Data => "invalid JSON data",
        serde_json::error::Category::Io => "JSON I/O error",
    };
    let line = err.line();
    let col = err.column();
    if line > 0 {
        format!("{kind} at line {line}, column {col}")
    } else {
        kind.to_string()
    }
}

/// Redact known secret literals plus common token/key patterns from arbitrary text.
pub fn redact_sensitive(input: &str, known_secrets: &[String]) -> String {
    let mut text = input.to_string();

    // Sort longest first so partial substrings don't break full replacements.
    let mut sorted: Vec<&String> = known_secrets.iter().filter(|s| s.len() >= 6).collect();
    sorted.sort_by(|a, b| b.len().cmp(&a.len()));
    for secret in sorted {
        if text.contains(secret.as_str()) {
            text = text.replace(secret.as_str(), "[REDACTED]");
        }
    }

    // Redact common bearer / JWT / API key prefixes even if not in store (e.g., from CLI output).
    text = redact_prefixed_tokens(&text, "sk-ant-");
    text = redact_prefixed_tokens(&text, "sk-proj-");
    text = redact_prefixed_tokens(&text, "sk-");
    text = redact_prefixed_tokens(&text, "ya29.");
    text = redact_prefixed_tokens(&text, "1//");
    text = redact_prefixed_tokens(&text, "AIza");
    text = redact_prefixed_tokens(&text, "eyJ");
    text = redact_bearer_tokens(&text);
    text = redact_json_secret_fields(&text);
    text = redact_kv_secret_assignments(&text);
    text
}

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | '+' | '=')
}

fn redact_prefixed_tokens(input: &str, prefix: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(idx) = rest.find(prefix) {
        result.push_str(&rest[..idx]);
        let after = &rest[idx..];
        let token_len = after
            .char_indices()
            .take_while(|(_, c)| is_token_char(*c))
            .last()
            .map(|(i, c)| i + c.len_utf8())
            .unwrap_or(0);
        if token_len >= prefix.len() + 6 {
            result.push_str("[REDACTED]");
            rest = &after[token_len..];
        } else {
            result.push_str(prefix);
            rest = &after[prefix.len()..];
        }
    }
    result.push_str(rest);
    result
}

fn redact_bearer_tokens(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let mut rest = input;
    let needle = "Bearer ";
    while let Some(idx) = rest.find(needle) {
        result.push_str(&rest[..idx + needle.len()]);
        let after = &rest[idx + needle.len()..];
        let token_len = after
            .char_indices()
            .take_while(|(_, c)| is_token_char(*c))
            .last()
            .map(|(i, c)| i + c.len_utf8())
            .unwrap_or(0);
        if token_len >= 6 {
            result.push_str("[REDACTED]");
            rest = &after[token_len..];
        } else {
            rest = after;
        }
    }
    result.push_str(rest);
    result
}

fn redact_json_secret_fields(input: &str) -> String {
    let keys = [
        "access_token",
        "refresh_token",
        "id_token",
        "api_key",
        "apiKey",
        "accessToken",
        "refreshToken",
        "experimental_bearer_token",
        "bearer_token",
        "OPENAI_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
        "ANTHROPIC_API_KEY",
        "token",
        "secret",
    ];
    let mut out = input.to_string();
    for key in keys {
        let pattern = format!("\"{key}\"");
        let mut cursor = 0;
        let mut rebuilt = String::with_capacity(out.len());
        while let Some(rel) = out[cursor..].find(&pattern) {
            let start = cursor + rel + pattern.len();
            rebuilt.push_str(&out[cursor..start]);
            let tail = &out[start..];
            // Match optional whitespace, ':', optional whitespace, '"'
            let bytes = tail.as_bytes();
            let mut i = 0;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && bytes[i] == b':' {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                if i < bytes.len() && bytes[i] == b'"' {
                    rebuilt.push_str(&tail[..=i]);
                    let val_start = i + 1;
                    let mut j = val_start;
                    let mut escaped = false;
                    while j < bytes.len() && bytes[j] != b'\n' && bytes[j] != b'\r' {
                        if escaped {
                            escaped = false;
                        } else if bytes[j] == b'\\' {
                            escaped = true;
                        } else if bytes[j] == b'"' {
                            break;
                        }
                        j += 1;
                    }
                    if j < bytes.len() && bytes[j] == b'"' {
                        rebuilt.push_str("[REDACTED]\"");
                        cursor = start + j + 1;
                        continue;
                    } else {
                        // Unclosed quote: redact up to line end so broken JSON never leaks secrets.
                        rebuilt.push_str("[REDACTED]");
                        cursor = start + j;
                        continue;
                    }
                }
            }
            cursor = start;
        }
        rebuilt.push_str(&out[cursor..]);
        out = rebuilt;
    }
    out
}

/// Defense-in-depth redaction for TOML/env key=value secret assignments (including unclosed quotes).
fn redact_kv_secret_assignments(input: &str) -> String {
    let keys = [
        "experimental_bearer_token",
        "bearer_token",
        "access_token",
        "refresh_token",
        "id_token",
        "api_key",
        "OPENAI_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
        "ANTHROPIC_API_KEY",
        "token",
        "secret",
    ];
    let mut out = input.to_string();
    for key in keys {
        let mut cursor = 0;
        let mut rebuilt = String::with_capacity(out.len());
        while let Some(rel) = out[cursor..].find(key) {
            let key_start = cursor + rel;
            let key_end = key_start + key.len();
            let prev_ok = key_start == 0
                || !out.as_bytes()[key_start - 1].is_ascii_alphanumeric()
                    && out.as_bytes()[key_start - 1] != b'_';
            rebuilt.push_str(&out[cursor..key_end]);
            if !prev_ok {
                cursor = key_end;
                continue;
            }
            let tail = &out[key_end..];
            let bytes = tail.as_bytes();
            let mut i = 0;
            while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
                i += 1;
            }
            if i < bytes.len() && bytes[i] == b'=' {
                i += 1;
                while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
                    i += 1;
                }
                if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                    let quote = bytes[i];
                    rebuilt.push_str(&tail[..=i]);
                    let mut j = i + 1;
                    let mut escaped = false;
                    while j < bytes.len() && bytes[j] != b'\n' && bytes[j] != b'\r' {
                        if quote == b'"' && escaped {
                            escaped = false;
                        } else if quote == b'"' && bytes[j] == b'\\' {
                            escaped = true;
                        } else if bytes[j] == quote {
                            break;
                        }
                        j += 1;
                    }
                    if j < bytes.len() && bytes[j] == quote {
                        rebuilt.push_str("[REDACTED]");
                        rebuilt.push(quote as char);
                        cursor = key_end + j + 1;
                        continue;
                    } else {
                        rebuilt.push_str("[REDACTED]");
                        cursor = key_end + j;
                        continue;
                    }
                } else if i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b'\r' {
                    rebuilt.push_str(&tail[..i]);
                    let mut j = i;
                    while j < bytes.len()
                        && !bytes[j].is_ascii_whitespace()
                        && bytes[j] != b'#'
                        && bytes[j] != b','
                    {
                        j += 1;
                    }
                    rebuilt.push_str("[REDACTED]");
                    cursor = key_end + j;
                    continue;
                }
            }
            cursor = key_end;
        }
        rebuilt.push_str(&out[cursor..]);
        out = rebuilt;
    }
    out
}

/// Convert internal StoredProfile to whitelisted public ProfileView (NEVER exposes secrets).
pub fn to_profile_view(profile: &StoredProfile, active_id: Option<&str>) -> ProfileView {
    let (has_secret, secret_masked) = match profile.mode {
        AuthMode::ApiRelay => match profile.secret.api_key.as_deref() {
            Some(k) if !k.trim().is_empty() => (true, Some(mask_api_key(k))),
            _ => (false, None),
        },
        AuthMode::OauthSnapshot => match profile.secret.oauth_raw.as_deref() {
            Some(raw) if !raw.trim().is_empty() => (true, Some(mask_oauth_secret(raw))),
            _ => (false, None),
        },
    };

    let mut config = profile.config.clone();
    if profile.mode == AuthMode::OauthSnapshot {
        let (resolved_id, resolved_label) = resolve_stored_oauth_identity(profile);
        if config.account_id.is_none() {
            config.account_id = resolved_id;
        }
        if config.account_label.is_none() {
            config.account_label = resolved_label;
        }
    }

    ProfileView {
        id: profile.id.clone(),
        cli: profile.cli,
        mode: profile.mode,
        name: profile.name.clone(),
        notes: profile.notes.clone(),
        config,
        has_secret,
        secret_masked,
        is_active: active_id == Some(profile.id.as_str()),
        created_at: profile.created_at.clone(),
        updated_at: profile.updated_at.clone(),
    }
}

/// Convert internal BackupSnapshot to whitelisted public BackupView (NEVER exposes file contents).
pub fn to_backup_view(snapshot: &BackupSnapshot) -> BackupView {
    BackupView {
        id: snapshot.id.clone(),
        cli: snapshot.cli,
        created_at: snapshot.created_at.clone(),
        source: snapshot.source.clone(),
        reason: snapshot.reason.clone(),
        previous_active_profile_id: snapshot.previous_active_profile_id.clone(),
        target_profile_id: snapshot.target_profile_id.clone(),
        unmanaged_detected: snapshot.unmanaged_detected,
        file_count: snapshot.files.len(),
        files: snapshot
            .files
            .iter()
            .map(|f| BackupFileSummary {
                relative_name: f.relative_name.clone(),
                existed: f.existed,
                sha256_prefix: f.sha256.as_ref().map(|h| h.chars().take(12).collect()),
            })
            .collect(),
    }
}

/// Resolve effective OAuth `(account_id, account_label)` for a stored profile,
/// falling back to re-parsing `secret.oauth_raw` when older snapshots were saved
/// before the provider's identity fields were recognized.
pub fn resolve_stored_oauth_identity(profile: &StoredProfile) -> (Option<String>, Option<String>) {
    let mut account_id = profile
        .config
        .account_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let mut account_label = profile
        .config
        .account_label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if account_id.is_none() || account_label.is_none() {
        if let Some(raw) = profile.secret.oauth_raw.as_deref() {
            let (parsed_id, parsed_label) = extract_oauth_identity(raw);
            if account_id.is_none() {
                account_id = parsed_id;
            }
            if account_label.is_none() {
                account_label = parsed_label;
            }
        }
    }

    (account_id, account_label)
}

/// Extract a non-secret account identity (`account_id`, `account_label`) from OAuth JSON / JWT payloads.
/// Used by Q1 to reliably distinguish refresh token rotation of the SAME account from switching accounts.
pub fn extract_oauth_identity(raw: &str) -> (Option<String>, Option<String>) {
    let Ok(val) = serde_json::from_str::<Value>(raw.trim()) else {
        return (None, None);
    };

    // 1. Direct email / account id fields at top-level or nested under known non-secret sections.
    let direct_email = find_string_paths(
        &val,
        &[
            &["id_token_email"],
            &["email"],
            &["account_email"],
            &["token", "id_token_email"],
            &["token", "email"],
            &["tokens", "email"],
            &["user", "email"],
            &["account", "email"],
            &["claudeAiOauth", "email"],
            &["claudeAiOauth", "emailAddress"],
            &["oauthAccount", "emailAddress"],
        ],
    );

    let direct_id = find_string_paths(
        &val,
        &[
            &["account_id"],
            &["accountId"],
            &["accountUuid"],
            &["organizationUuid"],
            &["sub"],
            &["user_id"],
            &["userId"],
            &["token", "account_id"],
            &["token", "sub"],
            &["tokens", "account_id"],
            &["claudeAiOauth", "accountUuid"],
            &["claudeAiOauth", "organizationUuid"],
            &["claudeAiOauth", "sub"],
            &["oauthAccount", "accountUuid"],
            &["oauthAccount", "organizationUuid"],
        ],
    );

    // 2. Inspect JWT payload claims (middle base64url segment) of id_token or access_token WITHOUT exposing the token.
    let mut jwt_id = None;
    let mut jwt_email = None;
    for path in &[
        &["id_token"][..],
        &["idToken"][..],
        &["token", "id_token"][..],
        &["token", "access_token"][..],
        &["tokens", "id_token"][..],
        &["tokens", "access_token"][..],
        &["access_token"][..],
        &["claudeAiOauth", "accessToken"][..],
    ] {
        if let Some(tok) = find_string_path(&val, path) {
            if let Some(claims) = decode_jwt_claims(&tok) {
                if jwt_email.is_none() {
                    jwt_email = find_string_paths(
                        &claims,
                        &[
                            &["email"],
                            &["https://api.openai.com/profile", "email"],
                            &["preferred_username"],
                        ],
                    );
                }
                if jwt_id.is_none() {
                    jwt_id = find_string_paths(
                        &claims,
                        &[
                            &["https://api.openai.com/auth", "chatgpt_account_id"],
                            &["https://api.openai.com/auth", "chatgpt_user_id"],
                            &["account_id"],
                            &["sub"],
                        ],
                    );
                }
            }
        }
    }

    let email = direct_email.or(jwt_email);
    let id = direct_id.or(jwt_id).or_else(|| email.clone());
    let label = email.or_else(|| id.clone());
    (id, label)
}

fn find_string_paths(val: &Value, paths: &[&[&str]]) -> Option<String> {
    for path in paths {
        if let Some(s) = find_string_path(val, path) {
            if !s.trim().is_empty() {
                return Some(s);
            }
        }
    }
    None
}

fn find_string_path(val: &Value, path: &[&str]) -> Option<String> {
    let mut cur = val;
    for key in path {
        cur = cur.get(*key)?;
    }
    cur.as_str().map(|s| s.trim().to_string())
}

fn decode_jwt_claims(token: &str) -> Option<Value> {
    let mut parts = token.split('.');
    let _header = parts.next()?;
    let payload = parts.next()?;
    let _sig = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(payload))
        .ok()?;
    serde_json::from_slice(&decoded).ok()
}
