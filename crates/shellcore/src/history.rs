//! Back/forward navigation history.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct History {
    current: PathBuf,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
}

impl History {
    pub fn new(start: PathBuf) -> Self {
        Self {
            current: start,
            back: Vec::new(),
            forward: Vec::new(),
        }
    }

    pub fn current(&self) -> &Path {
        &self.current
    }

    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// Move to a new location. A no-op (returns false) when it is the same
    /// place; any forward history is discarded.
    pub fn navigate(&mut self, target: PathBuf) -> bool {
        if target == self.current {
            return false;
        }
        let old = std::mem::replace(&mut self.current, target);
        self.back.push(old);
        self.forward.clear();
        true
    }

    pub fn go_back(&mut self) -> Option<&Path> {
        let target = self.back.pop()?;
        let old = std::mem::replace(&mut self.current, target);
        self.forward.push(old);
        Some(&self.current)
    }

    pub fn go_forward(&mut self) -> Option<&Path> {
        let target = self.forward.pop()?;
        let old = std::mem::replace(&mut self.current, target);
        self.back.push(old);
        Some(&self.current)
    }

    /// Navigate to the parent directory, if there is one.
    pub fn go_up(&mut self) -> Option<&Path> {
        let parent = self.current.parent()?.to_path_buf();
        if self.navigate(parent) {
            Some(&self.current)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_forward_round_trip() {
        let mut h = History::new(PathBuf::from("/a"));
        assert!(h.navigate(PathBuf::from("/a/b")));
        assert!(h.navigate(PathBuf::from("/a/b/c")));
        assert_eq!(h.go_back(), Some(Path::new("/a/b")));
        assert_eq!(h.go_back(), Some(Path::new("/a")));
        assert_eq!(h.go_back(), None);
        assert_eq!(h.go_forward(), Some(Path::new("/a/b")));
    }

    #[test]
    fn navigating_discards_forward_history() {
        let mut h = History::new(PathBuf::from("/a"));
        h.navigate(PathBuf::from("/b"));
        h.go_back();
        assert!(h.can_forward());
        h.navigate(PathBuf::from("/c"));
        assert!(!h.can_forward());
    }

    #[test]
    fn same_target_is_a_no_op() {
        let mut h = History::new(PathBuf::from("/a"));
        assert!(!h.navigate(PathBuf::from("/a")));
        assert!(!h.can_back());
    }

    #[test]
    fn up_moves_to_parent() {
        let mut h = History::new(PathBuf::from("/a/b"));
        assert_eq!(h.go_up(), Some(Path::new("/a")));
        assert_eq!(h.go_up(), Some(Path::new("/")));
        assert_eq!(h.go_up(), None);
    }
}
