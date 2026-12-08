//! UI-owned event buffers; render only receives immutable references.
use super::Command;
use amp_core::beat_worker_protocol::Preview;
use std::sync::{Arc, mpsc::SyncSender};

#[derive(Default)]
pub(super) struct Previews {
    queued: Option<Arc<Preview>>,
    retained: Vec<Arc<Preview>>,
}
impl Previews {
    pub(super) fn queue(
        &mut self,
        sender: &SyncSender<Command>,
        grid: Option<Arc<Preview>>,
    ) -> Result<(), String> {
        let unchanged = match (&self.queued, &grid) {
            (None, None) => true,
            (Some(current), Some(next)) => Arc::ptr_eq(current, next),
            _ => false,
        };
        if unchanged {
            return Ok(());
        }
        let retain = grid
            .as_ref()
            .is_some_and(|grid| !self.retained.iter().any(|held| Arc::ptr_eq(held, grid)));
        if let Some(grid) = &grid {
            if grid.beat_count() == 0 {
                return Err("This suggestion has no beats to audition".into());
            }
            if retain {
                if self.retained.len() >= 32 {
                    return Err("Stop preview, then try the suggestion again".into());
                }
                // Retain before enqueueing. Engine drops this owner only
                // after stopping its CPAL stream.
                self.retained.push(grid.clone());
            }
        }
        // This command cannot start playback, change deck intent, or claim
        // output from a receiver. An unsuccessful send exposes no new buffer.
        if sender
            .try_send(Command::GridClickPreview(grid.clone()))
            .is_err()
        {
            if retain {
                drop(self.retained.pop());
            }
            return Err("Audio command queue is busy".into());
        }
        self.queued = grid;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn grid() -> Arc<Preview> {
        Arc::new(
            Preview::from_proposal(
                &serde_json::json!({"duration":2.,"beats":[0.1,0.4,0.9],"downbeats":[0.1]}),
            )
            .unwrap(),
        )
    }
    #[test]
    fn queue_failure_retries_and_replaced_buffers_survive_until_stream_owner_drops() {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let mut owner = Previews::default();
        let grid = grid();
        let weak = Arc::downgrade(&grid);
        tx.send(Command::Cancel).unwrap();
        assert!(owner.queue(&tx, Some(grid.clone())).is_err());
        assert!(matches!(rx.recv().unwrap(), Command::Cancel));
        owner.queue(&tx, Some(grid.clone())).unwrap();
        // Identical redraws need no command, even when the queue is full.
        owner.queue(&tx, Some(grid.clone())).unwrap();
        assert!(matches!(
            rx.recv().unwrap(),
            Command::GridClickPreview(Some(_))
        ));
        owner.queue(&tx, None).unwrap();
        assert!(matches!(
            rx.recv().unwrap(),
            Command::GridClickPreview(None)
        ));
        drop(grid);
        assert!(
            weak.upgrade().is_some(),
            "Replacing on render cannot free events"
        );
        drop(owner);
        assert!(weak.upgrade().is_none());
    }
    #[test]
    fn retained_memory_is_bounded_and_empty_grids_never_replace_a_mode() {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let mut owner = Previews::default();
        for _ in 0..32 {
            owner.queue(&tx, Some(grid())).unwrap();
            drop(rx.recv().unwrap());
        }
        assert!(owner.queue(&tx, Some(grid())).is_err());
        let empty = Arc::new(
            Preview::from_proposal(&serde_json::json!({"duration":2.,"beats":[],"downbeats":[]}))
                .unwrap(),
        );
        assert!(owner.queue(&tx, Some(empty)).is_err());
        assert!(rx.try_recv().is_err());
        owner.queue(&tx, None).unwrap();
        assert!(matches!(
            rx.recv().unwrap(),
            Command::GridClickPreview(None)
        ));
    }
}
