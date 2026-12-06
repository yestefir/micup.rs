use super::Progress;
use crate::{
    Error, Event, Result,
    gateway::{MAX_DISPATCH_BYTES, MAX_DISPATCH_QUEUE},
};
use futures_util::{StreamExt, stream::FuturesUnordered};
use std::{
    collections::VecDeque,
    future::Future,
    num::NonZeroUsize,
    pin::Pin,
    task::{Context, Poll},
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DispatchMode {
    #[default]
    Sequential,
    /// Allows handlers on the same shard to overlap. Gateway state still updates in arrival order.
    Concurrent { max_in_flight: NonZeroUsize },
}

impl DispatchMode {
    fn limit(self) -> usize {
        match self {
            Self::Sequential => 1,
            Self::Concurrent { max_in_flight } => max_in_flight.get(),
        }
    }
}

pub(super) struct DispatchQueue<F> {
    mode: DispatchMode,
    queued: VecDeque<(Event, usize)>,
    running: FuturesUnordered<Handler<F>>,
    commits: VecDeque<Checkpoint>,
    first_ticket: usize,
    bytes: usize,
}

struct Handler<F> {
    work: Pin<Box<F>>,
    ticket: usize,
}

struct Checkpoint {
    sequence: Option<u64>,
    session_id: Option<String>,
    ready: bool,
    finished: bool,
    bytes: usize,
}

impl<F: Future<Output = Result<()>>> DispatchQueue<F> {
    pub fn new(mode: DispatchMode) -> Self {
        Self {
            mode,
            queued: VecDeque::new(),
            running: FuturesUnordered::new(),
            commits: VecDeque::new(),
            first_ticket: 0,
            bytes: 0,
        }
    }

    pub fn check_capacity(&self, bytes: usize) -> Result<()> {
        if self.queued.len() + self.commits.len() >= MAX_DISPATCH_QUEUE
            || self.bytes.saturating_add(bytes) > MAX_DISPATCH_BYTES
        {
            return Err(Error::Gateway("Micup Gateway dispatch queue is full"));
        }
        Ok(())
    }

    pub fn enqueue(&mut self, event: Event, bytes: usize) {
        self.bytes += bytes;
        self.queued.push_back((event, bytes));
    }

    pub fn next_ready(&mut self) -> Option<(Event, usize)> {
        if self.running.len() < self.mode.limit() {
            self.queued.pop_front()
        } else {
            None
        }
    }

    pub fn start(
        &mut self,
        work: F,
        sequence: Option<u64>,
        session_id: Option<String>,
        ready: bool,
        bytes: usize,
    ) {
        let ticket = self.first_ticket.wrapping_add(self.commits.len());
        self.commits.push_back(Checkpoint {
            sequence,
            session_id,
            ready,
            finished: false,
            bytes,
        });
        self.running.push(Handler {
            work: Box::pin(work),
            ticket,
        });
    }

    pub fn is_running(&self) -> bool {
        !self.running.is_empty()
    }

    pub async fn completed(&mut self, progress: &mut Progress) -> Result<()> {
        let (ticket, outcome) = self.running.next().await.expect("active Gateway handler");
        outcome?;
        self.commits[ticket.wrapping_sub(self.first_ticket)].finished = true;
        // A resume cursor acknowledges a contiguous prefix. Later completions
        // stay pending if an earlier handler fails or the connection closes.
        while self.commits.front().is_some_and(|entry| entry.finished) {
            let completed = self.commits.pop_front().expect("completed dispatch");
            self.first_ticket = self.first_ticket.wrapping_add(1);
            self.bytes -= completed.bytes;
            if let Some(session_id) = completed.session_id {
                progress.session_id = Some(session_id);
                progress.sequence = None;
            }
            if let Some(sequence) = completed.sequence {
                progress.sequence = Some(sequence);
            }
            progress.ready |= completed.ready;
        }
        Ok(())
    }
}

impl<F: Future<Output = Result<()>>> Future for Handler<F> {
    type Output = (usize, Result<()>);

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        self.work
            .as_mut()
            .poll(context)
            .map(|outcome| (self.ticket, outcome))
    }
}
