use super::{Base, Interpreter, Matcher, Script, Source, TargetStatus, Trigger, command, hook_id};
use crate::edits::{Delta, EditError};
use crate::json_file;
use crate::local::Project;
use crate::model::ResourceId;
use jsonc_parser::{ast::Object, common::Ranged};
use serde::Deserialize;
use serde_json::json;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    pub interpreter: Interpreter,
    pub path: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub enum Mutation {
    Add {
        trigger: Trigger,
        matcher: Matcher,
        script: Draft,
    },
    Change {
        id: ResourceId,
        script: Draft,
    },
    Remove {
        id: ResourceId,
    },
}

impl Draft {
    fn compile(&self, project: &Project) -> Result<(String, Script), EditError> {
        let compatible = match self.interpreter {
            Interpreter::Node => [".mjs", ".js", ".cjs"]
                .iter()
                .any(|s| self.path.ends_with(s)),
            Interpreter::Python3 => self.path.ends_with(".py"),
            Interpreter::Sh | Interpreter::Bash => {
                self.path.ends_with(".sh") || self.path.ends_with(".bash")
            }
            Interpreter::Direct => false,
        };
        if !compatible {
            return Err(EditError::Script);
        }
        let script = command::resolve(project, self.interpreter, &self.path, Base::SessionStart)
            .filter(|s| s.status == TargetStatus::Present)
            .ok_or(EditError::Script)?;
        let command = format!(
            r#"{} "${{CLAUDE_PROJECT_DIR}}/{}""#,
            self.interpreter.name(),
            self.path
        );
        Ok((command, script))
    }
}

fn prepend(output: &mut String, object: &Object<'_>, key: &str, value: &str) {
    let comma = if object.properties.is_empty() {
        ""
    } else {
        ","
    };
    output.insert_str(object.start() + 1, &format!(r#""{key}":{value}{comma}"#));
}

pub(crate) fn change(
    project: &Project,
    original: &str,
    source: &Source,
    mutation: &Mutation,
) -> Result<(String, Delta), EditError> {
    let root = json_file::object(original).map_err(|_| EditError::Unsupported)?;
    if source.truncated || source.gaps > 0 || source.status != crate::settings::Status::Parsed {
        return Err(EditError::Unsupported);
    }
    let mut output = original.to_owned();
    let hooks = root.get_object("hooks");
    let (id, replacement) = match mutation {
        Mutation::Add {
            trigger,
            matcher,
            script,
        } => {
            if !matches!(
                trigger,
                Trigger::SessionStart | Trigger::Stop | Trigger::PreToolUse | Trigger::PostToolUse
            ) || *matcher == Matcher::Custom
                || (*matcher != Matcher::Any && !trigger.tool_matcher())
                || source.hooks.len() >= super::MAX_HANDLERS
            {
                return Err(EditError::Unsupported);
            }
            let (command, script) = script.compile(project)?;
            if source.hooks.iter().any(|h| {
                h.trigger == *trigger && h.matcher == *matcher && h.script.as_ref() == Some(&script)
            }) {
                return Err(EditError::NoChange);
            }
            let mut group = json!({"hooks":[{"type":"command","command":command}]});
            if let Some(filter) = matcher.expression() {
                group["matcher"] = json!(filter);
            }
            let key = format!("{trigger:?}");
            if let Some(hooks) = hooks {
                if let Some(groups) = hooks.get_array(&key) {
                    let comma = if groups.elements.is_empty() { "" } else { "," };
                    output.insert_str(groups.start() + 1, &format!("{group}{comma}"));
                } else {
                    prepend(&mut output, hooks, &key, &format!("[{group}]"));
                }
            } else {
                prepend(
                    &mut output,
                    &root,
                    "hooks",
                    &json!({ key: [group] }).to_string(),
                );
            }
            return Ok((
                output,
                Delta::Hook {
                    trigger: *trigger,
                    matcher: *matcher,
                    before: None,
                    after: Some(script),
                },
            ));
        }
        Mutation::Change { id, script } => (id, Some(script.compile(project)?)),
        Mutation::Remove { id } => (id, None),
    };
    let item = source
        .hooks
        .iter()
        .find(|h| &h.id == id && h.editable)
        .ok_or(EditError::Unsupported)?;
    let name = format!("{:?}", item.trigger);
    let groups = hooks
        .and_then(|h| h.get_array(&name))
        .ok_or(EditError::Conflict)?;
    for (g, group) in groups.elements.iter().enumerate() {
        let group = group.as_object().ok_or(EditError::Unsupported)?;
        let handlers = group.get_array("hooks").ok_or(EditError::Unsupported)?;
        for (h, handler) in handlers.elements.iter().enumerate() {
            if hook_id(project, source.path, &name, g, h) != *id {
                continue;
            }
            let handler = handler.as_object().ok_or(EditError::Unsupported)?;
            let after = if let Some((cmd, script)) = replacement {
                let span = handler
                    .get_string("command")
                    .ok_or(EditError::Unsupported)?;
                output.replace_range(span.start()..span.end(), &json!(cmd).to_string());
                Some(script)
            } else {
                if handler
                    .properties
                    .iter()
                    .any(|p| !matches!(p.name.as_str(), "command" | "type"))
                {
                    return Err(EditError::Unsupported);
                }
                output = if handlers.elements.len() == 1 {
                    if group
                        .properties
                        .iter()
                        .any(|p| !matches!(p.name.as_str(), "hooks" | "matcher"))
                    {
                        return Err(EditError::Unsupported);
                    }
                    json_file::remove(original, &groups.elements, g, groups.end())
                        .map_err(|_| EditError::Unsupported)?
                } else {
                    json_file::remove(original, &handlers.elements, h, handlers.end())
                        .map_err(|_| EditError::Unsupported)?
                };
                None
            };
            if output == original {
                return Err(EditError::NoChange);
            }
            return Ok((
                output,
                Delta::Hook {
                    trigger: item.trigger,
                    matcher: item.matcher,
                    before: item.script.clone(),
                    after,
                },
            ));
        }
    }
    Err(EditError::Conflict)
}
