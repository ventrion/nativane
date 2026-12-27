//! The tool calls take their turns in the order in which they arrive. Each
//! would else run on a thread and a connection of its own, so that a click
//! could overtake the value that was to be set before it.
//!
//! A turn is given where the messages are read, one after the other, and not
//! where they are handled, which is in tasks that may start in any order.

use std::borrow::Cow;
use std::sync::{Arc, Mutex, PoisonError};

use rmcp::RoleServer;
use rmcp::model::{ClientRequest, Extensions, JsonRpcMessage};
use rmcp::service::{RxJsonRpcMessage, TxJsonRpcMessage};
use rmcp::transport::Transport;
use tokio::sync::{oneshot, watch};

/// What the turn before hands on when it is over: nothing, or what it has
/// still been waiting for itself, as it did not wait for its turn.
struct Before(oneshot::Receiver<Before>);

/// The place of a call in the line. It is over when this is dropped.
pub(crate) struct Turn {
    /// `None` once the turn has come.
    before: Option<oneshot::Receiver<Before>>,
    after: Option<oneshot::Sender<Before>>,
}

impl Turn {
    /// Returns when every call that arrived before is over. It may be given up
    /// on: the turns behind this one then still wait for those before it.
    pub(crate) async fn come(&mut self) {
        while let Some(before) = &mut self.before {
            self.before = before.await.ok().map(|Before(earlier)| earlier);
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        if let (Some(before), Some(after)) = (self.before.take(), self.after.take()) {
            // Nobody may be behind.
            let _ = after.send(Before(before));
        }
    }
}

/// The turn that a request carries to where it is handled.
#[derive(Clone)]
struct Place(Arc<Mutex<Option<Turn>>>);

/// The turn of the request with these extensions.
pub(crate) fn turn(extensions: &Extensions) -> Option<Turn> {
    let place = extensions.get::<Place>()?;
    let mut turn = place.0.lock().unwrap_or_else(PoisonError::into_inner);
    turn.take()
}

/// A transport that gives every tool call its turn.
pub(crate) struct InOrder<T> {
    inner: T,
    /// Is told that the call that arrived last is over.
    last: oneshot::Receiver<Before>,
    /// Says that nothing more will arrive.
    closed: watch::Sender<bool>,
}

impl<T> InOrder<T> {
    pub(crate) fn new(inner: T, closed: watch::Sender<bool>) -> InOrder<T> {
        // There is no call before the first.
        let (_, last) = oneshot::channel();
        InOrder {
            inner,
            last,
            closed,
        }
    }

    fn line_up(&mut self) -> Place {
        let (after, next) = oneshot::channel();
        let turn = Turn {
            before: Some(std::mem::replace(&mut self.last, next)),
            after: Some(after),
        };
        Place(Arc::new(Mutex::new(Some(turn))))
    }
}

impl<T: Transport<RoleServer>> Transport<RoleServer> for InOrder<T> {
    type Error = T::Error;

    fn name() -> Cow<'static, str> {
        T::name()
    }

    fn send(
        &mut self,
        item: TxJsonRpcMessage<RoleServer>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send + 'static {
        self.inner.send(item)
    }

    async fn receive(&mut self) -> Option<RxJsonRpcMessage<RoleServer>> {
        // Nothing is awaited after this, so no message gets lost.
        let mut message = self.inner.receive().await;
        match &mut message {
            Some(JsonRpcMessage::Request(request)) => {
                if let ClientRequest::CallToolRequest(call) = &mut request.request {
                    call.extensions.insert(self.line_up());
                }
            }
            None => {
                self.closed.send_replace(true);
            }
            Some(_) => {}
        }
        message
    }

    fn close(&mut self) -> impl Future<Output = Result<(), Self::Error>> + Send {
        self.inner.close()
    }
}
