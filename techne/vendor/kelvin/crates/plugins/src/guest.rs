use std::time::{Duration, Instant};

use crate::error::Failure;

pub(crate) enum Event {
    Call { op: String, args: String, sent: Instant },
    Done(Result<String, Failure>),
    Quiet,
    Lost(String),
}

pub(crate) trait Guest: Send {
    fn wait(&mut self, timeout: Duration) -> Event;
    fn reply(&mut self, reply: String);
    fn abandon(&mut self);
}
