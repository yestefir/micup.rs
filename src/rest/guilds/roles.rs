use super::name_length;
use crate::{
    Error, Result,
    model::{Patch, Permissions, Role, limits},
    rest::{Method, RestClient, id},
};
use serde::Serialize;
use serde_json::json;
use std::collections::HashSet;

#[derive(Clone, Debug, Default, Serialize)]
pub struct RoleEdit {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permissions: Option<Permissions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hoist: Option<bool>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub hoist_position: Patch<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mentionable: Option<bool>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub icon: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub unicode_emoji: Patch<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RolePosition {
    pub id: String,
    pub position: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct HoistedRolePosition {
    pub id: String,
    pub hoist_position: u32,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct RoleCreate<'a> {
    #[serde(flatten)]
    pub settings: &'a RoleEdit,
    /// Copies the new role's icon from this role.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_source_role_id: Option<&'a str>,
}

impl RestClient {
    pub async fn guild_roles(&self, guild: &str) -> Result<Vec<Role>> {
        self.request(Method::GET, &["guilds", id(guild)?, "roles"], &[], None)
            .await
    }

    pub async fn get_role(&self, guild: &str, role: &str) -> Result<Role> {
        self.request(
            Method::GET,
            &["guilds", id(guild)?, "roles", id(role)?],
            &[],
            None,
        )
        .await
    }

    pub async fn create_role(
        &self,
        guild: &str,
        role: &RoleEdit,
        reason: Option<&str>,
    ) -> Result<Role> {
        self.create_role_with_options(
            guild,
            &RoleCreate {
                settings: role,
                icon_source_role_id: None,
            },
            reason,
        )
        .await
    }

    pub async fn create_role_with_options(
        &self,
        guild: &str,
        role: &RoleCreate<'_>,
        reason: Option<&str>,
    ) -> Result<Role> {
        if role.settings.name.is_none() {
            return Err(Error::Configuration("a Micup role requires a name"));
        }
        validate_role(role.settings)?;
        if let Some(source_id) = role.icon_source_role_id {
            id(source_id)?;
        }
        self.audited(
            Method::POST,
            &["guilds", id(guild)?, "roles"],
            Some(&json!(role)),
            reason,
        )
        .await
    }

    pub async fn edit_role(
        &self,
        guild: &str,
        role: &str,
        edit: &RoleEdit,
        reason: Option<&str>,
    ) -> Result<Role> {
        validate_role(edit)?;
        let body = serde_json::to_value(edit)?;
        if body
            .as_object()
            .is_some_and(|properties| properties.is_empty())
        {
            return Err(Error::Configuration("Micup role edit has no changes"));
        }
        self.audited(
            Method::PATCH,
            &["guilds", id(guild)?, "roles", id(role)?],
            Some(&body),
            reason,
        )
        .await
    }

    pub async fn delete_role(&self, guild: &str, role: &str, reason: Option<&str>) -> Result<()> {
        if guild == role {
            return Err(Error::Configuration(
                "the Micup everyone role cannot be deleted",
            ));
        }
        self.audited_empty(
            Method::DELETE,
            &["guilds", id(guild)?, "roles", id(role)?],
            None,
            reason,
        )
        .await
    }

    pub async fn move_roles(
        &self,
        guild: &str,
        positions: &[RolePosition],
        reason: Option<&str>,
    ) -> Result<()> {
        validate_positions(guild, positions.iter().map(|entry| entry.id.as_str()))?;
        self.audited_empty(
            Method::PATCH,
            &["guilds", id(guild)?, "roles"],
            Some(&json!(positions)),
            reason,
        )
        .await
    }

    pub async fn move_hoisted_roles(
        &self,
        guild: &str,
        positions: &[HoistedRolePosition],
        reason: Option<&str>,
    ) -> Result<()> {
        validate_positions(guild, positions.iter().map(|entry| entry.id.as_str()))?;
        self.audited_empty(
            Method::PATCH,
            &["guilds", id(guild)?, "roles", "hoist-positions"],
            Some(&json!(positions)),
            reason,
        )
        .await
    }

    pub async fn reset_hoisted_roles(&self, guild: &str, reason: Option<&str>) -> Result<()> {
        self.audited_empty(
            Method::DELETE,
            &["guilds", id(guild)?, "roles", "hoist-positions"],
            None,
            reason,
        )
        .await
    }
}

fn validate_role(role: &RoleEdit) -> Result<()> {
    if matches!(
        (&role.icon, &role.unicode_emoji),
        (Patch::Set(_), Patch::Set(_))
    ) {
        return Err(Error::Configuration(
            "a Micup role can have one image icon or Unicode emoji",
        ));
    }
    if role
        .name
        .as_deref()
        .is_some_and(|name| !name_length(name, limits::ROLE_NAME))
        || role.color.is_some_and(|color| color > limits::ROLE_COLOR)
        || [&role.icon, &role.unicode_emoji]
            .iter()
            .any(|patch| matches!(patch, Patch::Set(value) if value.is_empty()))
    {
        return Err(Error::Configuration("invalid Micup role settings"));
    }
    Ok(())
}

fn validate_positions<'a>(guild: &str, positions: impl Iterator<Item = &'a str>) -> Result<()> {
    let mut seen = HashSet::new();
    for role in positions {
        if id(role)? == guild || !seen.insert(role) {
            return Err(Error::Configuration(
                "Micup role positions must be unique and exclude the everyone role",
            ));
        }
    }
    if seen.is_empty() {
        return Err(Error::Configuration(
            "provide at least one Micup role position",
        ));
    }
    Ok(())
}
