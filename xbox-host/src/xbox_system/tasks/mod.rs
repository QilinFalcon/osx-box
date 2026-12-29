//! Task queues and asynchronous calls, by the rules of Microsoft's public `XTaskQueue` and
//! `XAsync`. Every asynchronous answer of the host goes through here.
pub mod calls;
pub mod edge;
pub mod queue;
mod threads;
