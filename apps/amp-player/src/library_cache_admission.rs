//! One short admission/eviction critical section; no network I/O is allowed under this gate.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};
#[derive(Default)]
pub(crate) struct State {
    next: u64,
    pending: BTreeMap<u64, (usize, PathBuf)>,
    active: BTreeMap<usize, PathBuf>,
    retiring: BTreeMap<usize, BTreeSet<PathBuf>>,
    candidates: BTreeMap<PathBuf, usize>,
}
impl State {
    pub(crate) fn held(&self, path: &Path) -> bool {
        self.active.values().any(|p| p == path)
            || self.retiring.values().any(|paths| paths.contains(path))
            || self.pending.values().any(|(_, p)| p == path)
            || self.candidates.contains_key(path)
    }
}
#[derive(Clone, Default)]
pub struct Residency {
    state: Arc<Mutex<State>>,
}
pub struct Candidate {
    residency: Residency,
    path: PathBuf,
}
pub struct Admission {
    residency: Residency,
    token: u64,
    deck: usize,
    done: bool,
}
impl Residency {
    pub(crate) fn lock(&self) -> Result<MutexGuard<'_, State>, String> {
        self.state
            .lock()
            .map_err(|_| "Library cache admission stopped".into())
    }
    pub(crate) fn candidate_locked(&self, state: &mut State, path: &Path) -> Candidate {
        *state.candidates.entry(path.into()).or_default() += 1;
        Candidate {
            residency: self.clone(),
            path: path.into(),
        }
    }
    pub fn candidate(&self, root: &Path, path: &Path) -> Result<Candidate, String> {
        let mut state = self.lock()?;
        if !root.join(path).is_file() {
            return Err("Library asset was evicted; buffer it again".into());
        }
        Ok(self.candidate_locked(&mut state, path))
    }
    pub fn admit(&self, root: &Path, path: &Path, deck: usize) -> Result<Admission, String> {
        let mut state = self.lock()?;
        if !root.join(path).is_file() {
            return Err("Library asset was evicted; current deck kept".into());
        }
        state.next = state
            .next
            .checked_add(1)
            .ok_or("Library admission generation exhausted")?;
        let token = state.next;
        state.pending.insert(token, (deck, path.into()));
        Ok(Admission {
            residency: self.clone(),
            token,
            deck,
            done: false,
        })
    }
    pub fn local_replacement(&self, deck: usize) {
        if let Ok(mut state) = self.lock() {
            if let Some(old) = state.active.remove(&deck) {
                state.retiring.entry(deck).or_default().insert(old);
            }
        }
    }
    pub fn confirmed(&self, deck: usize) {
        if let Ok(mut state) = self.lock() {
            state.retiring.remove(&deck);
        }
    }
    pub fn clear(&self, deck: usize) {
        if let Ok(mut state) = self.lock() {
            state.active.remove(&deck);
            state.retiring.remove(&deck);
            state.pending.retain(|_, (d, _)| *d != deck);
        }
    }
    pub fn clear_all(&self) {
        if let Ok(mut state) = self.lock() {
            state.active.clear();
            state.retiring.clear();
            state.pending.clear();
        }
    }
}
impl Admission {
    pub fn commit(mut self) -> Result<(), String> {
        let mut state = self.residency.lock()?;
        let (_, path) = state
            .pending
            .remove(&self.token)
            .ok_or("Library load admission was cancelled")?;
        if let Some(old) = state.active.insert(self.deck, path) {
            state.retiring.entry(self.deck).or_default().insert(old);
        }
        self.done = true;
        Ok(())
    }
}
impl Drop for Admission {
    fn drop(&mut self) {
        if !self.done
            && let Ok(mut state) = self.residency.lock()
        {
            state.pending.remove(&self.token);
        }
    }
}
impl Drop for Candidate {
    fn drop(&mut self) {
        if let Ok(mut state) = self.residency.lock() {
            if let Some(count) = state.candidates.get_mut(&self.path) {
                *count -= 1;
                if *count == 0 {
                    state.candidates.remove(&self.path);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replacement_keeps_old_and_new_until_audio_callback_confirms() {
        let root = tempfile::tempdir().unwrap();
        for name in ["a", "b"] {
            std::fs::write(root.path().join(name), b"audio").unwrap();
        }
        let gate = Residency::default();
        gate.admit(root.path(), Path::new("a"), 0)
            .unwrap()
            .commit()
            .unwrap();
        let pending = gate.admit(root.path(), Path::new("b"), 0).unwrap();
        {
            let state = gate.lock().unwrap();
            assert!(state.held(Path::new("a")));
            assert!(state.held(Path::new("b")));
        }
        pending.commit().unwrap();
        assert!(gate.lock().unwrap().held(Path::new("a")));
        gate.confirmed(0);
        let state = gate.lock().unwrap();
        assert!(!state.held(Path::new("a")));
        assert!(state.held(Path::new("b")));
    }
    #[test]
    fn failed_load_rolls_back_without_releasing_current_deck() {
        let root = tempfile::tempdir().unwrap();
        for name in ["a", "b"] {
            std::fs::write(root.path().join(name), b"audio").unwrap();
        }
        let gate = Residency::default();
        gate.admit(root.path(), Path::new("a"), 0)
            .unwrap()
            .commit()
            .unwrap();
        drop(gate.admit(root.path(), Path::new("b"), 0).unwrap());
        let state = gate.lock().unwrap();
        assert!(state.held(Path::new("a")));
        assert!(!state.held(Path::new("b")));
    }
    #[test]
    fn missing_file_never_gets_an_audio_admission() {
        let root = tempfile::tempdir().unwrap();
        assert!(
            Residency::default()
                .admit(root.path(), Path::new("gone"), 0)
                .is_err()
        );
    }
}
