//! The body of a forwarded answer: all of it, or the first bytes and then a reset of the client connection.

use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use hyper::body::{Body, Frame, SizeHint};
use tokio::sync::watch;
use tokio::time::{Sleep, sleep};

use super::reset;

const CHUNK: usize = 64 * 1024;
/// Before a reset, the bytes already queued get this long to reach the wire.
const RESET_GRACE: Duration = Duration::from_millis(50);

/// The forwarded answer; with `stop`, only that many bytes, then the connection is reset.
pub struct ProxyBody {
    data: Bytes,
    pos: usize,
    stop: usize,
    reset: bool,
    waiting: Option<Pin<Box<Sleep>>>,
    abort: Arc<watch::Sender<bool>>,
}

impl ProxyBody {
    pub(super) fn new(data: Bytes, stop: Option<usize>, abort: Arc<watch::Sender<bool>>) -> Self {
        let len = data.len();
        Self {
            data,
            pos: 0,
            stop: stop.unwrap_or(len).min(len),
            reset: stop.is_some(),
            waiting: None,
            abort,
        }
    }
}

impl Body for ProxyBody {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, io::Error>>> {
        let this = self.get_mut();
        if this.pos < this.stop {
            let next = (this.pos + CHUNK).min(this.stop);
            let chunk = this.data.slice(this.pos..next);
            this.pos = next;
            return Poll::Ready(Some(Ok(Frame::data(chunk))));
        }
        if !this.reset {
            return Poll::Ready(None);
        }
        let waiting = this
            .waiting
            .get_or_insert_with(|| Box::pin(sleep(RESET_GRACE)));
        if waiting.as_mut().poll(cx).is_pending() {
            return Poll::Pending;
        }
        this.abort.send_replace(true);
        Poll::Ready(Some(Err(reset("connection reset by rule"))))
    }

    fn is_end_stream(&self) -> bool {
        !self.reset && self.pos >= self.data.len()
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact((self.data.len() - self.pos) as u64)
    }
}
