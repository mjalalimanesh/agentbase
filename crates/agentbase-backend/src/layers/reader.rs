use super::{
    Format, Project, Runtime, Source, Status, Value,
    catalog::{Location, Spec},
};
use crate::{
    json_file::{self, SyntaxError},
    local::read_small,
    settings::MAX_SETTINGS,
};
use std::io::ErrorKind;

pub(super) fn inspect(project: &Project, spec: &Spec, location: &Location) -> Source {
    let mut source = Source {
        path: location.path.clone(),
        layer: location.layer,
        priority: location.priority,
        status: Status::Unreadable,
        revision: None,
        values: Default::default(),
        counts: Default::default(),
        extended_syntax: false,
    };
    if !location.file.is_absolute() {
        return source;
    }
    let bytes = match read_small(&location.file, MAX_SETTINGS) {
        Ok(v) => v,
        Err(e) => {
            if e.kind() == ErrorKind::NotFound {
                source.status = Status::Missing;
            }
            return source;
        }
    };
    source.revision = Some(project.workspace.resource(&source.path).revision(&bytes));
    if spec.format == Format::Opaque {
        source.status = Status::Observed;
        return source;
    }
    source.status = Status::Invalid;
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return source;
    };
    let result = match spec.format {
        Format::Json | Format::Jsonc => json(spec, &mut source, text),
        Format::Yaml => yaml(spec, &mut source, text),
        Format::Toml => toml(spec, &mut source, text),
        Format::Opaque => unreachable!(),
    };
    source.status = match result {
        Ok(()) => Status::Parsed,
        Err(SyntaxError::Invalid) => Status::Invalid,
        Err(SyntaxError::Ambiguous) => Status::Ambiguous,
    };
    source
}

// Only the literals below can leave the reader. In particular an arbitrary
// string, interpolation, object or list at a scalar key stays unsupported.
fn scalar(key: &str, boolean: Option<bool>, text: Option<&str>) -> Value {
    use Value::*;
    match (key, text) {
        ("update" | "GOOSE_MODE" | "agentMode", Some("auto")) => Auto,
        ("update", Some("disable")) => Disable,
        ("update", Some("notify")) => Notify,
        ("defaultProjectTrust", Some("ask")) => Ask,
        ("defaultProjectTrust", Some("never")) => Never,
        ("defaultProjectTrust", Some("always")) => Always,
        ("agent.tool_permissions.default", Some("confirm")) => Confirm,
        ("agent.tool_permissions.default", Some("deny")) => Deny,
        ("agent.tool_permissions.default", Some("allow")) => Allow,
        ("agentMode", Some("")) => Default,
        ("agentMode", Some("accept-edits")) => AcceptEdits,
        ("agentMode", Some("plan")) => Plan,
        ("toolPermission", Some("request-review")) => RequestReview,
        ("toolPermission", Some("proceed-in-sandbox")) => ProceedInSandbox,
        ("toolPermission", Some("strict")) => Strict,
        ("toolPermission", Some("always-proceed")) => AlwaysProceed,
        ("agents.profiles.agent_mode_coding_permissions", Some("always_allow_reading")) => {
            AlwaysAllowReading
        }
        ("GOOSE_MODE", Some("smart_approve")) => SmartApprove,
        (
            "GOOSE_MODE"
            | "approvals.single_query_mode"
            | "approvals.cron_mode"
            | "approvals.unattended_mode",
            Some("approve"),
        ) => Approve,
        (
            "approvals.single_query_mode" | "approvals.cron_mode" | "approvals.unattended_mode",
            Some("deny"),
        ) => Deny,
        ("approvals.mode", Some("smart")) => Smart,
        ("approvals.mode", Some("manual")) => Manual,
        ("approvals.mode", Some("off")) => Off,
        ("schema", Some("v1")) => V1,
        (
            "snapshots"
            | "compaction.auto"
            | "compaction.enabled"
            | "hideThinkingBlock"
            | "tools.sandboxNetworkAccess"
            | "security.disableYoloMode"
            | "general.checkpointing.enabled"
            | "privacy.usageStatisticsEnabled"
            | "disableAllHooks"
            | "includeCoAuthoredBy"
            | "shellShortcut"
            | "storeTokenPlaintext"
            | "amp.dangerouslyAllowAll"
            | "amp.runner.env.enabled"
            | "amp.skills.disableClaudeCodeSkills"
            | "amp.skills.disableGlobalAgentsSkills"
            | "trust_all_worktrees"
            | "agent.auto_compact.enabled"
            | "disableSlashCommands"
            | "agents.profiles.agent_mode_execute_readonly_commands"
            | "GOOSE_TELEMETRY_ENABLED"
            | "security.redact_secrets",
            _,
        ) => match boolean {
            Some(true) => True,
            Some(false) => False,
            None => Unsupported,
        },
        _ => Unsupported,
    }
}

fn json(spec: &Spec, source: &mut Source, text: &str) -> Result<(), SyntaxError> {
    let root = json_file::object(text)?;
    source.extended_syntax = serde_json::from_str::<serde_json::Value>(text).is_err();
    if source.extended_syntax && spec.format == Format::Json {
        return Err(SyntaxError::Invalid);
    }
    if matches!(spec.runtime, Runtime::Cursor | Runtime::Windsurf)
        && let Some(hooks) = root.get("hooks")
    {
        let count = hooks.value.as_object().and_then(|map| {
            map.properties
                .iter()
                .map(|p| Some(p.value.as_array()?.elements.len()))
                .sum::<Option<usize>>()
        });
        source.counts.insert("hookEntries", count);
    }
    for field in &spec.fields {
        let mut current = &root;
        // Amp settings use literal dotted keys.
        let mut parts = field
            .key
            .splitn(
                if spec.runtime == Runtime::Amp {
                    1
                } else {
                    usize::MAX
                },
                '.',
            )
            .peekable();
        while let Some(part) = parts.next() {
            let Some(property) = current.get(part) else {
                break;
            };
            let value = &property.value;
            if parts.peek().is_some() {
                if let Some(next) = value.as_object() {
                    current = next;
                    continue;
                }
                source.values.insert(field.key, Value::Unsupported);
            } else {
                source.values.insert(
                    field.key,
                    scalar(
                        field.key,
                        value.as_boolean_lit().map(|v| v.value),
                        value.as_string_lit().map(|v| v.value.as_ref()),
                    ),
                );
            }
            break;
        }
    }
    Ok(())
}

// Follow only the configured path. A scalar in place of a parent object
// prevents resolution and is distinct from a missing key in a valid map.
fn lookup<'a, V>(
    root: &'a V,
    key: &str,
    get: impl Fn(&'a V, &str) -> Result<Option<&'a V>, ()>,
    parse: impl Fn(&'a V) -> Value,
) -> Option<Value> {
    let mut node = root;
    for part in key.split('.') {
        node = match get(node, part) {
            Ok(child) => child?,
            Err(()) => return Some(Value::Unsupported),
        };
    }
    Some(parse(node))
}

fn toml(spec: &Spec, source: &mut Source, text: &str) -> Result<(), SyntaxError> {
    let doc = toml_edit::Document::parse(text).map_err(|_| SyntaxError::Invalid)?;
    for field in &spec.fields {
        if let Some(value) = lookup(
            doc.as_item(),
            field.key,
            |item, k| Ok(item.as_table_like().ok_or(())?.get(k)),
            |v| scalar(field.key, v.as_bool(), v.as_str()),
        ) {
            source.values.insert(field.key, value);
        }
    }
    Ok(())
}

fn yaml(spec: &Spec, source: &mut Source, text: &str) -> Result<(), SyntaxError> {
    // A deliberately small YAML subset. Reject anchors, aliases, explicit
    // tags, directives and merge keys before constructing an object tree.
    // Keep ordinary punctuation (URLs with parameters, quoted globs).
    // A matching token in a comment or string can still cause rejection.
    static COMPLEX: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?m)^%|(?:^|[\s\x{feff}\[\]{},?:\-])[!&*]|<<\s*:").unwrap()
    });
    if COMPLEX.is_match(text) {
        return Err(SyntaxError::Invalid);
    }
    let doc: serde_yaml_ng::Value =
        serde_yaml_ng::from_str(text).map_err(|_| SyntaxError::Invalid)?;
    let map = doc.as_mapping().ok_or(SyntaxError::Invalid)?;
    for field in &spec.fields {
        if let Some(value) = lookup(
            &doc,
            field.key,
            |item, k| Ok(item.as_mapping().ok_or(())?.get(k)),
            |v| scalar(field.key, v.as_bool(), v.as_str()),
        ) {
            source.values.insert(field.key, value);
        }
    }
    let collections: &[&str] = match spec.runtime {
        Runtime::Roo => &["customModes"],
        Runtime::Continue => &["models", "mcpServers", "rules"],
        _ => &[],
    };
    for &name in collections {
        if let Some(value) = map.get(name) {
            source
                .counts
                .insert(name, value.as_sequence().map(Vec::len));
        }
    }
    Ok(())
}
