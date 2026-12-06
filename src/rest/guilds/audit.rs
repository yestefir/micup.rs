use super::next_snowflake_cursor;
use crate::{
    Error, Result,
    model::{AuditLog, AuditLogEntry, limits::AUDIT_LOG_ENTRIES},
    rest::{Method, RestClient, checked_limit, id, pagination::page_stream, query_pairs},
};
use futures_util::Stream;

#[derive(Clone, Copy, Debug, Default)]
pub struct AuditLogQuery<'a> {
    pub before: Option<&'a str>,
    pub after: Option<&'a str>,
    pub user_id: Option<&'a str>,
    pub action_type: Option<u16>,
    pub limit: Option<u16>,
}

impl RestClient {
    pub async fn audit_log(&self, guild: &str, query: AuditLogQuery<'_>) -> Result<AuditLog> {
        if query.before.is_some() && query.after.is_some() {
            return Err(Error::Configuration("Micup audit logs take one cursor"));
        }
        let limit = checked_limit(query.limit, AUDIT_LOG_ENTRIES)?;
        let action = query.action_type.map(|action| action.to_string());
        let query = query_pairs([
            ("before", query.before.map(id).transpose()?),
            ("after", query.after.map(id).transpose()?),
            ("user_id", query.user_id.map(id).transpose()?),
            ("action_type", action.as_deref()),
            ("limit", limit.as_deref()),
        ]);
        self.request(
            Method::GET,
            &["guilds", id(guild)?, "audit-logs"],
            &query,
            None,
        )
        .await
    }

    pub fn iterate_audit_log<'a>(
        &'a self,
        guild: &'a str,
        user_id: Option<&'a str>,
        action_type: Option<u16>,
    ) -> impl Stream<Item = Result<AuditLogEntry>> + 'a {
        page_stream(None, move |before| async move {
            let page = self
                .audit_log(
                    guild,
                    AuditLogQuery {
                        before: before.as_deref(),
                        user_id,
                        action_type,
                        limit: Some(AUDIT_LOG_ENTRIES),
                        after: None,
                    },
                )
                .await?;
            let last = (page.entries.len() >= usize::from(AUDIT_LOG_ENTRIES))
                .then(|| page.entries.last().map(|entry| entry.id.as_str()))
                .flatten();
            let next = next_snowflake_cursor(last, before.as_deref(), false)?;
            Ok((page.entries, next))
        })
    }
}
