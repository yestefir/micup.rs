use crate::{
    Result,
    model::{
        CommandDefinition, CommandOption, CommandOptionKind, Patch, Permissions,
        locale::{LocalizeOptions, MessageCatalog, Translations},
        validate_command,
    },
};

/// Builds a chat input command and places required parameters first.
#[derive(Clone, Debug)]
pub struct SlashCommand(CommandDefinition);

#[derive(Clone, Debug)]
pub struct Subcommand(CommandOption);

#[derive(Clone, Debug)]
pub struct SubcommandGroup(CommandOption);

impl SlashCommand {
    pub fn new(name: impl Into<String>, description: impl Into<String>) -> Self {
        Self(CommandDefinition::slash(name, description))
    }

    pub fn option(mut self, option: CommandOption) -> Self {
        self.0.options.push(option);
        self
    }

    pub fn subcommand(self, subcommand: Subcommand) -> Self {
        self.option(subcommand.into_option())
    }

    pub fn group(self, group: SubcommandGroup) -> Self {
        self.option(group.0)
    }

    pub fn name_localizations(mut self, localizations: Translations) -> Self {
        self.0.name_localizations = localizations;
        self
    }

    pub fn description_localizations(mut self, localizations: Translations) -> Self {
        self.0.description_localizations = localizations;
        self
    }

    pub fn default_permissions(mut self, permissions: Patch<Permissions>) -> Self {
        self.0.default_member_permissions = permissions;
        self
    }

    pub fn dm_permission(mut self, allowed: bool) -> Self {
        self.0.dm_permission = Some(allowed);
        self
    }

    pub fn build(mut self) -> Result<CommandDefinition> {
        required_first(&mut self.0.options);
        validate_command(&self.0)?;
        Ok(self.0)
    }

    pub fn build_localized(
        self,
        catalog: &MessageCatalog,
        options: LocalizeOptions<'_>,
    ) -> Result<CommandDefinition> {
        let command = catalog.localize_command(&self.build()?, options)?;
        validate_command(&command)?;
        Ok(command)
    }
}

impl Subcommand {
    pub fn new(name: impl Into<String>, description: impl Into<String>) -> Self {
        Self(CommandOption::of_kind(
            CommandOptionKind::Subcommand,
            name,
            description,
        ))
    }

    pub fn option(mut self, option: CommandOption) -> Self {
        self.0.options.push(option);
        self
    }

    fn into_option(mut self) -> CommandOption {
        required_first(&mut self.0.options);
        self.0
    }
}

impl SubcommandGroup {
    pub fn new(name: impl Into<String>, description: impl Into<String>) -> Self {
        Self(CommandOption::of_kind(
            CommandOptionKind::SubcommandGroup,
            name,
            description,
        ))
    }

    pub fn subcommand(mut self, subcommand: Subcommand) -> Self {
        self.0.options.push(subcommand.into_option());
        self
    }
}

fn required_first(options: &mut [CommandOption]) {
    options.sort_by_key(|option| option.required != Some(true));
}
