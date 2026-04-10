use crate::types::Track;
use rand::seq::SliceRandom;
use rand::Rng;

pub struct PlaybackQueue {
    tracks: Vec<Track>,
    order: Vec<usize>,
    position: usize,
    shuffled: bool,
}

impl PlaybackQueue {
    pub fn new(tracks: Vec<Track>) -> Self {
        let order = (0..tracks.len()).collect();
        Self { tracks, order, position: 0, shuffled: false }
    }

    pub fn shuffle(&mut self) {
        let mut rng = rand::rng();
        self.order.shuffle(&mut rng);
        self.position = 0;
        self.shuffled = true;
    }

    pub fn set_position(&mut self, pos: usize) {
        self.position = pos.min(self.order.len().saturating_sub(1));
    }

    pub fn set_random_position(&mut self) {
        if !self.tracks.is_empty() {
            let pos = rand::rng().random_range(0..self.tracks.len());
            self.set_position(pos);
        }
    }

    pub fn current(&self) -> Option<&Track> {
        let &idx = self.order.get(self.position)?;
        self.tracks.get(idx)
    }

    pub fn current_index(&self) -> usize {
        self.position
    }

    #[allow(dead_code)]
    pub fn current_track_index(&self) -> Option<usize> {
        self.order.get(self.position).copied()
    }

    pub fn advance(&mut self) -> bool {
        if self.position + 1 < self.order.len() {
            self.position += 1;
            true
        } else {
            false
        }
    }

    pub fn go_back(&mut self) -> bool {
        if self.position > 0 {
            self.position -= 1;
            true
        } else {
            false
        }
    }

    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn is_shuffled(&self) -> bool {
        self.shuffled
    }

    pub fn tracks_in_order(&self) -> Vec<&Track> {
        self.order.iter().map(|&i| &self.tracks[i]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tracks(n: usize) -> Vec<Track> {
        (0..n)
            .map(|i| Track {
                name: format!("Track {i}"),
                artists: format!("Artist {i}"),
                album: format!("Album {i}"),
                duration_ms: 200_000,
            })
            .collect()
    }

    #[test]
    fn new_queue_starts_at_zero() {
        let q = PlaybackQueue::new(sample_tracks(5));
        assert_eq!(q.current_index(), 0);
        assert_eq!(q.current().unwrap().name, "Track 0");
        assert!(!q.is_shuffled());
    }

    #[test]
    fn advance_moves_forward() {
        let mut q = PlaybackQueue::new(sample_tracks(3));
        assert!(q.advance());
        assert_eq!(q.current_index(), 1);
        assert!(q.advance());
        assert_eq!(q.current_index(), 2);
        assert!(!q.advance()); // past end
    }

    #[test]
    fn go_back_moves_backward() {
        let mut q = PlaybackQueue::new(sample_tracks(3));
        q.advance();
        q.advance();
        assert!(q.go_back());
        assert_eq!(q.current_index(), 1);
        assert!(q.go_back());
        assert_eq!(q.current_index(), 0);
        assert!(!q.go_back()); // at start
    }

    #[test]
    fn shuffle_changes_order() {
        let tracks = sample_tracks(20);
        let mut q = PlaybackQueue::new(tracks);
        let original: Vec<usize> = q.order.clone();
        q.shuffle();
        assert!(q.is_shuffled());
        assert_ne!(q.order, original);
        let mut sorted = q.order.clone();
        sorted.sort();
        assert_eq!(sorted, original);
    }

    #[test]
    fn set_position_works() {
        let mut q = PlaybackQueue::new(sample_tracks(5));
        q.set_position(3);
        assert_eq!(q.current_index(), 3);
        assert_eq!(q.current().unwrap().name, "Track 3");
    }

    #[test]
    fn current_track_follows_order() {
        let mut q = PlaybackQueue::new(sample_tracks(5));
        q.order = vec![4, 3, 2, 1, 0];
        q.shuffled = true;
        assert_eq!(q.current().unwrap().name, "Track 4");
        q.advance();
        assert_eq!(q.current().unwrap().name, "Track 3");
    }

    #[test]
    fn len_returns_track_count() {
        let q = PlaybackQueue::new(sample_tracks(7));
        assert_eq!(q.len(), 7);
    }

    #[test]
    fn tracks_returns_ordered_view() {
        let mut q = PlaybackQueue::new(sample_tracks(3));
        q.order = vec![2, 0, 1];
        let ordered = q.tracks_in_order();
        assert_eq!(ordered[0].name, "Track 2");
        assert_eq!(ordered[1].name, "Track 0");
        assert_eq!(ordered[2].name, "Track 1");
    }

    #[test]
    fn empty_queue() {
        let q = PlaybackQueue::new(vec![]);
        assert_eq!(q.len(), 0);
        assert!(q.current().is_none());
    }
}
