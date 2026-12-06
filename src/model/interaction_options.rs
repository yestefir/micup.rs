use super::{
    Channel, Interaction, InteractionData, InteractionOption, Member, Message, MessageAttachment,
    Resolved, Role, User,
};
use crate::Result;
use serde_json::Value;
use std::borrow::Cow;

impl Interaction {
    pub fn is_command(&self) -> bool {
        self.kind == 2
    }
    pub fn is_component(&self) -> bool {
        self.kind == 3
    }
    pub fn is_autocomplete(&self) -> bool {
        self.kind == 4
    }
    pub fn is_modal_submit(&self) -> bool {
        self.kind == 5
    }

    pub fn is_button(&self) -> bool {
        self.is_component() && self.data.as_ref().and_then(|data| data.component_type) == Some(2)
    }

    pub fn is_select_menu(&self) -> bool {
        self.is_component()
            && matches!(
                self.data.as_ref().and_then(|data| data.component_type),
                Some(3 | 5..=8)
            )
    }

    pub fn selected_values(&self) -> &[String] {
        if self.is_select_menu() {
            return self
                .data
                .as_ref()
                .map_or(&[], |data| data.values.as_slice());
        }
        &[]
    }

    pub fn invoker(&self) -> Option<&User> {
        self.member
            .as_ref()
            .and_then(|member| member.user.as_ref())
            .or(self.user.as_ref())
    }

    pub fn command_data(&self) -> Option<&InteractionData> {
        self.data.as_ref().filter(|data| {
            (self.is_command() || self.is_autocomplete())
                && data.name.as_deref().is_some_and(|name| !name.is_empty())
        })
    }

    pub fn custom_id(&self) -> Option<&str> {
        if self.is_component() || self.is_modal_submit() {
            self.data
                .as_ref()?
                .custom_id
                .as_deref()
                .filter(|id| !id.is_empty())
        } else {
            None
        }
    }
}

impl InteractionData {
    /// Returns the command name followed by the selected subcommand group and subcommand.
    pub fn command_path(&self) -> Vec<&str> {
        let Some(name) = self.name.as_deref().filter(|name| !name.is_empty()) else {
            return Vec::new();
        };
        std::iter::once(name)
            .chain(self.command_branches().map(|branch| branch.name.as_str()))
            .collect()
    }

    pub fn leaf_options(&self) -> impl Iterator<Item = &InteractionOption> {
        let options = self
            .command_branches()
            .last()
            .map_or(&self.options, |branch| &branch.options);
        options.iter().filter(|option| !option.is_command_branch())
    }

    pub fn option(&self, name: &str) -> Option<&InteractionOption> {
        self.leaf_options().find(|option| option.name == name)
    }

    pub fn focused_option(&self) -> Option<&InteractionOption> {
        self.leaf_options().find(|option| option.focused)
    }

    pub fn option_user(&self, name: &str) -> Option<&User> {
        self.resolved
            .as_ref()?
            .users
            .get(self.option(name)?.as_str()?)
    }

    pub fn option_member(&self, name: &str) -> Option<Cow<'_, Member>> {
        self.resolved.as_ref()?.member(self.option(name)?.as_str()?)
    }

    pub fn option_role(&self, name: &str) -> Option<&Role> {
        self.resolved
            .as_ref()?
            .roles
            .get(self.option(name)?.as_str()?)
    }

    pub fn option_channel(&self, name: &str) -> Option<&Channel> {
        self.resolved
            .as_ref()?
            .channels
            .get(self.option(name)?.as_str()?)
    }

    pub fn option_attachment(&self, name: &str) -> Result<Option<MessageAttachment>> {
        let attachment = self
            .option(name)
            .and_then(InteractionOption::as_str)
            .and_then(|id| self.resolved.as_ref()?.attachments.get(id));
        Ok(attachment.cloned())
    }

    pub fn target_user(&self) -> Option<&User> {
        self.resolved
            .as_ref()?
            .users
            .get(self.target_id.as_deref()?)
    }

    pub fn target_message(&self) -> Option<&Message> {
        self.resolved
            .as_ref()?
            .messages
            .get(self.target_id.as_deref()?)
    }

    pub fn selected_users(&self) -> impl Iterator<Item = &User> {
        self.values
            .iter()
            .filter_map(|id| self.resolved.as_ref()?.users.get(id))
    }

    pub fn selected_members(&self) -> impl Iterator<Item = Cow<'_, Member>> {
        self.values
            .iter()
            .filter_map(|id| self.resolved.as_ref()?.member(id))
    }

    pub fn selected_roles(&self) -> impl Iterator<Item = &Role> {
        self.values
            .iter()
            .filter_map(|id| self.resolved.as_ref()?.roles.get(id))
    }

    pub fn selected_channels(&self) -> impl Iterator<Item = &Channel> {
        self.values
            .iter()
            .filter_map(|id| self.resolved.as_ref()?.channels.get(id))
    }

    /// Returns the submitted field by custom ID, including explicitly empty input.
    pub fn modal_field(&self, custom_id: &str) -> Option<&str> {
        self.components
            .iter()
            .find_map(|component| find_field(component, custom_id))
    }

    fn command_branches(&self) -> impl Iterator<Item = &InteractionOption> {
        std::iter::successors(first_branch(&self.options), |branch| {
            first_branch(&branch.options)
        })
        .take(2)
    }
}

impl Resolved {
    pub fn member(&self, id: &str) -> Option<Cow<'_, Member>> {
        let member = self.members.get(id)?;
        if let Some(user) = self.users.get(id) {
            let mut hydrated = member.clone();
            hydrated.user = Some(user.clone());
            Some(Cow::Owned(hydrated))
        } else {
            Some(Cow::Borrowed(member))
        }
    }
}

fn first_branch(options: &[InteractionOption]) -> Option<&InteractionOption> {
    options.iter().find(|option| option.is_command_branch())
}

impl InteractionOption {
    pub fn as_str(&self) -> Option<&str> {
        self.value.as_ref()?.as_str()
    }
    pub fn as_i64(&self) -> Option<i64> {
        self.value.as_ref()?.as_i64()
    }
    pub fn as_f64(&self) -> Option<f64> {
        self.value.as_ref()?.as_f64()
    }
    pub fn as_bool(&self) -> Option<bool> {
        self.value.as_ref()?.as_bool()
    }

    fn is_command_branch(&self) -> bool {
        matches!(self.kind, Some(1 | 2))
    }
}

fn find_field<'a>(field: &'a Value, custom_id: &str) -> Option<&'a str> {
    if field["custom_id"].as_str() == Some(custom_id) {
        return field["value"].as_str();
    }
    field["components"]
        .as_array()?
        .iter()
        .find_map(|field| find_field(field, custom_id))
}
