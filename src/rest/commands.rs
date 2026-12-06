use super::{Method, RestClient, id};
use crate::{
    Error, Result,
    model::{Command, CommandDefinition, CommandEdit, validate_command},
};
use serde_json::{Value, json};
use std::collections::HashSet;

impl RestClient {
    pub async fn list_commands(
        &self,
        application_id: &str,
        guild_id: Option<&str>,
    ) -> Result<Vec<Command>> {
        let path = command_path(application_id, guild_id, None)?;
        self.request(Method::GET, &path, &[], None).await
    }

    pub async fn get_command(
        &self,
        application_id: &str,
        guild_id: Option<&str>,
        command_id: &str,
    ) -> Result<Command> {
        let path = command_path(application_id, guild_id, Some(command_id))?;
        self.request(Method::GET, &path, &[], None).await
    }

    pub async fn create_command(
        &self,
        application_id: &str,
        guild_id: Option<&str>,
        command: &CommandDefinition,
    ) -> Result<Command> {
        validate_command(command)?;
        let path = command_path(application_id, guild_id, None)?;
        self.request(Method::POST, &path, &[], Some(&json!(command)))
            .await
    }

    pub async fn edit_command(
        &self,
        application_id: &str,
        guild_id: Option<&str>,
        command_id: &str,
        edit: &CommandEdit,
    ) -> Result<Command> {
        let kind = edit.kind.unwrap_or(1);
        let effective = CommandDefinition {
            kind,
            name: edit.name.clone().unwrap_or_else(|| "micup".into()),
            description: edit
                .description
                .clone()
                .or_else(|| (kind == 1).then(|| "micup".into())),
            options: edit.options.clone().unwrap_or_default(),
            name_localizations: edit.name_localizations.clone().unwrap_or_default(),
            description_localizations: edit.description_localizations.clone().unwrap_or_default(),
            default_member_permissions: edit.default_member_permissions.clone(),
            dm_permission: edit.dm_permission,
        };
        validate_command(&effective)?;
        let path = command_path(application_id, guild_id, Some(command_id))?;
        self.request(Method::PATCH, &path, &[], Some(&json!(edit)))
            .await
    }

    pub async fn delete_command(
        &self,
        application_id: &str,
        guild_id: Option<&str>,
        command_id: &str,
    ) -> Result<()> {
        let path = command_path(application_id, guild_id, Some(command_id))?;
        self.request::<Value>(Method::DELETE, &path, &[], None)
            .await
            .map(|_| ())
    }

    pub async fn clear_commands(&self, application_id: &str, guild_id: Option<&str>) -> Result<()> {
        let path = command_path(application_id, guild_id, None)?;
        self.request::<Value>(Method::DELETE, &path, &[], None)
            .await
            .map(|_| ())
    }

    pub async fn set_commands(
        &self,
        application_id: &str,
        guild_id: Option<&str>,
        commands: &[CommandDefinition],
    ) -> Result<Vec<Command>> {
        if commands.len() > 100 {
            return Err(Error::Configuration("too many Micup commands"));
        }
        let mut seen = HashSet::new();
        for command in commands {
            validate_command(command)?;
            let localized_names: HashSet<_> = std::iter::once(&command.name)
                .chain(command.name_localizations.values())
                .collect();
            if localized_names
                .into_iter()
                .any(|name| !seen.insert((command.kind, name)))
            {
                return Err(Error::Configuration("duplicate Micup command name"));
            }
        }
        let path = command_path(application_id, guild_id, None)?;
        self.request(Method::PUT, &path, &[], Some(&json!(commands)))
            .await
    }
}

fn command_path<'a>(
    app: &'a str,
    guild: Option<&'a str>,
    command: Option<&'a str>,
) -> Result<Vec<&'a str>> {
    let mut path = vec!["applications", id(app)?];
    if let Some(guild) = guild {
        path.extend(["guilds", id(guild)?]);
    }
    path.push("commands");
    if let Some(command) = command {
        path.push(id(command)?);
    }
    Ok(path)
}
