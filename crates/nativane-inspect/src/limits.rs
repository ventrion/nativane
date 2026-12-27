//! What the inspection allows. Beyond a limit, only the client that exceeds it
//! is affected.

use std::time::Duration;

/// The longest request, in bytes. A longer one gets an error.
pub const MAX_REQUEST_BYTES: usize = 1024 * 1024;

/// How many clients an application serves at the same time. One more gets an
/// error and is disconnected.
pub const MAX_CONNECTIONS: usize = 16;

/// How long a client may take to send its next request completely. Then it is
/// disconnected.
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(60);

/// How long a client may take to read a response completely. Then it is
/// disconnected.
pub const WRITE_TIMEOUT: Duration = Duration::from_secs(30);

/// How long the application may take to answer. After that the client gets an
/// error, and a request that the application has not started with is dropped.
pub const ANSWER_TIMEOUT: Duration = Duration::from_secs(30);

/// How long a request waits, before and after what it does taken together, for an
/// application that has more to do than it gets done at once. After that it goes on
/// with what there is, and the answer to an action says so.
pub const SETTLING_TIMEOUT: Duration = Duration::from_secs(5);

/// How long a request waits for the platform to draw the windows that the answer
/// is about, once the application has settled. After that the answer comes with what there is, and says so.
pub const DRAWING_TIMEOUT: Duration = Duration::from_secs(1);

/// How long an application that ends waits until answers it has already given,
/// such as the one to `close`, are sent.
pub const ENDING_TIMEOUT: Duration = Duration::from_secs(1);

/// The longest response that a client reads, in bytes.
pub const MAX_RESPONSE_BYTES: usize = 256 * 1024 * 1024;

/// How long a client waits for a response.
pub const RESPONSE_TIMEOUT: Duration = Duration::from_secs(45);
