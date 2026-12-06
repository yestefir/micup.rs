use super::{Client, wait::InteractionReceiver};
use crate::{
    Error, RestClient, Result,
    interaction::{InteractionContext, ReplyState},
    model::{
        Interaction, Message, MessageBody, MessageReference,
        components::{ActionRow, Button, ButtonStyle},
    },
};
use std::{
    fmt::Write,
    future::{Future, pending},
    sync::Arc,
    time::Duration,
};
use tokio::sync::broadcast;

pub enum PageTarget<'a> {
    Message(&'a Message),
    Interaction(&'a mut InteractionContext),
}

#[derive(Clone, Debug)]
pub struct PageLabels {
    pub first: String,
    pub previous: String,
    pub next: String,
    pub last: String,
    pub stop: String,
}

impl Default for PageLabels {
    fn default() -> Self {
        Self {
            first: "«".into(),
            previous: "‹".into(),
            next: "›".into(),
            last: "»".into(),
            stop: "✕".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct PaginateOptions {
    pub timeout: Duration,
    pub only_invoker: bool,
    pub ephemeral: bool,
    pub start_page: usize,
    pub jump_buttons: bool,
    pub labels: PageLabels,
    pub denied_reply: Option<String>,
}

impl Default for PaginateOptions {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(120),
            only_invoker: true,
            ephemeral: false,
            start_page: 0,
            jump_buttons: false,
            labels: PageLabels::default(),
            denied_reply: Some("Only the original user can use these buttons.".into()),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PaginateReason {
    Finished,
    Stopped,
    Timeout,
    Aborted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PaginateResult {
    pub reason: PaginateReason,
    /// Zero-based last displayed page.
    pub page: usize,
}

/// A cloneable paginator that can be captured by a command handler.
#[derive(Clone)]
pub struct Paginator {
    rest: RestClient,
    interactions: broadcast::Sender<Arc<Interaction>>,
    shutdown: broadcast::Sender<()>,
}

impl Client {
    pub fn paginator(&self) -> Paginator {
        Paginator {
            rest: self.rest().clone(),
            interactions: self.interactions.clone(),
            shutdown: self.shutdown.clone(),
        }
    }
}

impl Paginator {
    pub async fn paginate<F, Fut>(
        &self,
        target: PageTarget<'_>,
        count: usize,
        load: F,
        options: PaginateOptions,
    ) -> Result<PaginateResult>
    where
        F: FnMut(usize) -> Fut,
        Fut: Future<Output = Result<MessageBody>>,
    {
        self.paginate_until(target, count, load, options, pending())
            .await
    }

    pub async fn paginate_until<F, Fut, C>(
        &self,
        mut target: PageTarget<'_>,
        count: usize,
        mut load: F,
        options: PaginateOptions,
        cancel: C,
    ) -> Result<PaginateResult>
    where
        F: FnMut(usize) -> Fut,
        Fut: Future<Output = Result<MessageBody>>,
        C: Future<Output = ()>,
    {
        let mut page = options.start_page;
        if page >= count || options.timeout.is_zero() {
            return Err(Error::Configuration(
                "invalid Micup pagination page count, start page, or timeout",
            ));
        }
        let invoker = target.invoker().map(str::to_owned);
        if count > 1 && options.only_invoker && invoker.is_none() {
            return Err(Error::Configuration("Micup pagination requires an invoker"));
        }
        let prefix = random_prefix()?;
        let mut receiver = InteractionReceiver {
            interactions: self.interactions.subscribe(),
            shutdown: self.shutdown.subscribe(),
        };
        tokio::pin!(cancel);
        let first = tokio::select! {
            biased;
            _ = &mut cancel => return Ok(PaginateResult { reason: PaginateReason::Aborted, page }),
            first = load(page) => first?,
        };
        let first = page_body(first, &prefix, page, count, &options)?;
        let message = target.publish(&self.rest, first, options.ephemeral).await?;
        if count == 1 {
            return Ok(PaginateResult {
                reason: PaginateReason::Finished,
                page,
            });
        }

        let reason = loop {
            let received = tokio::select! {
                biased;
                _ = &mut cancel => break PaginateReason::Aborted,
                received = receiver.matching(|event| action_for(event, &prefix).is_some(), Some(options.timeout)) => received,
            };
            let event = match received {
                Ok(event) => event,
                Err(Error::InteractionWaitTimedOut) => break PaginateReason::Timeout,
                Err(Error::GatewayDisconnected) => break PaginateReason::Aborted,
                Err(error) => return Err(error),
            };
            let Some(action) = action_for(&event, &prefix) else {
                continue;
            };
            let mut click = self.rest.interaction((*event).clone());
            if options.only_invoker
                && click.raw().invoker().map(|user| &user.id) != invoker.as_ref()
            {
                if let Some(reply) = &options.denied_reply {
                    let _ = click.reply(&MessageBody::text(reply), true).await;
                }
                continue;
            }
            let next = match action {
                "first" => 0,
                "previous" => page.saturating_sub(1),
                "next" => (page + 1).min(count - 1),
                "last" => count - 1,
                "stop" => {
                    click
                        .update(&MessageBody::default().with_components(Vec::new())?)
                        .await?;
                    return Ok(PaginateResult {
                        reason: PaginateReason::Stopped,
                        page,
                    });
                }
                _ => continue,
            };
            let content = tokio::select! {
                biased;
                _ = &mut cancel => break PaginateReason::Aborted,
                content = load(next) => content,
            };
            let content = match content
                .and_then(|content| page_body(content, &prefix, next, count, &options))
            {
                Ok(content) => content,
                Err(error) => {
                    let _ = click
                        .reply(&MessageBody::text("Could not load that page."), true)
                        .await;
                    return Err(error);
                }
            };
            click.update(&content).await?;
            page = next;
        };

        let disabled = MessageBody::default()
            .with_components(vec![navigation(&prefix, page, count, &options)?.disabled()])?;
        if let Some(message) = message {
            let _ = self
                .rest
                .edit_message(&message.channel_id, &message.id, &disabled)
                .await;
        } else if let PageTarget::Interaction(target) = target {
            let _ = target.edit_reply(&disabled, &[]).await;
        }
        Ok(PaginateResult { reason, page })
    }
}

impl PageTarget<'_> {
    fn invoker(&self) -> Option<&str> {
        match self {
            Self::Message(message) => Some(&message.author.id),
            Self::Interaction(interaction) => {
                interaction.raw().invoker().map(|user| user.id.as_str())
            }
        }
    }

    async fn publish(
        &mut self,
        rest: &RestClient,
        mut content: MessageBody,
        ephemeral: bool,
    ) -> Result<Option<Message>> {
        match self {
            Self::Message(message) => {
                content.message_reference = Some(MessageReference {
                    message_id: message.id.clone(),
                    channel_id: message.channel_id.clone(),
                });
                rest.send_message(&message.channel_id, &content)
                    .await
                    .map(Some)
            }
            Self::Interaction(interaction) => {
                if interaction.state() == ReplyState::Fresh {
                    interaction.reply(&content, ephemeral).await?;
                } else {
                    interaction.edit_reply(&content, &[]).await?;
                }
                Ok(None)
            }
        }
    }
}

fn action_for<'a>(event: &'a Interaction, prefix: &str) -> Option<&'a str> {
    if !event.is_button() {
        return None;
    }
    event
        .custom_id()?
        .strip_prefix(prefix)
        .filter(|action| matches!(*action, "first" | "previous" | "next" | "last" | "stop"))
}

fn random_prefix() -> Result<String> {
    let mut bytes = [0_u8; 12];
    getrandom::fill(&mut bytes)
        .map_err(|_| Error::Configuration("Micup could not generate pagination controls"))?;
    let mut prefix = String::from("pg-");
    for byte in bytes {
        let _ = write!(prefix, "{byte:02x}");
    }
    prefix.push(':');
    Ok(prefix)
}

fn page_body(
    mut body: MessageBody,
    prefix: &str,
    page: usize,
    count: usize,
    options: &PaginateOptions,
) -> Result<MessageBody> {
    body.content.get_or_insert_with(String::new);
    body.embeds.get_or_insert_with(Vec::new);
    let controls = if count > 1 {
        vec![navigation(prefix, page, count, options)?]
    } else {
        Vec::new()
    };
    body.with_components(controls)
}

fn navigation(
    prefix: &str,
    page: usize,
    count: usize,
    options: &PaginateOptions,
) -> Result<ActionRow> {
    let labels = &options.labels;
    let button = |style, action, label: &str, disabled| {
        let mut button = Button::new(style, format!("{prefix}{action}"), label);
        button.disabled = Some(disabled);
        button
    };
    let common = ButtonStyle::Secondary;
    let start = page == 0;
    let end = page == count - 1;
    let mut buttons = Vec::with_capacity(5);
    if options.jump_buttons {
        buttons.push(button(common, "first", &labels.first, start));
    }
    buttons.push(button(common, "previous", &labels.previous, start));
    buttons.push(button(
        common,
        "page",
        &format!("{}/{count}", page + 1),
        true,
    ));
    buttons.push(button(common, "next", &labels.next, end));
    if options.jump_buttons {
        buttons.push(button(common, "last", &labels.last, end));
    } else {
        buttons.push(button(ButtonStyle::Danger, "stop", &labels.stop, false));
    }
    ActionRow::buttons(&buttons)
}
