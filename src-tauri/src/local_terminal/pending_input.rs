use std::sync::mpsc::SyncSender;

// A full terminal queue is temporary. Keep at most one unacknowledged
// chunk so write_all cannot mistake backpressure for a closed stream.
pub(super) struct PendingInput(pub Vec<u8>, pub SyncSender<usize>);

impl PendingInput {
    pub(super) fn submit(self, send: impl FnOnce(&[u8]) -> usize) -> Option<Self> {
        let accepted = send(&self.0);
        if accepted == 0 && !self.0.is_empty() {
            return Some(self);
        }
        let _ = self.1.send(accepted);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{sync_channel, TryRecvError};

    #[test]
    fn full_input_queue_defers_ack_until_progress_or_disconnect() {
        let (ack, result) = sync_channel(1);
        let chunk = PendingInput(b"paste".to_vec(), ack);
        let chunk = chunk.submit(|_| 0).unwrap();
        assert_eq!(result.try_recv(), Err(TryRecvError::Empty));
        let mut output = Vec::new();
        assert!(chunk
            .submit(|bytes| {
                output.extend_from_slice(&bytes[..3]);
                3
            })
            .is_none());
        assert_eq!(result.recv().unwrap(), 3);
        assert_eq!(output, b"pas");

        let (ack, result) = sync_channel(1);
        let pending = PendingInput(b"te".to_vec(), ack).submit(|_| 0);
        drop(pending);
        assert_eq!(result.try_recv(), Err(TryRecvError::Disconnected));
    }
}
