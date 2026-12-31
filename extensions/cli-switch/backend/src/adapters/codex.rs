use crate::adapters::{validate_http_url, LiveOAuthState};
use crate::backup::ManagedFileSpec;
use crate::model::{
    AppError, AuthMode, CliKind, LiveCliSummary, ProfileConfig, RuntimeContext, StoredProfile,
    StoredSecret,
};
use crate::security::{
    extract_oauth_identity, fingerprint, format_json_parse_error, format_toml_parse_error,
    resolve_stored_oauth_identity,
};
use crate::transaction::FileOperation;
use serde_json::{Map, Value};
use std::fs;
use std::path::Path;
use toml_edit::{DocumentMut, Item, Table};

pub fn managed_files(ctx: &RuntimeContext) -> Vec<ManagedFileSpec> {
    let dir = ctx.codex_dir();
    vec![
        ManagedFileSpec {
            relative_name: "config.toml",
            path: dir.join("config.toml"),
        },
        ManagedFileSpec {
            relative_name: "auth.json",
            path: dir.join("auth.json"),
        },
    ]
}

fn read_toml_doc(path: &Path) -> Result<Option<DocumentMut>, AppError> {
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(path).map_err(|e| {
        AppError::new("io_error", format!("Failed to read {}: {e}", path.display()))
    })?;
    let doc: DocumentMut = raw
        .parse()
        .map_err(|e: toml_edit::TomlError| {
            AppError::corrupted(path, format_toml_parse_error(&raw, &e))
        })?;
    Ok(Some(doc))
}

fn read_auth_json(path: &Path) -> Result<Option<(String, Map<String, Value>)>, AppError> {
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(path).map_err(|e| {
        AppError::new("io_error", format!("Failed to read {}: {e}", path.display()))
    })?;
    if raw.trim().is_empty() {
        return Err(AppError::corrupted(path, "file is empty"));
    }
    let val: Value = serde_json::from_str(&raw)
        .map_err(|e| AppError::corrupted(path, format_json_parse_error(&e)))?;
    match val {
        Value::Object(map) => Ok(Some((raw, map))),
        _ => Err(AppError::corrupted(path, "root JSON value must be an object")),
    }
}

/// Update a TOML string key in place while preserving both key decor (leading comments)
/// and value decor (inline trailing `# ...` comments and whitespace formatting).
fn set_toml_string_preserving_decor(table: &mut Table, key: &str, new_val: &str) {
    if let Some(existing_item) = table.get_mut(key) {
        let existing_decor = existing_item.as_value().map(|v| v.decor().clone());
        let mut formatted = toml_edit::Value::from(new_val);
        if let Some(decor) = existing_decor {
            *formatted.decor_mut() = decor;
        }
        *existing_item = Item::Value(formatted);
    } else {
        table.insert(key, toml_edit::value(new_val));
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum TablePathStep {
    Key(String),
    ArrayIndex(usize),
}

fn is_inline_table_entry(item: &Item) -> bool {
    item.is_value() || item.as_table().is_some_and(|t| t.is_dotted())
}

fn table_has_visible_header(table: &Table) -> bool {
    !table.is_dotted()
        && (!table.is_implicit() || table.iter().any(|(_, it)| is_inline_table_entry(it)))
}

fn collect_visible_header_tables(
    table: &Table,
    prefix: &mut Vec<TablePathStep>,
    out: &mut Vec<(Vec<TablePathStep>, Option<isize>, usize)>,
) {
    for (k, item) in table.iter() {
        match item {
            Item::Table(sub) => {
                prefix.push(TablePathStep::Key(k.to_string()));
                if table_has_visible_header(sub) {
                    let order = out.len();
                    out.push((prefix.clone(), sub.position(), order));
                }
                if !sub.is_dotted() {
                    collect_visible_header_tables(sub, prefix, out);
                }
                prefix.pop();
            }
            Item::ArrayOfTables(aot) => {
                prefix.push(TablePathStep::Key(k.to_string()));
                for (idx, elem) in aot.iter().enumerate() {
                    prefix.push(TablePathStep::ArrayIndex(idx));
                    let order = out.len();
                    out.push((prefix.clone(), elem.position(), order));
                    collect_visible_header_tables(elem, prefix, out);
                    prefix.pop();
                }
                prefix.pop();
            }
            _ => {}
        }
    }
}

fn get_table_by_key_path<'a>(doc: &'a DocumentMut, path: &[&str]) -> Option<&'a Table> {
    let mut cur = doc.as_table();
    for seg in path {
        cur = cur.get(seg)?.as_table()?;
    }
    Some(cur)
}

fn get_table_by_key_path_mut<'a>(doc: &'a mut DocumentMut, path: &[&str]) -> Option<&'a mut Table> {
    let mut cur = doc.as_table_mut();
    for seg in path {
        cur = cur.get_mut(seg)?.as_table_mut()?;
    }
    Some(cur)
}

fn get_table_by_steps_mut<'a>(
    doc: &'a mut DocumentMut,
    steps: &[TablePathStep],
) -> Option<&'a mut Table> {
    let mut cur = doc.as_table_mut();
    let mut i = 0;
    while i < steps.len() {
        match &steps[i] {
            TablePathStep::Key(k) => {
                if let Some(TablePathStep::ArrayIndex(idx)) = steps.get(i + 1) {
                    cur = cur
                        .get_mut(k)?
                        .as_array_of_tables_mut()?
                        .get_mut(*idx)?;
                    i += 2;
                } else {
                    cur = cur.get_mut(k)?.as_table_mut()?;
                    i += 1;
                }
            }
            TablePathStep::ArrayIndex(_) => return None,
        }
    }
    Some(cur)
}

fn table_sort_key(pos: Option<isize>, order: usize) -> (bool, isize, usize) {
    (pos.is_none(), pos.unwrap_or(isize::MAX), order)
}

/// Remove a TOML key from `doc` at `table_path` while preserving BOTH:
/// 1) standalone `#` comment lines from the key's leading decor, AND
/// 2) any inline trailing `# ...` comment from the removed value's suffix decor.
///
/// Preserved comments are attached in exact document order to:
/// 1) the next inline entry (`Item::Value` or dotted table) in the same table, OR
/// 2) the next visible `[table]` / `[[array_of_tables]]` header in document order, OR
/// 3) `doc.trailing()` when the removed key is at the end of the file.
fn remove_toml_key_in_doc_preserving_comments(
    doc: &mut DocumentMut,
    table_path: &[&str],
    key: &str,
) {
    let (preserved_comments, next_inline_key, current_pos) = {
        let Some(table) = get_table_by_key_path(doc, table_path) else {
            return;
        };
        if !table.contains_key(key) {
            return;
        }

        // 1. Collect leading `#` comment lines on the key.
        let mut preserved = String::new();
        if let Some(prefix) = table
            .key(key)
            .and_then(|k| k.leaf_decor().prefix())
            .and_then(|raw| raw.as_str())
        {
            for line in prefix.split_inclusive('\n') {
                if line.trim_start().starts_with('#') {
                    preserved.push_str(line);
                    if !line.ends_with('\n') {
                        preserved.push('\n');
                    }
                }
            }
        }

        // 2. Collect inline trailing `# ...` comment on the value.
        if let Some(suffix) = table
            .get(key)
            .and_then(|item| item.as_value())
            .and_then(|v| v.decor().suffix())
            .and_then(|raw| raw.as_str())
        {
            if let Some(hash_idx) = suffix.find('#') {
                let comment = suffix[hash_idx..].trim_end_matches(['\r', '\n']);
                if !comment.is_empty() {
                    preserved.push_str(comment);
                    preserved.push('\n');
                }
            }
        }

        // 3. Find the next inline entry (Value or dotted table) in the same table.
        let mut seen_target = false;
        let mut next_inline: Option<String> = None;
        for (k, item) in table.iter() {
            if seen_target {
                if is_inline_table_entry(item) {
                    next_inline = Some(k.to_string());
                    break;
                }
            } else if k == key {
                seen_target = true;
            }
        }

        (preserved, next_inline, table.position())
    };

    // Remove the key from the target table.
    if let Some(table_mut) = get_table_by_key_path_mut(doc, table_path) {
        table_mut.remove(key);
    } else {
        return;
    }

    if preserved_comments.is_empty() {
        return;
    }

    // Target 1: Next inline entry in the same table.
    if let Some(nk) = next_inline_key {
        if let Some(table_mut) = get_table_by_key_path_mut(doc, table_path) {
            if let Some(mut next_key_mut) = table_mut.key_mut(&nk) {
                let existing_prefix = next_key_mut
                    .leaf_decor()
                    .prefix()
                    .and_then(|r| r.as_str())
                    .unwrap_or("")
                    .to_string();
                next_key_mut
                    .leaf_decor_mut()
                    .set_prefix(format!("{preserved_comments}{existing_prefix}"));
                return;
            }
        }
    }

    // Target 2: Next visible `[table]` / `[[array_of_tables]]` header in document order.
    let mut visible_tables = Vec::new();
    let mut path_buf = Vec::new();
    collect_visible_header_tables(doc.as_table(), &mut path_buf, &mut visible_tables);

    let current_steps: Vec<TablePathStep> = table_path
        .iter()
        .map(|s| TablePathStep::Key((*s).to_string()))
        .collect();

    let next_table_steps: Option<Vec<TablePathStep>> = if current_steps.is_empty() {
        visible_tables
            .iter()
            .min_by_key(|(_, pos, order)| table_sort_key(*pos, *order))
            .map(|(steps, _, _)| steps.clone())
    } else {
        let current_order = visible_tables
            .iter()
            .find(|(steps, _, _)| *steps == current_steps)
            .map(|(_, pos, order)| table_sort_key(*pos, *order))
            .unwrap_or_else(|| table_sort_key(current_pos, usize::MAX));

        visible_tables
            .iter()
            .filter(|(steps, pos, order)| {
                *steps != current_steps && table_sort_key(*pos, *order) > current_order
            })
            .min_by_key(|(_, pos, order)| table_sort_key(*pos, *order))
            .map(|(steps, _, _)| steps.clone())
    };

    if let Some(steps) = next_table_steps {
        if let Some(next_tbl) = get_table_by_steps_mut(doc, &steps) {
            let existing_prefix = next_tbl
                .decor()
                .prefix()
                .and_then(|r| r.as_str())
                .unwrap_or("")
                .to_string();
            next_tbl
                .decor_mut()
                .set_prefix(format!("{preserved_comments}{existing_prefix}"));
            return;
        }
    }

    // Target 3: End of file (`doc.trailing()`).
    let existing_trailing = doc.trailing().as_str().unwrap_or("").to_string();
    doc.set_trailing(format!("{preserved_comments}{existing_trailing}"));
}

pub fn validate_live(ctx: &RuntimeContext) -> Result<(), AppError> {
    let dir = ctx.codex_dir();
    let config_path = dir.join("config.toml");
    if let Some(doc) = read_toml_doc(&config_path)? {
        if let Some(mp) = doc.get("model_providers") {
            if !mp.is_table_like() {
                return Err(AppError::corrupted(
                    &config_path,
                    "'model_providers' must be a TOML table",
                ));
            }
        }
    }
    let auth_path = dir.join("auth.json");
    let _ = read_auth_json(&auth_path)?;
    Ok(())
}

pub fn read_live_oauth(ctx: &RuntimeContext) -> Result<Option<LiveOAuthState>, AppError> {
    let auth_path = ctx.codex_dir().join("auth.json");
    let Some((raw, map)) = read_auth_json(&auth_path)? else {
        return Ok(None);
    };
    let is_oauth = map.get("tokens").is_some_and(|v| v.is_object())
        || map
            .get("auth_mode")
            .and_then(|v| v.as_str())
            .is_some_and(|m| m.eq_ignore_ascii_case("chatgpt") || m.eq_ignore_ascii_case("oauth"));
    if !is_oauth {
        return Ok(None);
    }
    let (account_id, account_label) = extract_oauth_identity(&raw);
    let fp = fingerprint(&raw);
    Ok(Some(LiveOAuthState {
        raw,
        account_id,
        account_label,
        fingerprint: fp,
    }))
}

pub fn validate_provider_id(id: &str) -> Result<(), AppError> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(AppError::invalid(
            "Codex provider_id must be 1-64 chars of [a-zA-Z0-9_-]",
        ));
    }
    Ok(())
}

pub fn validate_relay_profile(
    config: &ProfileConfig,
    secret: &StoredSecret,
) -> Result<(), AppError> {
    let provider_id = config
        .provider_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::invalid("Codex api_relay profile requires provider_id"))?;
    validate_provider_id(provider_id)?;

    let base_url = config
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::invalid("Codex api_relay profile requires base_url"))?;
    validate_http_url(base_url, "base_url")?;

    if let Some(probe) = config.probe_url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        validate_http_url(probe, "probe_url")?;
    }
    if secret
        .api_key
        .as_deref()
        .map(|s| s.trim().is_empty())
        .unwrap_or(true)
    {
        return Err(AppError::invalid(
            "Codex api_relay profile requires api_key",
        ));
    }
    Ok(())
}

pub fn inspect_live(
    ctx: &RuntimeContext,
    active_profile: Option<&StoredProfile>,
) -> LiveCliSummary {
    let dir = ctx.codex_dir();
    let config_path = dir.join("config.toml");
    let auth_path = dir.join("auth.json");

    let mut summary = LiveCliSummary {
        cli: CliKind::Codex,
        detected_mode: None,
        config_dir: dir.display().to_string(),
        config_valid: true,
        config_error: None,
        base_url: None,
        provider_id: None,
        model: None,
        effort: None,
        account_label: None,
        credential_fingerprint: None,
        has_credentials: false,
        unmanaged_credentials: false,
    };

    let doc = match read_toml_doc(&config_path) {
        Ok(d) => d,
        Err(err) => {
            summary.config_valid = false;
            summary.config_error = Some(err.message);
            return summary;
        }
    };

    let auth = match read_auth_json(&auth_path) {
        Ok(a) => a,
        Err(err) => {
            summary.config_valid = false;
            summary.config_error = Some(err.message);
            return summary;
        }
    };

    if let Some(doc) = &doc {
        if let Some(m) = doc.get("model").and_then(|v| v.as_str()) {
            summary.model = Some(m.to_string());
        }
        if let Some(e) = doc.get("model_reasoning_effort").and_then(|v| v.as_str()) {
            summary.effort = Some(e.to_string());
        }
        if let Some(pid) = doc.get("model_provider").and_then(|v| v.as_str()) {
            summary.provider_id = Some(pid.to_string());
            if let Some(url) = doc
                .get("model_providers")
                .and_then(|mp| mp.get(pid))
                .and_then(|p| p.get("base_url"))
                .and_then(|u| u.as_str())
            {
                summary.base_url = Some(url.to_string());
            }
        }
    }

    if let Some((raw, map)) = &auth {
        let is_oauth = map.get("tokens").is_some_and(|v| v.is_object());
        let has_api_key = map
            .get("OPENAI_API_KEY")
            .and_then(|v| v.as_str())
            .is_some_and(|s| !s.trim().is_empty());

        if is_oauth {
            summary.has_credentials = true;
            let (account_id, account_label) = extract_oauth_identity(raw);
            let fp = fingerprint(raw);
            summary.account_label = account_label;
            summary.credential_fingerprint = Some(fp.clone());
            if summary.provider_id.is_none() {
                summary.detected_mode = Some(AuthMode::OauthSnapshot);
            }
            summary.unmanaged_credentials = match active_profile {
                None => true,
                Some(p) if p.mode != AuthMode::OauthSnapshot => true,
                Some(p) => {
                    let (stored_account_id, _) = resolve_stored_oauth_identity(p);
                    match (&stored_account_id, &account_id) {
                        (Some(a), Some(b)) => a != b,
                        _ => p.config.credential_fingerprint.as_deref() != Some(fp.as_str()),
                    }
                }
            };
        } else if has_api_key {
            summary.has_credentials = true;
            summary.detected_mode = Some(AuthMode::ApiRelay);
        }
    }

    if summary.provider_id.is_some() {
        summary.detected_mode = Some(AuthMode::ApiRelay);
    }

    summary
}

pub fn capture_live(
    ctx: &RuntimeContext,
    requested_mode: Option<AuthMode>,
) -> Result<(AuthMode, ProfileConfig, StoredSecret), AppError> {
    validate_live(ctx)?;
    let dir = ctx.codex_dir();
    let doc = read_toml_doc(&dir.join("config.toml"))?;
    let auth = read_auth_json(&dir.join("auth.json"))?;

    let active_provider_id = doc
        .as_ref()
        .and_then(|d| d.get("model_provider"))
        .and_then(|v| v.as_str())
        .map(str::to_string);

    let has_oauth = auth
        .as_ref()
        .is_some_and(|(_, m)| m.get("tokens").is_some_and(|v| v.is_object()));
    let has_api_key = auth.as_ref().is_some_and(|(_, m)| {
        m.get("OPENAI_API_KEY")
            .and_then(|v| v.as_str())
            .is_some_and(|s| !s.trim().is_empty())
    });

    let mode = match requested_mode {
        Some(m) => m,
        None => {
            if active_provider_id.is_some() || (has_api_key && !has_oauth) {
                AuthMode::ApiRelay
            } else if has_oauth {
                AuthMode::OauthSnapshot
            } else {
                return Err(AppError::not_found(
                    "No live Codex provider configuration or ChatGPT OAuth credentials found to capture",
                ));
            }
        }
    };

    let model = doc
        .as_ref()
        .and_then(|d| d.get("model"))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let model_reasoning_effort = doc
        .as_ref()
        .and_then(|d| d.get("model_reasoning_effort"))
        .and_then(|v| v.as_str())
        .map(str::to_string);

    match mode {
        AuthMode::ApiRelay => {
            let pid = active_provider_id.unwrap_or_else(|| "custom".to_string());
            let provider_table = doc
                .as_ref()
                .and_then(|d| d.get("model_providers"))
                .and_then(|mp| mp.get(&pid));

            let base_url = provider_table
                .and_then(|t| t.get("base_url"))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .ok_or_else(|| {
                    AppError::not_found(format!(
                        "No [model_providers.{pid}].base_url found in Codex config.toml"
                    ))
                })?;
            let provider_name = provider_table
                .and_then(|t| t.get("name"))
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let wire_api = provider_table
                .and_then(|t| t.get("wire_api"))
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let env_key = provider_table
                .and_then(|t| t.get("env_key"))
                .and_then(|v| v.as_str())
                .map(str::to_string);

            let api_key = auth
                .as_ref()
                .and_then(|(_, m)| m.get("OPENAI_API_KEY"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .ok_or_else(|| {
                    AppError::not_found("No OPENAI_API_KEY found in Codex auth.json")
                })?;

            let config = ProfileConfig {
                provider_id: Some(pid),
                provider_name,
                base_url: Some(base_url),
                wire_api,
                env_key,
                model,
                model_reasoning_effort,
                ..ProfileConfig::default()
            };
            let secret = StoredSecret {
                api_key: Some(api_key),
                oauth_raw: None,
            };
            validate_relay_profile(&config, &secret)?;
            Ok((AuthMode::ApiRelay, config, secret))
        }
        AuthMode::OauthSnapshot => {
            let live = read_live_oauth(ctx)?.ok_or_else(|| {
                AppError::not_found(
                    "No Codex ChatGPT OAuth credentials found in ~/.codex/auth.json",
                )
            })?;
            let config = ProfileConfig {
                model,
                model_reasoning_effort,
                account_id: live.account_id,
                account_label: live.account_label,
                credential_fingerprint: Some(live.fingerprint),
                ..ProfileConfig::default()
            };
            let secret = StoredSecret {
                api_key: None,
                oauth_raw: Some(live.raw),
            };
            Ok((AuthMode::OauthSnapshot, config, secret))
        }
    }
}

pub fn plan_apply(
    ctx: &RuntimeContext,
    profile: &StoredProfile,
) -> Result<Vec<FileOperation>, AppError> {
    validate_live(ctx)?;
    let dir = ctx.codex_dir();
    let config_path = dir.join("config.toml");
    let auth_path = dir.join("auth.json");

    let mut doc = read_toml_doc(&config_path)?.unwrap_or_default();
    let mut ops = Vec::new();

    match profile.mode {
        AuthMode::ApiRelay => {
            validate_relay_profile(&profile.config, &profile.secret)?;
            let provider_id = profile.config.provider_id.as_deref().unwrap().trim();
            let base_url = profile.config.base_url.as_deref().unwrap().trim();
            let api_key = profile.secret.api_key.as_deref().unwrap();

            // Set top-level provider & optional model/effort while preserving all comments (including inline comments) and unrelated sections.
            set_toml_string_preserving_decor(doc.as_table_mut(), "model_provider", provider_id);
            if let Some(model) = profile.config.model.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                set_toml_string_preserving_decor(doc.as_table_mut(), "model", model);
            }
            if let Some(effort) = profile
                .config
                .model_reasoning_effort
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                set_toml_string_preserving_decor(
                    doc.as_table_mut(),
                    "model_reasoning_effort",
                    effort,
                );
            }

            // Ensure [model_providers] exists as a table without disturbing existing providers/comments.
            if !doc.contains_key("model_providers") {
                let mut mp_table = Table::new();
                mp_table.set_implicit(true);
                doc["model_providers"] = Item::Table(mp_table);
            }
            let mut remove_env_key = false;
            {
                let mp_table = doc["model_providers"]
                    .as_table_mut()
                    .ok_or_else(|| {
                        AppError::corrupted(&config_path, "'model_providers' must be a TOML table")
                    })?;

                if !mp_table.contains_key(provider_id) {
                    mp_table[provider_id] = Item::Table(Table::new());
                }
                let provider_tbl = mp_table[provider_id]
                    .as_table_mut()
                    .ok_or_else(|| {
                        AppError::corrupted(
                            &config_path,
                            format!("'model_providers.{provider_id}' must be a TOML table"),
                        )
                    })?;

                let display_name = profile
                    .config
                    .provider_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(provider_id);
                set_toml_string_preserving_decor(provider_tbl, "name", display_name);
                set_toml_string_preserving_decor(provider_tbl, "base_url", base_url);
                if let Some(wire) = profile.config.wire_api.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    set_toml_string_preserving_decor(provider_tbl, "wire_api", wire);
                }
                if let Some(env_key) = profile.config.env_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    set_toml_string_preserving_decor(provider_tbl, "env_key", env_key);
                } else {
                    remove_env_key = true;
                }
            }
            if remove_env_key {
                remove_toml_key_in_doc_preserving_comments(
                    &mut doc,
                    &["model_providers", provider_id],
                    "env_key",
                );
            }

            // Update auth.json: Q2 strip official OAuth tokens so they cannot leak to third-party relay.
            let mut auth_map = read_auth_json(&auth_path)?
                .map(|(_, m)| m)
                .unwrap_or_default();
            auth_map.remove("tokens");
            auth_map.remove("last_refresh");
            auth_map.remove("auth_mode");
            auth_map.insert(
                "OPENAI_API_KEY".to_string(),
                Value::String(api_key.to_string()),
            );

            let mut auth_bytes = serde_json::to_vec_pretty(&Value::Object(auth_map)).map_err(|e| {
                AppError::new("io_error", format!("Failed to serialize Codex auth.json: {e}"))
            })?;
            auth_bytes.push(b'\n');

            ops.push(FileOperation::Write {
                path: config_path,
                bytes: doc.to_string().into_bytes(),
            });
            ops.push(FileOperation::Write {
                path: auth_path,
                bytes: auth_bytes,
            });
        }
        AuthMode::OauthSnapshot => {
            let oauth_raw = profile
                .secret
                .oauth_raw
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| {
                    AppError::invalid("Missing OAuth credentials in Codex OAuth profile")
                })?;

            // Update optional model/effort first, then clear third-party `model_provider` routing
            // while preserving all leading and inline comments (Q2 / AC04).
            if let Some(model) = profile.config.model.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                set_toml_string_preserving_decor(doc.as_table_mut(), "model", model);
            }
            if let Some(effort) = profile
                .config
                .model_reasoning_effort
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                set_toml_string_preserving_decor(
                    doc.as_table_mut(),
                    "model_reasoning_effort",
                    effort,
                );
            }
            remove_toml_key_in_doc_preserving_comments(&mut doc, &[], "model_provider");

            ops.push(FileOperation::Write {
                path: config_path,
                bytes: doc.to_string().into_bytes(),
            });
            ops.push(FileOperation::Write {
                path: auth_path,
                bytes: oauth_raw.as_bytes().to_vec(),
            });
        }
    }

    Ok(ops)
}
