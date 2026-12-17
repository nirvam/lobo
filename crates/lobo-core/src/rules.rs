use std::cmp::Ordering;
use std::fmt;

use crate::card::{Card, MAX_RANK, Rank};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawTarget {
    Player,
    Wolf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveKind {
    Perfect {
        rank: Rank,
    },
    Sum {
        target: Rank,
    },
    Split {
        source: Rank,
    },
    Over {
        player_rank: Rank,
        wolf_rank: Rank,
        diff: u8,
    },
}

impl MoveKind {
    pub const fn draw_target(&self) -> DrawTarget {
        match self {
            Self::Perfect { .. } | Self::Sum { .. } => DrawTarget::Player,
            Self::Split { .. } | Self::Over { .. } => DrawTarget::Wolf,
        }
    }

    pub const fn draw_count(&self) -> usize {
        match self {
            Self::Perfect { .. } | Self::Sum { .. } | Self::Split { .. } => 1,
            Self::Over { diff, .. } => *diff as usize,
        }
    }

    pub const fn label(&self) -> &'static str {
        match self {
            Self::Perfect { .. } => "PERFECT",
            Self::Sum { .. } => "SUM",
            Self::Split { .. } => "SPLIT",
            Self::Over { .. } => "OVER",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureMove {
    pub player_indices: Vec<usize>,
    pub wolf_indices: Vec<usize>,
    pub kind: MoveKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveError {
    EmptyPlayerSelection,
    EmptyWolfSelection,
    ManyToManyNotAllowed,
    IndexOutOfBounds,
    DuplicateIndex,
    PlayerSmallerThanWolf { player: u8, wolf: u8 },
    SumMismatch { player_sum: u32, wolf_rank: u8 },
    SplitMismatch { player_rank: u8, wolf_sum: u32 },
}

impl fmt::Display for MoveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPlayerSelection => write!(f, "select card(s) from HAND [q-r]"),
            Self::EmptyWolfSelection => write!(f, "select target card(s) from WOLF [1-9]"),
            Self::ManyToManyNotAllowed => {
                write!(
                    f,
                    "invalid: cannot combine multiple HAND and multiple WOLF cards"
                )
            }
            Self::IndexOutOfBounds => write!(f, "invalid: card index out of bounds"),
            Self::DuplicateIndex => write!(f, "invalid: duplicate card selected"),
            Self::PlayerSmallerThanWolf { player, wolf } => {
                write!(f, "invalid: HAND {player} < WOLF {wolf} (add cards to SUM)")
            }
            Self::SumMismatch {
                player_sum,
                wolf_rank,
            } => write!(f, "invalid SUM: HAND sum {player_sum} != WOLF {wolf_rank}"),
            Self::SplitMismatch {
                player_rank,
                wolf_sum,
            } => write!(
                f,
                "invalid SPLIT: HAND {player_rank} != WOLF sum {wolf_sum}"
            ),
        }
    }
}

impl std::error::Error for MoveError {}

fn normalize_indices(indices: &[usize], hand_len: usize) -> Result<Vec<usize>, MoveError> {
    let mut sorted = indices.to_vec();
    sorted.sort_unstable();
    for pair in sorted.windows(2) {
        if pair[0] == pair[1] {
            return Err(MoveError::DuplicateIndex);
        }
    }
    if sorted.iter().any(|&idx| idx >= hand_len) {
        return Err(MoveError::IndexOutOfBounds);
    }
    Ok(sorted)
}

/// Infers and validates the unique Lobo capture move from selected player and wolf card indices.
/// Suits are ignored; only card ranks govern move legality.
pub fn infer_move(
    player_hand: &[Card],
    wolf_hand: &[Card],
    player_indices: &[usize],
    wolf_indices: &[usize],
) -> Result<CaptureMove, MoveError> {
    if player_indices.is_empty() {
        return Err(MoveError::EmptyPlayerSelection);
    }
    if wolf_indices.is_empty() {
        return Err(MoveError::EmptyWolfSelection);
    }
    if player_indices.len() > 1 && wolf_indices.len() > 1 {
        return Err(MoveError::ManyToManyNotAllowed);
    }

    let p_idx = normalize_indices(player_indices, player_hand.len())?;
    let w_idx = normalize_indices(wolf_indices, wolf_hand.len())?;

    let kind = match (p_idx.len(), w_idx.len()) {
        (1, 1) => {
            let p_rank = player_hand[p_idx[0]].rank;
            let w_rank = wolf_hand[w_idx[0]].rank;
            match p_rank.value().cmp(&w_rank.value()) {
                Ordering::Equal => MoveKind::Perfect { rank: p_rank },
                Ordering::Greater => MoveKind::Over {
                    player_rank: p_rank,
                    wolf_rank: w_rank,
                    diff: p_rank.value() - w_rank.value(),
                },
                Ordering::Less => {
                    return Err(MoveError::PlayerSmallerThanWolf {
                        player: p_rank.value(),
                        wolf: w_rank.value(),
                    });
                }
            }
        }
        (_, 1) => {
            let target = wolf_hand[w_idx[0]].rank;
            let player_sum: u32 = p_idx
                .iter()
                .map(|&idx| u32::from(player_hand[idx].value()))
                .sum();
            if player_sum == u32::from(target.value()) {
                MoveKind::Sum { target }
            } else {
                return Err(MoveError::SumMismatch {
                    player_sum,
                    wolf_rank: target.value(),
                });
            }
        }
        (1, _) => {
            let source = player_hand[p_idx[0]].rank;
            let wolf_sum: u32 = w_idx
                .iter()
                .map(|&idx| u32::from(wolf_hand[idx].value()))
                .sum();
            if wolf_sum == u32::from(source.value()) {
                MoveKind::Split { source }
            } else {
                return Err(MoveError::SplitMismatch {
                    player_rank: source.value(),
                    wolf_sum,
                });
            }
        }
        _ => unreachable!("many-to-many rejected above"),
    };

    Ok(CaptureMove {
        player_indices: p_idx,
        wolf_indices: w_idx,
        kind,
    })
}

/// Returns `true` if at least one legal capture move (`Perfect`, `Sum`, `Split`, or `Over`) exists.
pub fn has_legal_moves(player_hand: &[Card], wolf_hand: &[Card]) -> bool {
    let (Some(max_p), Some(min_w)) = (
        player_hand.iter().map(|c| c.rank).max(),
        wolf_hand.iter().map(|c| c.rank).min(),
    ) else {
        return false;
    };

    if max_p >= min_w {
        return true;
    }

    let mut reachable_single = [false; (MAX_RANK as usize) + 1];
    let mut reachable_multi = [false; (MAX_RANK as usize) + 1];

    for card in player_hand {
        let v = card.value() as usize;
        for sum in (1..=(MAX_RANK as usize)).rev() {
            if sum > v && (reachable_single[sum - v] || reachable_multi[sum - v]) {
                reachable_multi[sum] = true;
            }
        }
        reachable_single[v] = true;
    }

    wolf_hand
        .iter()
        .any(|w| reachable_multi[w.value() as usize])
}

fn find_subsets_summing_to(
    hand: &[Card],
    target: u8,
    start: usize,
    current: &mut Vec<usize>,
    current_sum: u8,
    results: &mut Vec<Vec<usize>>,
) {
    if current_sum == target && current.len() >= 2 {
        results.push(current.clone());
        return;
    }
    if current_sum >= target {
        return;
    }
    for idx in start..hand.len() {
        let next_sum = current_sum.saturating_add(hand[idx].value());
        if next_sum <= target {
            current.push(idx);
            find_subsets_summing_to(hand, target, idx + 1, current, next_sum, results);
            current.pop();
        }
    }
}

/// Enumerates all legal capture moves for the given hands.
pub fn list_legal_moves(player_hand: &[Card], wolf_hand: &[Card]) -> Vec<CaptureMove> {
    let mut moves = Vec::new();
    if player_hand.is_empty() || wolf_hand.is_empty() {
        return moves;
    }

    for (pi, p_card) in player_hand.iter().enumerate() {
        for (wi, w_card) in wolf_hand.iter().enumerate() {
            match p_card.value().cmp(&w_card.value()) {
                Ordering::Equal => moves.push(CaptureMove {
                    player_indices: vec![pi],
                    wolf_indices: vec![wi],
                    kind: MoveKind::Perfect { rank: p_card.rank },
                }),
                Ordering::Greater => moves.push(CaptureMove {
                    player_indices: vec![pi],
                    wolf_indices: vec![wi],
                    kind: MoveKind::Over {
                        player_rank: p_card.rank,
                        wolf_rank: w_card.rank,
                        diff: p_card.value() - w_card.value(),
                    },
                }),
                Ordering::Less => {}
            }
        }
    }

    let mut current = Vec::new();
    for (wi, w_card) in wolf_hand.iter().enumerate() {
        let mut subsets = Vec::new();
        find_subsets_summing_to(
            player_hand,
            w_card.value(),
            0,
            &mut current,
            0,
            &mut subsets,
        );
        for p_idx in subsets {
            moves.push(CaptureMove {
                player_indices: p_idx,
                wolf_indices: vec![wi],
                kind: MoveKind::Sum {
                    target: w_card.rank,
                },
            });
        }
    }

    for (pi, p_card) in player_hand.iter().enumerate() {
        let mut subsets = Vec::new();
        find_subsets_summing_to(wolf_hand, p_card.value(), 0, &mut current, 0, &mut subsets);
        for w_idx in subsets {
            moves.push(CaptureMove {
                player_indices: vec![pi],
                wolf_indices: w_idx,
                kind: MoveKind::Split {
                    source: p_card.rank,
                },
            });
        }
    }

    moves
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::Suit;

    fn hand(vals: &[u8]) -> Vec<Card> {
        let suits = Suit::all();
        vals.iter()
            .enumerate()
            .map(|(i, &v)| Card::new(Rank::new(v).unwrap(), suits[i % suits.len()]))
            .collect()
    }

    #[test]
    fn infer_perfect_move_ignores_suits() {
        let p = vec![Card::new(Rank::new(9).unwrap(), Suit::At)];
        let w = vec![Card::new(Rank::new(9).unwrap(), Suit::Ampersand)];
        let mv = infer_move(&p, &w, &[0], &[0]).unwrap();
        assert_eq!(
            mv.kind,
            MoveKind::Perfect {
                rank: Rank::new(9).unwrap()
            }
        );
        assert_eq!(mv.kind.draw_target(), DrawTarget::Player);
        assert_eq!(mv.kind.draw_count(), 1);
    }

    #[test]
    fn infer_sum_move_two_and_three_cards() {
        let p = hand(&[6, 4, 1, 3]);
        let w = hand(&[10, 5]);

        let mv = infer_move(&p, &w, &[1, 0], &[0]).unwrap();
        assert_eq!(
            mv.kind,
            MoveKind::Sum {
                target: Rank::new(10).unwrap()
            }
        );
        assert_eq!(mv.player_indices, vec![0, 1]);

        let p2 = hand(&[1, 1, 3, 8]);
        let mv2 = infer_move(&p2, &w, &[0, 1, 2], &[1]).unwrap();
        assert_eq!(
            mv2.kind,
            MoveKind::Sum {
                target: Rank::new(5).unwrap()
            }
        );
    }

    #[test]
    fn infer_split_and_over_moves() {
        let p = hand(&[9, 7, 6]);
        let w = hand(&[6, 3, 2]);

        let mv = infer_move(&p, &w, &[0], &[1, 0]).unwrap();
        assert_eq!(
            mv.kind,
            MoveKind::Split {
                source: Rank::new(9).unwrap()
            }
        );
        assert_eq!(mv.kind.draw_target(), DrawTarget::Wolf);
        assert_eq!(mv.kind.draw_count(), 1);

        let mv2 = infer_move(&p, &w, &[2], &[2]).unwrap();
        assert_eq!(
            mv2.kind,
            MoveKind::Over {
                player_rank: Rank::new(6).unwrap(),
                wolf_rank: Rank::new(2).unwrap(),
                diff: 4,
            }
        );
        assert_eq!(mv2.kind.draw_count(), 4);
    }

    #[test]
    fn infer_rejects_invalid_combinations() {
        let p = hand(&[3, 4, 2]);
        let w = hand(&[8, 5, 1]);

        assert_eq!(
            infer_move(&p, &w, &[], &[0]),
            Err(MoveError::EmptyPlayerSelection)
        );
        assert_eq!(
            infer_move(&p, &w, &[0], &[]),
            Err(MoveError::EmptyWolfSelection)
        );
        assert_eq!(
            infer_move(&p, &w, &[0, 1], &[0, 1]),
            Err(MoveError::ManyToManyNotAllowed)
        );
        assert_eq!(
            infer_move(&p, &w, &[99], &[0]),
            Err(MoveError::IndexOutOfBounds)
        );
        assert_eq!(
            infer_move(&p, &w, &[0, 0], &[0]),
            Err(MoveError::DuplicateIndex)
        );
        assert_eq!(
            infer_move(&p, &w, &[0], &[0]),
            Err(MoveError::PlayerSmallerThanWolf { player: 3, wolf: 8 })
        );
        assert_eq!(
            infer_move(&p, &w, &[0, 1], &[0]),
            Err(MoveError::SumMismatch {
                player_sum: 7,
                wolf_rank: 8
            })
        );
        assert_eq!(
            infer_move(&p, &w, &[1], &[1, 2]),
            Err(MoveError::SplitMismatch {
                player_rank: 4,
                wolf_sum: 6
            })
        );
    }

    #[test]
    fn has_legal_moves_handles_sum_only_and_no_moves() {
        let p = hand(&[2, 3]);
        let w = hand(&[5, 9]);
        assert!(has_legal_moves(&p, &w));
        assert_eq!(list_legal_moves(&p, &w).len(), 1);

        let p_none = hand(&[1, 1, 1, 1]);
        let w_none = hand(&[10, 9, 8, 7]);
        assert!(!has_legal_moves(&p_none, &w_none));
        assert_eq!(list_legal_moves(&p_none, &w_none), []);
        assert!(!has_legal_moves(&[], &w));
        assert!(!has_legal_moves(&p, &[]));
    }
}
