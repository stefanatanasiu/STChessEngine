use stchess_core::Move;
use std::mem::size_of;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bound {
    Exact,
    Lower,
    Upper,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct TranspositionEntry {
    pub key: u64,
    pub depth: u8,
    pub score: i32,
    pub bound: Bound,
    pub best_move: Option<Move>,
    pub generation: u8,
}

#[derive(Debug, Clone)]
pub(crate) struct TranspositionTable {
    entries: Vec<Option<TranspositionEntry>>,
    generation: u8,
}

impl TranspositionTable {
    pub(crate) fn with_size_mb(size_mb: usize) -> Self {
        let bytes = size_mb.max(1) * 1024 * 1024;
        let entry_size = size_of::<Option<TranspositionEntry>>().max(1);
        let entry_count = (bytes / entry_size).max(1);
        Self {
            entries: vec![None; entry_count],
            generation: 0,
        }
    }

    pub(crate) fn next_generation(&mut self) {
        self.generation = self.generation.wrapping_add(1).max(1);
    }

    pub(crate) fn probe(&self, key: u64) -> Option<TranspositionEntry> {
        self.entries
            .get(self.index(key))
            .and_then(|entry| *entry)
            .filter(|entry| entry.key == key)
    }

    pub(crate) fn store(
        &mut self,
        key: u64,
        depth: u8,
        score: i32,
        bound: Bound,
        best_move: Option<Move>,
    ) {
        let index = self.index(key);
        let replacement = TranspositionEntry {
            key,
            depth,
            score,
            bound,
            best_move,
            generation: self.generation,
        };

        let should_replace = match self.entries[index] {
            None => true,
            Some(existing) => {
                existing.key == key
                    || existing.generation != self.generation
                    || depth >= existing.depth
            }
        };

        if should_replace {
            self.entries[index] = Some(replacement);
        }
    }

    pub(crate) fn filled(&self) -> usize {
        self.entries.iter().filter(|entry| entry.is_some()).count()
    }

    fn index(&self, key: u64) -> usize {
        key as usize % self.entries.len()
    }
}

impl Default for TranspositionTable {
    fn default() -> Self {
        Self::with_size_mb(32)
    }
}
