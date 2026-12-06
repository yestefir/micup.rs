use std::{collections::VecDeque, time::Duration};
use tokio::time::Instant;

pub(crate) struct Window {
    sent: VecDeque<Instant>,
    budget: usize,
    period: Duration,
}

impl Window {
    pub(crate) fn new(budget: usize, period: Duration) -> Self {
        Self {
            sent: VecDeque::with_capacity(budget),
            budget,
            period,
        }
    }

    pub(crate) fn available(&mut self, now: Instant) -> Instant {
        while self
            .sent
            .front()
            .is_some_and(|time| *time + self.period <= now)
        {
            self.sent.pop_front();
        }
        if self.sent.len() >= self.budget {
            self.sent[0] + self.period
        } else {
            now
        }
    }

    pub(crate) fn record(&mut self, now: Instant) {
        self.sent.push_back(now);
    }
}
