//! A saved stream for card effects, independent of initial hands and round order.
use crate::RuleError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardRandomStream {
    state: u64,
}

impl CardRandomStream {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed ^ 0x3d59_c271_84af_06eb,
        }
    }

    /// Draw ordered, distinct indices without materializing the entire pool.
    /// Callers commit a successful draw at card-random-draw Body and close Undo.
    pub fn draw_indices(&mut self, population: u32, count: u8) -> Result<Vec<u32>, RuleError> {
        if count == 0 || u32::from(count) > population {
            return Err(RuleError::InvalidDecision(
                "invalid card draw population or count".into(),
            ));
        }
        let mut swaps = BTreeMap::new();
        let mut drawn = Vec::with_capacity(usize::from(count));
        for offset in 0..u32::from(count) {
            let remaining = population - offset;
            let index = self.below(remaining);
            let chosen = swaps.get(&index).copied().unwrap_or(index);
            let last = remaining - 1;
            let replacement = swaps.remove(&last).unwrap_or(last);
            if index != last {
                swaps.insert(index, replacement);
            }
            drawn.push(chosen);
        }
        Ok(drawn)
    }

    fn below(&mut self, bound: u32) -> u32 {
        let bound = u64::from(bound);
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let value = self.next_u64();
            if value >= threshold {
                return (value % bound) as u32;
            }
        }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.state;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitmix_reference_vector_and_distinct_index_sampling() {
        let mut stream = CardRandomStream::new(0x3d59_c271_84af_06eb);
        assert_eq!(stream.next_u64(), 0xe220_a839_7b1d_cdaf);
        assert_eq!(stream.next_u64(), 0x6e78_9e6a_a1b9_65f4);
        assert_eq!(stream.next_u64(), 0x06c4_5d18_8009_454f);
        assert_eq!(
            CardRandomStream::new(0x3d59_c271_84af_06eb)
                .draw_indices(3, 3)
                .unwrap(),
            vec![1, 0, 2]
        );
        for (population, count) in [(1, 1), (2, 2), (9, 7), (43, 7), (u32::MAX, u8::MAX)] {
            let indices = stream.draw_indices(population, count).unwrap();
            assert_eq!(indices.len(), usize::from(count));
            assert!(indices.iter().all(|&index| index < population));
            assert_eq!(
                indices
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len(),
                indices.len()
            );
        }
    }

    #[test]
    fn bounded_draw_rejects_the_biased_zero_before_returning_an_index() {
        let increment = 0x9e37_79b9_7f4a_7c15_u64;
        let mut stream = CardRandomStream {
            state: increment.wrapping_neg(),
        };
        assert_eq!(stream.below(u32::MAX), 1564374505);
        assert_eq!(stream.state, increment);
    }

    #[test]
    fn failed_draw_is_unchanged_and_saved_sequence_continues() {
        let mut stream = CardRandomStream::new(73);
        for (population, count) in [(0, 1), (8, 0), (1, 2)] {
            let before = stream;
            assert!(stream.draw_indices(population, count).is_err());
            assert_eq!(stream, before);
        }
        stream.draw_indices(43, 7).unwrap();
        let mut saved: CardRandomStream =
            serde_json::from_value(serde_json::to_value(stream).unwrap()).unwrap();
        assert_eq!(
            stream.draw_indices(9, 2).unwrap(),
            saved.draw_indices(9, 2).unwrap()
        );
        assert_eq!(stream, saved);
    }

    #[test]
    fn random_body_warning_is_at_the_information_boundary() {
        let mut game = crate::Game::with_decks(73, 0, vec![crate::cards::Deck::K]).unwrap();
        let same_seed = crate::Game::with_decks(73, 0, vec![crate::cards::Deck::E]).unwrap();
        assert_eq!(game.state.card_random, same_seed.state.card_random);
        assert_eq!(game.round_order, same_seed.round_order);
        let operation = game.operation("card-random-draw", None).unwrap();
        let mut steps = std::collections::VecDeque::new();
        crate::Game::queue_operation(
            &mut steps,
            crate::Phase::Work,
            1,
            &operation,
            Some(0),
            crate::rounds::LifecycleEffect::None,
        );
        game.state.lifecycle = steps;
        assert!(game.undo_barrier_warning().is_none());
        game.state.lifecycle.pop_front();
        assert!(
            game.undo_barrier_warning()
                .unwrap()
                .contains("draws randomly")
        );
        game.state.lifecycle.pop_front();
        assert!(game.undo_barrier_warning().is_none());
    }

    #[test]
    fn game_stream_is_private_saved_and_checked_by_reconstruction() {
        let game = crate::Game::with_decks(73, 0, vec![crate::cards::Deck::K]).unwrap();
        let saved: crate::Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        saved.validate().unwrap();
        assert_eq!(saved, game);
        let mut missing = serde_json::to_value(&saved).unwrap();
        missing["state"]
            .as_object_mut()
            .unwrap()
            .remove("card_random");
        assert!(serde_json::from_value::<crate::Game>(missing).is_err());
        for viewer in 0..crate::PLAYER_COUNT {
            assert!(
                !serde_json::to_value(game.observe(viewer).unwrap())
                    .unwrap()
                    .as_object()
                    .unwrap()
                    .contains_key("card_random")
            );
        }
        let mut value = serde_json::to_value(&saved).unwrap();
        let mut stream: CardRandomStream =
            serde_json::from_value(value["state"]["card_random"].clone())
                .expect("game saves its card-effect stream");
        stream.draw_indices(9, 2).unwrap();
        value["state"]["card_random"] = serde_json::to_value(stream).unwrap();
        let changed: crate::Game = serde_json::from_value(value).unwrap();
        assert!(changed.validate().is_err());
    }
}
