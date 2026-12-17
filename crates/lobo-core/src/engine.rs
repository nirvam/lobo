use std::fmt;

use rand::Rng;
use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};

use crate::card::{Card, Deck, Difficulty, generate_random_seed, rng_for_step};
use crate::rules::{CaptureMove, DrawTarget, MoveError, MoveKind, has_legal_moves, infer_move};

pub const DEFAULT_TARGET_SCORE: u32 = 100;
pub const INITIAL_HAND_SIZE: usize = 4;
pub const ROUNDS_PER_SHUFFLE: u32 = 3;
pub const MIN_CARDS_FOR_ROUND: usize = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameConfig {
    pub difficulty: Difficulty,
    pub target_score: u32,
    pub seed: u64,
}

impl GameConfig {
    pub const fn new(difficulty: Difficulty, target_score: u32, seed: u64) -> Self {
        let clamped_target = if target_score == 0 {
            DEFAULT_TARGET_SCORE
        } else {
            target_score
        };
        Self {
            difficulty,
            target_score: clamped_target,
            seed,
        }
    }

    pub fn random_default(rng: &mut impl Rng) -> Self {
        Self::new(
            Difficulty::Hard,
            DEFAULT_TARGET_SCORE,
            generate_random_seed(rng),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoundStatus {
    InProgress,
    PlayerWon { points: u32 },
    WolfWon { points: u32, forced_fold: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchStatus {
    InProgress,
    PlayerWon,
    WolfWon,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundSummary {
    pub round_number: u32,
    pub player_delta: u32,
    pub wolf_delta: u32,
    pub forced_fold: bool,
    pub player_total: u32,
    pub wolf_total: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionLogEntry {
    pub step: u32,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    Move(MoveError),
    RoundNotInProgress,
    RoundStillInProgress,
    MatchAlreadyFinished,
    NothingToUndo,
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Move(err) => write!(f, "{err}"),
            Self::RoundNotInProgress => write!(f, "round is already finished"),
            Self::RoundStillInProgress => write!(f, "round is still in progress"),
            Self::MatchAlreadyFinished => write!(f, "match has already finished"),
            Self::NothingToUndo => write!(f, "nothing to undo in this round"),
        }
    }
}

impl std::error::Error for EngineError {}

impl From<MoveError> for EngineError {
    fn from(value: MoveError) -> Self {
        Self::Move(value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RoundSnapshot {
    deck: Deck,
    player_hand: Vec<Card>,
    wolf_hand: Vec<Card>,
    action_log_len: usize,
    rng_step: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchState {
    config: GameConfig,
    rng_step: u64,
    deck: Deck,
    player_hand: Vec<Card>,
    wolf_hand: Vec<Card>,
    player_score: u32,
    wolf_score: u32,
    round_number: u32,
    round_status: RoundStatus,
    match_status: MatchStatus,
    round_history: Vec<RoundSummary>,
    action_log: Vec<ActionLogEntry>,
    undo_stack: Vec<RoundSnapshot>,
    used_undo: bool,
    used_counter: bool,
}

fn format_cards(cards: &[Card], sep: &str) -> String {
    cards
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(sep)
}

fn remove_sorted_indices(hand: &mut Vec<Card>, sorted_indices: &[usize]) -> Vec<Card> {
    let mut removed = Vec::with_capacity(sorted_indices.len());
    for &idx in sorted_indices.iter().rev() {
        removed.push(hand.remove(idx));
    }
    removed.reverse();
    removed
}

impl MatchState {
    pub fn new_with_config(config: GameConfig) -> Self {
        let mut init_rng = rng_for_step(config.seed, 0);
        let deck = Deck::new_shuffled(config.difficulty, &mut init_rng);
        let mut state = Self {
            config,
            rng_step: 1,
            deck,
            player_hand: Vec::with_capacity(INITIAL_HAND_SIZE),
            wolf_hand: Vec::with_capacity(INITIAL_HAND_SIZE * 2),
            player_score: 0,
            wolf_score: 0,
            round_number: 1,
            round_status: RoundStatus::InProgress,
            match_status: MatchStatus::InProgress,
            round_history: Vec::new(),
            action_log: Vec::new(),
            undo_stack: Vec::new(),
            used_undo: false,
            used_counter: false,
        };
        state.deal_current_round();
        state
    }

    pub fn new_random(rng: &mut impl Rng) -> Self {
        Self::new_with_config(GameConfig::random_default(rng))
    }

    pub fn from_custom_round(
        player_hand: Vec<Card>,
        wolf_hand: Vec<Card>,
        deck: Deck,
        config: GameConfig,
    ) -> Self {
        let mut state = Self {
            config,
            rng_step: 1,
            deck,
            player_hand,
            wolf_hand,
            player_score: 0,
            wolf_score: 0,
            round_number: 1,
            round_status: RoundStatus::InProgress,
            match_status: MatchStatus::InProgress,
            round_history: Vec::new(),
            action_log: Vec::new(),
            undo_stack: Vec::new(),
            used_undo: false,
            used_counter: false,
        };
        state.evaluate_round_end_after_state_change();
        state
    }

    fn next_rng(&mut self) -> StdRng {
        let rng = rng_for_step(self.config.seed, self.rng_step);
        self.rng_step = self.rng_step.wrapping_add(1);
        rng
    }

    fn deal_current_round(&mut self) {
        self.player_hand.clear();
        self.wolf_hand.clear();
        self.action_log.clear();
        self.undo_stack.clear();
        self.round_status = RoundStatus::InProgress;

        let mut rng = self.next_rng();
        self.deck.mark_round_dealt();
        for _ in 0..INITIAL_HAND_SIZE {
            if let (Some(card), _) = self.deck.draw_one(&mut rng) {
                self.wolf_hand.push(card);
            }
        }
        for _ in 0..INITIAL_HAND_SIZE {
            if let (Some(card), _) = self.deck.draw_one(&mut rng) {
                self.player_hand.push(card);
            }
        }

        self.evaluate_round_end_after_state_change();
    }

    fn push_log(&mut self, summary: String) {
        let step = u32::try_from(self.action_log.len() + 1).unwrap_or(u32::MAX);
        self.action_log.push(ActionLogEntry { step, summary });
    }

    fn finalize_player_win(&mut self) {
        let points = self.player_hand_sum();
        self.player_score += points;
        self.round_status = RoundStatus::PlayerWon { points };
        self.undo_stack.clear();
        self.round_history.push(RoundSummary {
            round_number: self.round_number,
            player_delta: points,
            wolf_delta: 0,
            forced_fold: false,
            player_total: self.player_score,
            wolf_total: self.wolf_score,
        });
        if self.player_score >= self.config.target_score {
            self.match_status = MatchStatus::PlayerWon;
        }
        self.push_log(format!(
            "WIN      player +{points} (total {})",
            self.player_score
        ));
    }

    fn finalize_wolf_win(&mut self, forced_fold: bool) {
        let points = self.wolf_hand_sum();
        self.wolf_score += points;
        self.round_status = RoundStatus::WolfWon {
            points,
            forced_fold,
        };
        self.undo_stack.clear();
        self.round_history.push(RoundSummary {
            round_number: self.round_number,
            player_delta: 0,
            wolf_delta: points,
            forced_fold,
            player_total: self.player_score,
            wolf_total: self.wolf_score,
        });
        if self.wolf_score >= self.config.target_score {
            self.match_status = MatchStatus::WolfWon;
        }
        let reason = if forced_fold { "NO-MOVE" } else { "FOLD" };
        self.push_log(format!(
            "{reason:<8} wolf +{points} (total {})",
            self.wolf_score
        ));
    }

    fn evaluate_round_end_after_state_change(&mut self) {
        if self.wolf_hand.is_empty() {
            self.finalize_player_win();
        } else if !has_legal_moves(&self.player_hand, &self.wolf_hand) {
            self.finalize_wolf_win(true);
        }
    }

    pub fn play_capture(
        &mut self,
        player_indices: &[usize],
        wolf_indices: &[usize],
    ) -> Result<CaptureMove, EngineError> {
        if self.round_status != RoundStatus::InProgress {
            return Err(EngineError::RoundNotInProgress);
        }

        let mv = infer_move(
            &self.player_hand,
            &self.wolf_hand,
            player_indices,
            wolf_indices,
        )?;

        self.undo_stack.push(RoundSnapshot {
            deck: self.deck.clone(),
            player_hand: self.player_hand.clone(),
            wolf_hand: self.wolf_hand.clone(),
            action_log_len: self.action_log.len(),
            rng_step: self.rng_step,
        });

        let played_player = remove_sorted_indices(&mut self.player_hand, &mv.player_indices);
        let captured_wolf = remove_sorted_indices(&mut self.wolf_hand, &mv.wolf_indices);

        self.deck.discard(played_player.iter().copied());
        self.deck.discard(captured_wolf.iter().copied());

        let mut rng = self.next_rng();
        let mut drawn_cards = Vec::with_capacity(mv.kind.draw_count());
        let mut did_reshuffle = false;
        for _ in 0..mv.kind.draw_count() {
            let (card, reshuffled) = self.deck.draw_one(&mut rng);
            did_reshuffle |= reshuffled;
            if let Some(c) = card {
                drawn_cards.push(c);
                match mv.kind.draw_target() {
                    DrawTarget::Player => self.player_hand.push(c),
                    DrawTarget::Wolf => self.wolf_hand.push(c),
                }
            }
        }

        let op = match mv.kind {
            MoveKind::Perfect { .. } | MoveKind::Sum { .. } | MoveKind::Split { .. } => "=",
            MoveKind::Over { .. } => ">",
        };
        let target_tag = match mv.kind.draw_target() {
            DrawTarget::Player => "+p",
            DrawTarget::Wolf => "+w",
        };
        let drawn_str = if drawn_cards.is_empty() {
            "none".to_string()
        } else {
            format_cards(&drawn_cards, ",")
        };
        let reshuffle_note = if did_reshuffle { " [reshuffled]" } else { "" };

        self.push_log(format!(
            "{:<8} p[{}] {op} w[{}] -> {target_tag}[{drawn_str}]{reshuffle_note}",
            mv.kind.label(),
            format_cards(&played_player, "+"),
            format_cards(&captured_wolf, "+"),
        ));

        self.evaluate_round_end_after_state_change();
        Ok(mv)
    }

    pub fn fold(&mut self) -> Result<u32, EngineError> {
        if self.round_status != RoundStatus::InProgress {
            return Err(EngineError::RoundNotInProgress);
        }
        let points = self.wolf_hand_sum();
        self.finalize_wolf_win(false);
        Ok(points)
    }

    pub fn undo(&mut self) -> Result<(), EngineError> {
        if self.round_status != RoundStatus::InProgress {
            return Err(EngineError::RoundNotInProgress);
        }
        let snapshot = self.undo_stack.pop().ok_or(EngineError::NothingToUndo)?;
        self.deck = snapshot.deck;
        self.player_hand = snapshot.player_hand;
        self.wolf_hand = snapshot.wolf_hand;
        self.action_log.truncate(snapshot.action_log_len);
        self.rng_step = snapshot.rng_step;
        self.used_undo = true;
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        self.round_status == RoundStatus::InProgress && !self.undo_stack.is_empty()
    }

    pub fn start_next_round(&mut self) -> Result<bool, EngineError> {
        if self.match_status != MatchStatus::InProgress {
            return Err(EngineError::MatchAlreadyFinished);
        }
        if self.round_status == RoundStatus::InProgress {
            return Err(EngineError::RoundStillInProgress);
        }

        self.deck.discard(self.player_hand.drain(..));
        self.deck.discard(self.wolf_hand.drain(..));

        let needs_full_shuffle = self.deck.rounds_since_shuffle() >= ROUNDS_PER_SHUFFLE
            || self.deck.draw_len() < MIN_CARDS_FOR_ROUND;

        if needs_full_shuffle {
            let mut rng = self.next_rng();
            self.deck.full_reset_and_shuffle(&mut rng);
        }

        self.round_number += 1;
        self.deal_current_round();
        Ok(needs_full_shuffle)
    }

    pub const fn mark_counter_used(&mut self) {
        self.used_counter = true;
    }

    pub const fn config(&self) -> GameConfig {
        self.config
    }

    pub const fn difficulty(&self) -> Difficulty {
        self.config.difficulty
    }

    pub const fn target_score(&self) -> u32 {
        self.config.target_score
    }

    pub const fn seed(&self) -> u64 {
        self.config.seed
    }

    pub fn player_hand(&self) -> &[Card] {
        &self.player_hand
    }

    pub fn wolf_hand(&self) -> &[Card] {
        &self.wolf_hand
    }

    pub const fn deck(&self) -> &Deck {
        &self.deck
    }

    pub const fn player_score(&self) -> u32 {
        self.player_score
    }

    pub const fn wolf_score(&self) -> u32 {
        self.wolf_score
    }

    pub const fn round_number(&self) -> u32 {
        self.round_number
    }

    pub const fn round_status(&self) -> RoundStatus {
        self.round_status
    }

    pub const fn match_status(&self) -> MatchStatus {
        self.match_status
    }

    pub fn round_history(&self) -> &[RoundSummary] {
        &self.round_history
    }

    pub fn action_log(&self) -> &[ActionLogEntry] {
        &self.action_log
    }

    pub const fn used_undo(&self) -> bool {
        self.used_undo
    }

    pub const fn used_counter(&self) -> bool {
        self.used_counter
    }

    pub fn player_hand_sum(&self) -> u32 {
        self.player_hand.iter().map(|c| u32::from(c.value())).sum()
    }

    pub fn wolf_hand_sum(&self) -> u32 {
        self.wolf_hand.iter().map(|c| u32::from(c.value())).sum()
    }

    pub fn legal_move_count(&self) -> usize {
        if self.round_status != RoundStatus::InProgress {
            return 0;
        }
        crate::rules::list_legal_moves(&self.player_hand, &self.wolf_hand).len()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::card::{Rank, Suit};
    use crate::rules::list_legal_moves;

    fn hand(vals: &[u8]) -> Vec<Card> {
        let suits = Suit::all();
        vals.iter()
            .enumerate()
            .map(|(i, &v)| Card::new(Rank::new(v).unwrap(), suits[i % suits.len()]))
            .collect()
    }

    fn default_cfg() -> GameConfig {
        GameConfig::new(Difficulty::Hard, DEFAULT_TARGET_SCORE, 42)
    }

    fn assert_card_conservation(state: &MatchState) {
        let expected_size = state.difficulty().deck_size();
        let all_cards: Vec<Card> = state
            .player_hand()
            .iter()
            .chain(state.wolf_hand().iter())
            .chain(state.deck().draw_pile().iter())
            .chain(state.deck().discard_pile().iter())
            .copied()
            .collect();
        assert_eq!(all_cards.len(), expected_size, "total cards conserved");
        let unique: HashSet<Card> = all_cards.into_iter().collect();
        assert_eq!(unique.len(), expected_size, "every suit-rank card unique");
    }

    #[test]
    fn same_seed_produces_identical_initial_hands_and_deck() {
        let cfg = GameConfig::new(Difficulty::Normal, 80, 123_456_789);
        let a = MatchState::new_with_config(cfg);
        let b = MatchState::new_with_config(cfg);

        assert_eq!(a.player_hand(), b.player_hand());
        assert_eq!(a.wolf_hand(), b.wolf_hand());
        assert_eq!(a.deck().draw_pile(), b.deck().draw_pile());
        assert_eq!(a.deck().draw_len(), 45 - 8);
        assert_card_conservation(&a);
    }

    #[test]
    fn easy_normal_hard_difficulties_respect_deck_size_and_max_rank() {
        for diff in Difficulty::all() {
            let cfg = GameConfig::new(diff, 100, 777);
            let state = MatchState::new_with_config(cfg);
            assert_eq!(state.deck().draw_len(), diff.deck_size() - 8);
            assert_card_conservation(&state);
        }
    }

    #[test]
    fn perfect_final_capture_draws_before_scoring() {
        let deck = Deck::from_piles(Difficulty::Hard, hand(&[7, 4]), vec![], 1);
        let mut state =
            MatchState::from_custom_round(hand(&[9, 1, 2]), hand(&[9]), deck, default_cfg());

        state.play_capture(&[0], &[0]).unwrap();

        assert_eq!(state.wolf_hand(), []);
        assert_eq!(state.player_hand_sum(), 7);
        assert_eq!(state.round_status(), RoundStatus::PlayerWon { points: 7 });
        assert_eq!(state.player_score(), 7);
    }

    #[test]
    fn split_and_over_resolve_consequence_before_checking_victory() {
        let deck = Deck::from_piles(Difficulty::Hard, hand(&[2, 5]), vec![], 1);
        let mut state =
            MatchState::from_custom_round(hand(&[9, 5]), hand(&[6, 3]), deck, default_cfg());
        state.play_capture(&[0], &[0, 1]).unwrap();
        assert_eq!(state.wolf_hand().len(), 1);
        assert_eq!(state.round_status(), RoundStatus::InProgress);

        let deck2 = Deck::from_piles(Difficulty::Hard, hand(&[1, 2, 8]), vec![], 1);
        let mut state2 =
            MatchState::from_custom_round(hand(&[6, 9]), hand(&[4]), deck2, default_cfg());
        state2.play_capture(&[0], &[0]).unwrap();
        assert_eq!(state2.wolf_hand().len(), 2);
        assert_eq!(state2.round_status(), RoundStatus::InProgress);
    }

    #[test]
    fn over_on_both_last_cards_deals_diff_to_wolf_then_forces_fold_on_drawn_cards() {
        // Player [9] over Wolf [5] (diff = 4): both played cards clear, Wolf draws 4 cards
        // [2, 3, 4, 1] (top popped in reverse order), Player has 0 cards -> Wolf scores 10.
        let deck = Deck::from_piles(Difficulty::Hard, hand(&[7, 1, 4, 3, 2]), vec![], 1);
        let mut state = MatchState::from_custom_round(hand(&[9]), hand(&[5]), deck, default_cfg());

        state.play_capture(&[0], &[0]).unwrap();

        assert_eq!(state.player_hand(), []);
        assert_eq!(state.wolf_hand().len(), 4);
        assert_eq!(state.wolf_hand_sum(), 10);
        assert_eq!(
            state.round_status(),
            RoundStatus::WolfWon {
                points: 10,
                forced_fold: true,
            }
        );
        assert_eq!(state.wolf_score(), 10);
        assert_eq!(state.player_score(), 0);
    }

    #[test]
    fn both_hands_emptied_via_perfect_or_sum_awards_drawn_card_to_player_not_next_round() {
        // Round 2 scenario: Player [6] vs Wolf [6] -> Perfect clears both, draws top card [4]
        // to Player -> Player wins Round 2 with +4 (never Wolf, never Round 3's hand).
        let deck = Deck::from_piles(
            Difficulty::Hard,
            hand(&[10, 9, 8, 7, 6, 5, 3, 2, 1, 4]),
            vec![],
            1,
        );
        let mut state = MatchState::from_custom_round(hand(&[6]), hand(&[6]), deck, default_cfg());
        state.round_number = 2;

        state.play_capture(&[0], &[0]).unwrap();

        assert_eq!(state.wolf_hand(), []);
        assert_eq!(state.player_hand().len(), 1);
        assert_eq!(state.player_hand()[0].value(), 4);
        assert_eq!(state.round_status(), RoundStatus::PlayerWon { points: 4 });
        assert_eq!(state.player_score(), 4);
        assert_eq!(state.wolf_score(), 0);
        assert_eq!(state.round_history().last().unwrap().round_number, 2);
        assert_eq!(state.round_history().last().unwrap().player_delta, 4);
        assert_eq!(state.round_history().last().unwrap().wolf_delta, 0);

        // Advancing to Round 3 does not alter Round 2's recorded score.
        state.start_next_round().unwrap();
        assert_eq!(state.round_number(), 3);
        assert_eq!(state.round_history()[0].player_delta, 4);
        assert_eq!(state.round_history()[0].wolf_delta, 0);
    }

    #[test]
    fn both_hands_emptied_via_sum_awards_drawn_card_to_player() {
        let deck = Deck::from_piles(Difficulty::Hard, hand(&[2, 7]), vec![], 1);
        let mut state =
            MatchState::from_custom_round(hand(&[2, 4]), hand(&[6]), deck, default_cfg());

        state.play_capture(&[0, 1], &[0]).unwrap();

        assert_eq!(state.wolf_hand(), []);
        assert_eq!(state.player_hand().len(), 1);
        assert_eq!(state.player_hand()[0].value(), 7);
        assert_eq!(state.round_status(), RoundStatus::PlayerWon { points: 7 });
        assert_eq!(state.player_score(), 7);
        assert_eq!(state.wolf_score(), 0);
    }

    #[test]
    fn custom_target_score_controls_match_end() {
        let cfg = GameConfig::new(Difficulty::Easy, 15, 99);
        let deck = Deck::from_piles(Difficulty::Easy, hand(&[8, 8]), vec![], 1);
        let mut state = MatchState::from_custom_round(hand(&[7, 8]), hand(&[7]), deck, cfg);

        // Player plays 7=7, draws 8 -> hand [8, 8] -> +16 >= 15 -> match won!
        state.play_capture(&[0], &[0]).unwrap();
        assert_eq!(state.player_score(), 16);
        assert_eq!(state.match_status(), MatchStatus::PlayerWon);
        assert_eq!(
            state.start_next_round(),
            Err(EngineError::MatchAlreadyFinished)
        );
    }

    #[test]
    fn carryover_shuffles_after_3_rounds_or_below_9_cards() {
        let mut state = MatchState::new_with_config(GameConfig::new(Difficulty::Easy, 500, 42));
        assert_eq!(state.deck().draw_len(), 32);

        for expected_round_since in [2u32, 3] {
            if state.round_status() == RoundStatus::InProgress {
                state.fold().unwrap();
            }
            let shuffled = state.start_next_round().unwrap();
            assert!(!shuffled);
            assert_eq!(state.deck().rounds_since_shuffle(), expected_round_since);
            assert_card_conservation(&state);
        }

        if state.round_status() == RoundStatus::InProgress {
            state.fold().unwrap();
        }
        let shuffled_r4 = state.start_next_round().unwrap();
        assert!(shuffled_r4);
        assert_eq!(state.deck().rounds_since_shuffle(), 1);
        assert_eq!(state.deck().draw_len(), 32);
        assert_card_conservation(&state);
    }

    #[test]
    fn undo_and_quicksave_serde_roundtrip_preserve_exact_state() {
        let deck = Deck::from_piles(Difficulty::Hard, hand(&[1, 2, 3, 4]), vec![], 1);
        let mut state =
            MatchState::from_custom_round(hand(&[9, 5, 2]), hand(&[9, 6]), deck, default_cfg());

        let before = state.clone();
        state.play_capture(&[0], &[0]).unwrap();
        assert!(state.can_undo());

        // Quick-save serialize -> deserialize preserves undo stack and exact state!
        let json = serde_json::to_string(&state).unwrap();
        let mut restored: MatchState = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, state);
        assert!(restored.can_undo());

        restored.undo().unwrap();
        assert_eq!(restored.player_hand(), before.player_hand());
        assert_eq!(restored.wolf_hand(), before.wolf_hand());
        assert_eq!(restored.deck(), before.deck());
        assert!(restored.used_undo());
    }

    #[test]
    fn simulated_matches_across_all_difficulties_preserve_invariants() {
        for (i, diff) in Difficulty::all().into_iter().enumerate() {
            let mut state = MatchState::new_with_config(GameConfig::new(diff, 60, 1000 + i as u64));
            let mut guard = 0usize;
            while state.match_status() == MatchStatus::InProgress {
                guard += 1;
                assert!(guard < 500);
                assert_card_conservation(&state);
                assert!(state.player_hand().len() <= 4);

                if state.round_status() == RoundStatus::InProgress {
                    let moves = list_legal_moves(state.player_hand(), state.wolf_hand());
                    if let Some(mv) = moves.first() {
                        state
                            .play_capture(&mv.player_indices, &mv.wolf_indices)
                            .unwrap();
                    } else {
                        state.fold().unwrap();
                    }
                } else {
                    state.start_next_round().unwrap();
                }
            }
            assert_card_conservation(&state);
        }
    }
}
