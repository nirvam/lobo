use std::fmt;

use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};

pub const MIN_RANK: u8 = 1;
pub const MAX_RANK: u8 = 10;
pub const SUIT_COUNT: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardError {
    InvalidRank(u8),
}

impl fmt::Display for CardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRank(v) => {
                write!(f, "invalid rank {v}: must be in {MIN_RANK}..={MAX_RANK}")
            }
        }
    }
}

impl std::error::Error for CardError {}

/// Difficulty determines the maximum card rank included in the 5-suit Postas deck.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Difficulty {
    Easy,
    Normal,
    #[default]
    Hard,
}

impl Difficulty {
    pub const fn max_rank(self) -> u8 {
        match self {
            Self::Easy => 8,
            Self::Normal => 9,
            Self::Hard => 10,
        }
    }

    pub const fn deck_size(self) -> usize {
        (self.max_rank() as usize) * SUIT_COUNT
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Easy => "easy",
            Self::Normal => "normal",
            Self::Hard => "hard",
        }
    }

    pub const fn range_label(self) -> &'static str {
        match self {
            Self::Easy => "A-8",
            Self::Normal => "A-9",
            Self::Hard => "A-10",
        }
    }

    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Easy => Self::Normal,
            Self::Normal => Self::Hard,
            Self::Hard => Self::Easy,
        }
    }

    #[must_use]
    pub const fn prev(self) -> Self {
        match self {
            Self::Easy => Self::Hard,
            Self::Normal => Self::Easy,
            Self::Hard => Self::Normal,
        }
    }

    pub const fn all() -> [Self; 3] {
        [Self::Easy, Self::Normal, Self::Hard]
    }
}

impl fmt::Display for Difficulty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}({})", self.label(), self.range_label())
    }
}

/// Five cosmetic Postas ASCII suits (`@`, `#`, `$`, `%`, `&`). Suits have no gameplay effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Suit {
    At,
    Hash,
    Dollar,
    Percent,
    Ampersand,
}

impl Suit {
    pub const fn all() -> [Self; SUIT_COUNT] {
        [
            Self::At,
            Self::Hash,
            Self::Dollar,
            Self::Percent,
            Self::Ampersand,
        ]
    }

    pub const fn symbol(self) -> char {
        match self {
            Self::At => '@',
            Self::Hash => '#',
            Self::Dollar => '$',
            Self::Percent => '%',
            Self::Ampersand => '&',
        }
    }
}

impl fmt::Display for Suit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.symbol())
    }
}

/// A Postas deck card rank (`1..=10`), displayed as `A` for 1 and `2..=10` otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Rank(u8);

impl Rank {
    pub const fn new(value: u8) -> Result<Self, CardError> {
        if value >= MIN_RANK && value <= MAX_RANK {
            Ok(Self(value))
        } else {
            Err(CardError::InvalidRank(value))
        }
    }

    pub const fn value(self) -> u8 {
        self.0
    }

    pub const fn index(self) -> usize {
        (self.0 - 1) as usize
    }

    pub fn for_difficulty(difficulty: Difficulty) -> Vec<Self> {
        (MIN_RANK..=difficulty.max_rank()).map(Self).collect()
    }
}

impl fmt::Display for Rank {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 == 1 {
            write!(f, "A")
        } else {
            write!(f, "{}", self.0)
        }
    }
}

/// A Postas card carrying a gameplay `Rank` (`1..=10`) and a cosmetic ASCII `Suit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Card {
    pub rank: Rank,
    pub suit: Suit,
}

impl Card {
    pub const fn new(rank: Rank, suit: Suit) -> Self {
        Self { rank, suit }
    }

    pub const fn value(self) -> u8 {
        self.rank.value()
    }
}

impl fmt::Display for Card {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.suit, self.rank)
    }
}

pub fn full_postas_cards(difficulty: Difficulty) -> Vec<Card> {
    let mut cards = Vec::with_capacity(difficulty.deck_size());
    for suit in Suit::all() {
        for rank in Rank::for_difficulty(difficulty) {
            cards.push(Card::new(rank, suit));
        }
    }
    cards
}

/// Derives a deterministic `StdRng` for a `(seed, step)` pair using `SplitMix64` mixing.
pub fn rng_for_step(seed: u64, step: u64) -> StdRng {
    let mut z = seed.wrapping_add(step.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    StdRng::seed_from_u64(z)
}

/// Generates a human-friendly 9-digit random seed (`100_000_000..=999_999_999`).
pub fn generate_random_seed(rng: &mut impl Rng) -> u64 {
    let raw = rng.next_u64();
    100_000_000 + (raw % 900_000_000)
}

/// Parses a user-provided seed string into a deterministic `u64`.
///
/// - Empty/whitespace returns `None` (caller should generate a random seed).
/// - Decimal integers parse directly as `u64`.
/// - Any other text is hashed deterministically with 64-bit FNV-1a.
pub fn parse_seed_input(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(num) = trimmed.parse::<u64>() {
        return Some(num);
    }
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in trimmed.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    Some(hash)
}

/// The Postas deck with draw pile (last element is face-up top card) and discard pile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deck {
    difficulty: Difficulty,
    draw_pile: Vec<Card>,
    discard_pile: Vec<Card>,
    rounds_since_shuffle: u32,
}

impl Deck {
    pub fn new_shuffled(difficulty: Difficulty, rng: &mut impl Rng) -> Self {
        let mut draw_pile = full_postas_cards(difficulty);
        draw_pile.shuffle(rng);
        Self {
            difficulty,
            draw_pile,
            discard_pile: Vec::with_capacity(difficulty.deck_size()),
            rounds_since_shuffle: 0,
        }
    }

    pub const fn from_piles(
        difficulty: Difficulty,
        draw_pile: Vec<Card>,
        discard_pile: Vec<Card>,
        rounds_since_shuffle: u32,
    ) -> Self {
        Self {
            difficulty,
            draw_pile,
            discard_pile,
            rounds_since_shuffle,
        }
    }

    pub const fn difficulty(&self) -> Difficulty {
        self.difficulty
    }

    pub fn top_card(&self) -> Option<Card> {
        self.draw_pile.last().copied()
    }

    pub fn draw_len(&self) -> usize {
        self.draw_pile.len()
    }

    pub fn discard_len(&self) -> usize {
        self.discard_pile.len()
    }

    pub fn discard_pile(&self) -> &[Card] {
        &self.discard_pile
    }

    pub fn draw_pile(&self) -> &[Card] {
        &self.draw_pile
    }

    pub const fn rounds_since_shuffle(&self) -> u32 {
        self.rounds_since_shuffle
    }

    pub const fn mark_round_dealt(&mut self) {
        self.rounds_since_shuffle += 1;
    }

    pub fn discard(&mut self, cards: impl IntoIterator<Item = Card>) {
        self.discard_pile.extend(cards);
    }

    fn reshuffle_discard_into_draw(&mut self, rng: &mut impl Rng) -> bool {
        if self.discard_pile.is_empty() {
            return false;
        }
        self.draw_pile.append(&mut self.discard_pile);
        self.draw_pile.shuffle(rng);
        true
    }

    /// Draws the top card from the draw pile.
    ///
    /// If the draw pile is empty before drawing (or becomes empty afterward) and the discard pile
    /// is non-empty, the discard pile is reshuffled into the draw pile so the top card remains
    /// face-up whenever cards exist outside active hands.
    ///
    /// Returns `(drawn_card, did_reshuffle_discard)`.
    pub fn draw_one(&mut self, rng: &mut impl Rng) -> (Option<Card>, bool) {
        let mut reshuffled = false;
        if self.draw_pile.is_empty() {
            reshuffled |= self.reshuffle_discard_into_draw(rng);
        }
        let drawn = self.draw_pile.pop();
        if self.draw_pile.is_empty() {
            reshuffled |= self.reshuffle_discard_into_draw(rng);
        }
        (drawn, reshuffled)
    }

    /// Resets to a fresh Postas deck for `self.difficulty`, clears discard pile, resets
    /// `rounds_since_shuffle` to 0, and shuffles.
    pub fn full_reset_and_shuffle(&mut self, rng: &mut impl Rng) {
        self.draw_pile = full_postas_cards(self.difficulty);
        self.draw_pile.shuffle(rng);
        self.discard_pile.clear();
        self.rounds_since_shuffle = 0;
    }

    pub fn rank_counts_discarded(&self) -> [u8; 10] {
        count_ranks(&self.discard_pile)
    }

    /// Counts of each rank `1..=10` remaining face-down in the draw pile (excluding the face-up
    /// top card).
    pub fn rank_counts_unseen_in_draw(&self) -> [u8; 10] {
        if self.draw_pile.len() <= 1 {
            return [0; 10];
        }
        count_ranks(&self.draw_pile[..self.draw_pile.len() - 1])
    }
}

fn count_ranks(cards: &[Card]) -> [u8; 10] {
    let mut counts = [0u8; 10];
    for card in cards {
        counts[card.rank.index()] += 1;
    }
    counts
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn c(v: u8, suit: Suit) -> Card {
        Card::new(Rank::new(v).expect("valid rank"), suit)
    }

    #[test]
    fn rank_validation_and_ace_display() {
        assert!(Rank::new(0).is_err());
        assert!(Rank::new(11).is_err());
        assert_eq!(Rank::new(1).unwrap().to_string(), "A");
        assert_eq!(Rank::new(10).unwrap().to_string(), "10");

        assert_eq!(c(1, Suit::At).to_string(), "@A");
        assert_eq!(c(9, Suit::Hash).to_string(), "#9");
        assert_eq!(c(10, Suit::Dollar).to_string(), "$10");
        assert_eq!(c(8, Suit::Percent).to_string(), "%8");
        assert_eq!(c(5, Suit::Ampersand).to_string(), "&5");
    }

    #[test]
    fn difficulty_builds_40_45_50_unique_suit_rank_cards() {
        for (diff, expected_size) in [
            (Difficulty::Easy, 40),
            (Difficulty::Normal, 45),
            (Difficulty::Hard, 50),
        ] {
            let mut rng = rng_for_step(42, 0);
            let deck = Deck::new_shuffled(diff, &mut rng);
            assert_eq!(deck.draw_len(), expected_size);
            let unique: HashSet<Card> = deck.draw_pile().iter().copied().collect();
            assert_eq!(unique.len(), expected_size);
            assert!(
                deck.draw_pile()
                    .iter()
                    .all(|card| card.value() <= diff.max_rank())
            );
        }
    }

    #[test]
    fn identical_seed_produces_identical_deck_order() {
        let mut r1 = rng_for_step(987_654_321, 0);
        let mut r2 = rng_for_step(987_654_321, 0);
        let d1 = Deck::new_shuffled(Difficulty::Hard, &mut r1);
        let d2 = Deck::new_shuffled(Difficulty::Hard, &mut r2);
        assert_eq!(d1.draw_pile(), d2.draw_pile());
    }

    #[test]
    fn parse_seed_input_handles_empty_decimal_and_text() {
        assert_eq!(parse_seed_input(""), None);
        assert_eq!(parse_seed_input("   "), None);
        assert_eq!(parse_seed_input("12345"), Some(12345));
        let h1 = parse_seed_input("tavern").unwrap();
        let h2 = parse_seed_input("tavern").unwrap();
        let h3 = parse_seed_input("wolf").unwrap();
        assert_eq!(h1, h2);
        assert_ne!(h1, h3);
    }

    #[test]
    fn draw_one_pops_top_card_and_reshuffles_discard_when_needed() {
        let mut rng = rng_for_step(7, 0);
        let mut deck = Deck::from_piles(
            Difficulty::Hard,
            vec![c(4, Suit::At)],
            vec![c(1, Suit::Hash), c(8, Suit::Dollar), c(10, Suit::Percent)],
            2,
        );

        let (card, reshuffled) = deck.draw_one(&mut rng);
        assert_eq!(card, Some(c(4, Suit::At)));
        assert!(reshuffled);
        assert_eq!(deck.draw_len(), 3);
        assert_eq!(deck.discard_len(), 0);
        assert!(deck.top_card().is_some());
    }

    #[test]
    fn draw_one_returns_none_when_both_piles_empty() {
        let mut rng = rng_for_step(11, 0);
        let mut deck = Deck::from_piles(Difficulty::Hard, vec![], vec![], 1);
        assert_eq!(deck.draw_one(&mut rng), (None, false));
    }

    #[test]
    fn rank_counts_exclude_faceup_top_card_from_unseen() {
        let deck = Deck::from_piles(
            Difficulty::Hard,
            vec![c(2, Suit::At), c(2, Suit::Hash), c(5, Suit::Dollar)],
            vec![c(5, Suit::Percent), c(10, Suit::Ampersand)],
            1,
        );
        let discarded = deck.rank_counts_discarded();
        assert_eq!(discarded[4], 1);
        assert_eq!(discarded[9], 1);

        let unseen = deck.rank_counts_unseen_in_draw();
        assert_eq!(unseen[1], 2);
        assert_eq!(unseen[4], 0);
    }
}
