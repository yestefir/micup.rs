use super::Client;
use crate::{
    Error, Result,
    model::{Command, CommandDefinition, CommandEdit, Patch, validate_command},
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default)]
pub struct CommandSyncOptions {
    pub guild_id: Option<String>,
    pub prune: bool,
    pub strict_localization: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CommandSync {
    pub created: Vec<String>,
    pub updated: Vec<String>,
    pub unchanged: Vec<String>,
    pub deleted: Vec<String>,
}

impl Client {
    pub fn define_command(&mut self, command: CommandDefinition) -> Result<()> {
        validate_command(&command)?;
        if self
            .definitions
            .iter()
            .any(|existing| key(existing.kind, &existing.name) == key(command.kind, &command.name))
        {
            return Err(Error::Configuration("duplicate Micup command definition"));
        }
        self.definitions.push(command);
        Ok(())
    }

    pub fn command_definitions(&self) -> &[CommandDefinition] {
        &self.definitions
    }

    /// Updates only changed commands. Deletion requires `CommandSyncOptions::prune`.
    pub async fn register_commands(&self, scope: &CommandSyncOptions) -> Result<CommandSync> {
        let _sync = self.command_sync.lock().await;
        let localized;
        let wanted = if self.localize_commands
            && let Some(catalog) = self.catalog()
        {
            localized = catalog.localize_commands(&self.definitions, scope.strict_localization)?;
            &localized
        } else {
            &self.definitions
        };
        let mut wanted_names = HashSet::new();
        for command in wanted {
            validate_command(command)?;
            let names: HashSet<_> = std::iter::once(&command.name)
                .chain(command.name_localizations.values())
                .collect();
            if names
                .into_iter()
                .any(|name| !wanted_names.insert(key(command.kind, name)))
            {
                return Err(Error::Configuration(
                    "duplicate Micup localized command name",
                ));
            }
        }
        let application = self.core.application_id().await?;
        let guild = scope.guild_id.as_deref();
        let rest = self.rest();
        let existing = rest.list_commands(application, guild).await?;
        let known: HashMap<_, _> = existing
            .iter()
            .map(|command| (key(command.kind, &command.name), command))
            .collect();
        let mut result = CommandSync::default();
        for command in wanted {
            match known.get(&key(command.kind, &command.name)) {
                None => {
                    rest.create_command(application, guild, command).await?;
                    result.created.push(command.name.clone());
                }
                Some(existing) if equivalent(existing, command) => {
                    result.unchanged.push(command.name.clone())
                }
                Some(existing) => {
                    rest.edit_command(application, guild, &existing.id, &command_edit(command))
                        .await?;
                    result.updated.push(command.name.clone());
                }
            }
        }
        if scope.prune {
            let kept: HashSet<_> = wanted
                .iter()
                .map(|command| key(command.kind, &command.name))
                .collect();
            for command in &existing {
                if !kept.contains(&key(command.kind, &command.name)) {
                    rest.delete_command(application, guild, &command.id).await?;
                    result.deleted.push(command.name.clone());
                }
            }
        }
        Ok(result)
    }
}

fn key(kind: u8, name: &str) -> (u8, &str) {
    (kind, name)
}

fn command_edit(command: &CommandDefinition) -> CommandEdit {
    CommandEdit {
        kind: Some(command.kind),
        name: Some(command.name.clone()),
        description: command.description.clone(),
        options: Some(command.options.clone()),
        name_localizations: Some(command.name_localizations.clone()),
        description_localizations: Some(command.description_localizations.clone()),
        default_member_permissions: match command.default_member_permissions {
            Patch::Set(permissions) => Patch::Set(permissions),
            _ => Patch::Clear,
        },
        dm_permission: Some(command.dm_permission.unwrap_or(true)),
    }
}

fn equivalent(existing: &Command, wanted: &CommandDefinition) -> bool {
    let permission_bits = match wanted.default_member_permissions {
        Patch::Set(permissions) => Some(permissions),
        _ => None,
    };
    existing.description.as_deref().unwrap_or_default()
        == wanted.description.as_deref().unwrap_or_default()
        && existing.default_member_permissions == permission_bits
        && existing.dm_permission.unwrap_or(true) == wanted.dm_permission.unwrap_or(true)
        && existing
            .name_localizations
            .as_ref()
            .map_or(wanted.name_localizations.is_empty(), |names| {
                names == &wanted.name_localizations
            })
        && existing.description_localizations.as_ref().map_or(
            wanted.description_localizations.is_empty(),
            |descriptions| descriptions == &wanted.description_localizations,
        )
        && normalize_options(json!(existing.options)) == normalize_options(json!(wanted.options))
}

fn normalize_options(mut options: Value) -> Value {
    if let Some(options) = options.as_array_mut() {
        for option in options.iter_mut().filter_map(Value::as_object_mut) {
            for field in ["autocomplete", "required"] {
                if option.get(field).and_then(Value::as_bool) == Some(false) {
                    option.remove(field);
                }
            }
            if let Some(children) = option.get_mut("options") {
                *children = normalize_options(children.take());
            }
        }
    }
    options
}
