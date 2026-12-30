use super::{
    Decision, Error, Note, Row, Selection, Spec, State,
    catalog::{Candidate, Catalog},
    manifest::{Desired, Item, Manifest},
};
use crate::{
    codex,
    edits::batch::Change,
    model::DigestId,
    registry::Runtime,
    settings::{Key, Layer, Status},
};
use std::collections::BTreeMap;

fn label(value: &impl serde::Serialize) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn equivalent(a: &Spec, b: &Spec) -> bool {
    match (a, b) {
        (
            Spec::Claude {
                layer: al, key: ak, ..
            },
            Spec::Claude {
                layer: bl, key: bk, ..
            },
        ) => al == bl && ak == bk,
        (Spec::Codex { key: a, .. }, Spec::Codex { key: b, value }) => {
            a == b && Spec::valid_codex(*b, *value)
        }
        (Spec::Hooks { .. }, Spec::Hooks { .. }) => true,
        _ => false,
    }
}

impl Row {
    fn block(&mut self, state: State, note: Note) {
        self.blocked = true;
        self.state = state;
        self.notes.push(note);
    }

    fn setting(&mut self, actual: Option<String>, value: Option<String>, change: Change) {
        self.actual = actual;
        self.desired = value.clone().unwrap_or_else(|| "unset".to_owned());
        if self.actual == value {
            self.state = State::Matched;
            return;
        }
        self.state = if value.is_none() {
            self.notes.push(Note::Unset);
            State::Remove
        } else if self.actual.is_none() {
            State::Add
        } else {
            State::Change
        };
        self.blocked = true;
        self.change = Some(change);
    }

    fn claude(&mut self, catalog: &Catalog, layer: Layer, key: Key, desired: Desired) {
        self.path = Some(layer.path().to_owned());
        if layer == Layer::Project {
            self.notes.push(Note::SharedFile);
            if catalog.claude.sources.iter().any(|s| {
                s.layer == Layer::Local
                    && (s.values.contains_key(&key)
                        || !matches!(s.status, Status::Parsed | Status::Missing))
            }) {
                self.notes.push(Note::LowerPriority);
            }
        }
        let value = match desired {
            Desired::On => Some(true),
            Desired::Off => Some(false),
            Desired::Unset => None,
        };
        self.desired = value
            .map(|v| v.to_string())
            .unwrap_or_else(|| "unset".to_owned());
        let Some(source) = catalog
            .claude
            .sources
            .iter()
            .find(|s| s.layer == layer && s.status == Status::Parsed)
        else {
            self.block(State::Unsupported, Note::MissingSource);
            return;
        };
        let actual = source.values.get(&key).copied();
        let change = match value {
            Some(value) => Change::Set { layer, key, value },
            None => Change::Unset { layer, key },
        };
        if key == Key::DisableAllHooks {
            self.notes.push(Note::HookSwitch);
            if value != Some(true) && value != actual {
                self.notes.push(Note::AccessExpansion);
            }
        }
        self.setting(
            actual.map(|v| v.to_string()),
            value.map(|v| v.to_string()),
            change,
        );
    }

    fn codex(&mut self, catalog: &Catalog, key: codex::Field, value: codex::Value) {
        use codex::{Field, Value};
        self.path = Some(codex::PROJECT_PATH.to_owned());
        self.notes.push(Note::SharedFile);
        self.desired = label(&value);
        let Some(source) = catalog
            .codex
            .sources
            .iter()
            .find(|s| s.layer == Layer::Project && s.status == Status::Parsed)
        else {
            self.block(State::Unsupported, Note::MissingSource);
            return;
        };
        let actual = source.values.get(&key).copied();
        self.actual = actual.map(|v| label(&v));
        if !catalog
            .codex
            .resolutions
            .iter()
            .any(|r| r.key == key && r.editable)
        {
            self.block(
                State::Unsupported,
                if actual.is_none() {
                    Note::MissingSource
                } else {
                    Note::UnknownValue
                },
            );
            return;
        }
        if key == Field::Hooks {
            self.notes.push(Note::HookSwitch);
        }
        if Some(value) != actual {
            if matches!(value, Value::Enabled | Value::Live)
                || (key == Field::Search
                    && value == Value::Cached
                    && actual == Some(Value::Disabled))
            {
                self.notes.push(Note::AccessExpansion);
            }
            if key == Field::Approvals {
                self.notes.push(Note::ApprovalChange);
            }
        }
        self.setting(
            self.actual.clone(),
            Some(label(&value)),
            Change::Codex { key, value },
        );
    }

    fn candidate(&mut self, entry: &Candidate) {
        self.reference = Some(entry.reference.clone());
        self.actual = Some(entry.revision.as_str().to_owned());
        self.path = Some(entry.path.clone());
        self.consumers = entry.agents.iter().copied().collect();
        if entry.executable {
            self.notes.push(Note::ExecutableReview);
        }
        if entry.unverified > 0 {
            self.notes.push(Note::UnverifiedDependency);
        }
    }

    fn resource(
        &mut self,
        catalog: &Catalog,
        family: super::manifest::Family,
        revision: &DigestId,
        decision: Option<&Decision>,
    ) {
        self.desired = revision.as_str().to_owned();
        let agent = self.target;
        let compatible = || {
            catalog
                .candidates
                .iter()
                .filter(move |c| c.family == family && c.agents.contains(&agent))
        };
        if let Some(Decision::Map {
            reference,
            revision: pin,
        }) = decision
        {
            let Some(entry) = compatible().find(|e| e.reference == *reference) else {
                self.block(State::Missing, Note::MissingBinding);
                return;
            };
            self.candidate(entry);
            if entry.revision != *pin {
                self.block(State::Conflict, Note::MappingChanged);
                return;
            }
            if entry.revision != *revision {
                self.notes.push(Note::DifferentPin);
            }
            if entry.missing > 0 {
                self.block(State::Missing, Note::MissingDependency);
                return;
            }
            self.state = State::Mapped;
            return;
        }
        let mut matching = compatible().filter(|e| e.revision == *revision);
        let Some(entry) = matching.next() else {
            self.block(State::Missing, Note::MissingBinding);
            return;
        };
        if matching.next().is_some() {
            self.block(State::Conflict, Note::MultipleMatches);
            return;
        }
        self.candidate(entry);
        if entry.missing > 0 {
            self.block(State::Missing, Note::MissingDependency);
        } else if entry.executable {
            self.blocked = true;
            self.state = State::Conflict;
        } else {
            self.state = State::Matched;
        }
    }
}

fn evaluate_one(
    item: &Item,
    catalog: &Catalog,
    target: Runtime,
    decision: Option<&Decision>,
) -> Result<Row, Error> {
    let mut row = Row {
        slot: item.slot.clone(),
        target,
        state: State::Unsupported,
        blocked: false,
        path: None,
        desired: String::new(),
        actual: None,
        notes: vec![],
        consumers: vec![target],
        dependencies: vec![],
        reference: None,
        change: None,
        selected: false,
    };
    let spec = match decision {
        Some(Decision::Override { spec }) if equivalent(&item.spec, spec) => {
            row.notes.push(Note::Override);
            spec
        }
        Some(Decision::Override { .. }) => return Err(Error::Unsupported),
        _ => &item.spec,
    };
    let resource = matches!(spec, Spec::Resource { .. });
    if matches!(decision, Some(Decision::Map { .. })) && !resource
        || matches!(decision, Some(Decision::Replace {} | Decision::Keep {})) && resource
    {
        return Err(Error::Targets);
    }
    if !spec.applies(target) {
        row.block(State::Unsupported, Note::UnsupportedAgent);
    } else {
        match spec {
            Spec::Claude {
                layer,
                key,
                desired,
            } => row.claude(catalog, *layer, *key, *desired),
            Spec::Codex { key, value } => row.codex(catalog, *key, *value),
            Spec::Hooks { enabled } if target == Runtime::ClaudeCode => row.claude(
                catalog,
                Layer::Project,
                Key::DisableAllHooks,
                if *enabled { Desired::Off } else { Desired::On },
            ),
            Spec::Hooks { enabled } => row.codex(
                catalog,
                codex::Field::Hooks,
                if *enabled {
                    codex::Value::Enabled
                } else {
                    codex::Value::Disabled
                },
            ),
            Spec::Resource {
                family, revision, ..
            } => row.resource(catalog, *family, revision, decision),
        }
    }
    match decision {
        Some(Decision::Skip {}) => {
            row.state = State::Skipped;
            row.blocked = false;
        }
        Some(Decision::Keep {}) if spec.applies(target) => {
            row.state = State::Kept;
            row.blocked = false;
        }
        Some(Decision::Replace {} | Decision::Override { .. }) if row.change.is_some() => {
            row.blocked = false;
            row.selected = true;
        }
        _ => {}
    }
    Ok(row)
}

pub(super) fn evaluate(
    manifest: &Manifest,
    catalog: &Catalog,
    selection: &Selection,
) -> Result<Vec<Row>, Error> {
    let mut choices = selection
        .choices
        .iter()
        .map(|c| ((&c.slot, c.target), &c.decision))
        .collect::<BTreeMap<_, _>>();
    let mut rows = vec![];
    for item in &manifest.items {
        // A mixed profile can have native settings for different agents.
        // If no selected agent supports an item make that incompatibility visible.
        let any = selection.targets.iter().any(|&t| item.spec.applies(t));
        for &target in &selection.targets {
            if any && !item.spec.applies(target) && !matches!(item.spec, Spec::Hooks { .. }) {
                continue;
            }
            let decision = choices.remove(&(&item.slot, target));
            rows.push(evaluate_one(item, catalog, target, decision)?);
        }
    }
    if !choices.is_empty() {
        return Err(Error::Targets);
    }
    let dependencies = manifest
        .items
        .iter()
        .map(|item| (&item.slot, &item.requires))
        .collect::<BTreeMap<_, _>>();
    // Evaluate to a fixed point. Dependencies are checked on the same agent if
    // available, otherwise all selected consumers of the dependency must agree.
    for _ in 0..manifest.items.len() {
        let mut changed = false;
        let states = rows
            .iter()
            .map(|r| {
                (
                    (r.slot.clone(), r.target),
                    !r.blocked
                        && !matches!(r.state, State::Skipped | State::Unsupported)
                        && (r.state != State::Kept || r.actual.is_some()),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let mut all = BTreeMap::new();
        for ((slot, _), ready) in &states {
            *all.entry(slot).or_insert(true) &= *ready;
        }
        for row in &mut rows {
            if matches!(row.state, State::Skipped | State::Kept) {
                continue;
            }
            let missing: Vec<_> = dependencies[&row.slot]
                .iter()
                .filter(|&s| {
                    !states
                        .get(&(s.clone(), row.target))
                        .or_else(|| all.get(s))
                        .copied()
                        .unwrap_or(false)
                })
                .cloned()
                .collect();
            if !missing.is_empty() {
                if !row.blocked {
                    changed = true;
                }
                row.blocked = true;
                row.dependencies = missing;
                if !row.notes.contains(&Note::MissingDependency) {
                    row.notes.push(Note::MissingDependency);
                }
            }
        }
        if !changed {
            break;
        }
    }
    Ok(rows)
}
