use super::Session;
use crate::{
    Result,
    model::{CustomStatus, Presence, PresenceStatus},
};
use serde::Deserialize;
use serde_json::Value;

impl Session {
    pub fn presence(&self) -> Presence {
        published(self.presence.borrow().as_ref())
    }

    /// Sets the presence to publish on the Gateway. Changes made while disconnected
    /// are applied when the session identifies or resumes.
    pub fn update_presence(&self, presence: Presence) -> Result<()> {
        let presence = serde_json::to_value(presence.normalize()?)?;
        self.presence.send_if_modified(|current| {
            if current.as_ref() == Some(&presence) {
                return false;
            }
            *current = Some(presence);
            true
        });
        Ok(())
    }

    pub fn set_status(&self, status: PresenceStatus) -> Result<()> {
        self.modify_presence(|presence| presence.status = status)
    }

    pub fn set_custom_status(&self, status: Option<CustomStatus>) -> Result<()> {
        self.modify_presence(move |presence| presence.custom_status = status)
    }

    fn modify_presence(&self, update: impl FnOnce(&mut Presence)) -> Result<()> {
        let mut result = Ok(());
        self.presence.send_if_modified(|current| {
            let mut new = published(current.as_ref());
            update(&mut new);
            match new
                .normalize()
                .and_then(|new| Ok(serde_json::to_value(new)?))
            {
                Ok(new) if current.as_ref() != Some(&new) => {
                    *current = Some(new);
                    true
                }
                Ok(_) => false,
                Err(error) => {
                    result = Err(error);
                    false
                }
            }
        });
        result
    }
}

fn published(raw: Option<&Value>) -> Presence {
    raw.and_then(|value| Presence::deserialize(value).ok())
        .unwrap_or_default()
        .active()
}

pub(super) fn active_payload(mut raw: Value) -> Value {
    if raw["custom_status"].is_object()
        && Presence::deserialize(&raw)
            .is_ok_and(|presence| presence.active().custom_status.is_none())
    {
        raw["custom_status"] = Value::Null;
    }
    raw
}
