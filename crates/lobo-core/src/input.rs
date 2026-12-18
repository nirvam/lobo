use rand::Rng;

use crate::card::{Difficulty, generate_random_seed, parse_seed_input};
use crate::engine::{DEFAULT_TARGET_SCORE, GameConfig, MatchState, MatchStatus, RoundStatus};
use crate::ledger::{FileStorage, LedgerStore, MemoryStorage, StorageBackend, now_unix_secs};
use crate::rules::{CaptureMove, DrawTarget, MoveError, MoveKind, infer_move};

/// Hotkeys for toggling Player's hand cards (hand size is mathematically <= 4,
/// so `q w e r` covers all normal cards while skipping `u` to keep `u` free for Undo).
pub const PLAYER_KEYS: &[char] = &['q', 'w', 'e', 'r', 't', 'y', 'i', 'o', 'p'];

/// Hotkeys for toggling Wolf's hand cards (`1-9`, `0`, then home/bottom rows avoiding commands).
pub const WOLF_KEYS: &[char] = &[
    '1', '2', '3', '4', '5', '6', '7', '8', '9', '0', 'a', 's', 'd', 'g', 'h', 'j', 'k', 'z', 'x',
    'v', 'b', 'm',
];

pub fn player_key_label(index: usize) -> String {
    PLAYER_KEYS
        .get(index)
        .map_or_else(|| format!("p{}", index + 1), ToString::to_string)
}

pub fn wolf_key_label(index: usize) -> String {
    WOLF_KEYS
        .get(index)
        .map_or_else(|| format!("w{}", index + 1), ToString::to_string)
}

pub fn player_index_for_key(ch: char) -> Option<usize> {
    PLAYER_KEYS.iter().position(|&k| k == ch)
}

pub fn wolf_index_for_key(ch: char) -> Option<usize> {
    WOLF_KEYS.iter().position(|&k| k == ch)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyCommand {
    Char(char),
    Confirm,
    Space,
    Cancel,
    Backspace,
    Tab,
    BackTab,
    Up,
    Down,
    Left,
    Right,
    F1,
    F2,
    F3,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewGameField {
    Difficulty,
    TargetScore,
    Seed,
}

impl NewGameField {
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Difficulty => Self::TargetScore,
            Self::TargetScore => Self::Seed,
            Self::Seed => Self::Difficulty,
        }
    }

    #[must_use]
    pub const fn prev(self) -> Self {
        match self {
            Self::Difficulty => Self::Seed,
            Self::TargetScore => Self::Difficulty,
            Self::Seed => Self::TargetScore,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewGameForm {
    pub difficulty: Difficulty,
    pub target_score_input: String,
    pub seed_input: String,
    pub focused: NewGameField,
}

impl NewGameForm {
    pub fn from_config(config: GameConfig) -> Self {
        Self {
            difficulty: config.difficulty,
            target_score_input: config.target_score.to_string(),
            seed_input: String::new(),
            focused: NewGameField::Difficulty,
        }
    }

    pub fn parsed_target_score(&self) -> u32 {
        self.target_score_input
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|&v| v > 0)
            .unwrap_or(DEFAULT_TARGET_SCORE)
    }

    pub fn build_config(&self, rng: &mut impl Rng) -> GameConfig {
        let seed = parse_seed_input(&self.seed_input).unwrap_or_else(|| generate_random_seed(rng));
        GameConfig::new(self.difficulty, self.parsed_target_score(), seed)
    }

    pub fn push_char(&mut self, ch: char) {
        match self.focused {
            NewGameField::Difficulty => match ch {
                '1' | 'e' | 'E' => self.difficulty = Difficulty::Easy,
                '2' | 'n' | 'N' => self.difficulty = Difficulty::Normal,
                '3' | 'h' | 'H' => self.difficulty = Difficulty::Hard,
                _ => {}
            },
            NewGameField::TargetScore => {
                if ch.is_ascii_digit() && self.target_score_input.len() < 4 {
                    self.target_score_input.push(ch);
                }
            }
            NewGameField::Seed => {
                if (ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
                    && self.seed_input.len() < 24
                {
                    self.seed_input.push(ch);
                }
            }
        }
    }

    pub fn backspace(&mut self) {
        match self.focused {
            NewGameField::Difficulty => {}
            NewGameField::TargetScore => {
                self.target_score_input.pop();
            }
            NewGameField::Seed => {
                self.seed_input.pop();
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Overlay {
    None,
    Help,
    Ledger,
    NewGame(NewGameForm),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionOutcome {
    Continue,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionPreview {
    Empty,
    Fold {
        wolf_points: u32,
        description: String,
    },
    Valid {
        mv: CaptureMove,
        description: String,
    },
    Invalid {
        error: MoveError,
        description: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SelectionState {
    player_selected: Vec<usize>,
    wolf_selected: Vec<usize>,
    fold_pending: bool,
}

impl SelectionState {
    pub fn toggle_player(&mut self, index: usize, hand_len: usize) -> bool {
        if index >= hand_len {
            return false;
        }
        self.fold_pending = false;
        toggle_index(&mut self.player_selected, index);
        true
    }

    pub fn toggle_wolf(&mut self, index: usize, hand_len: usize) -> bool {
        if index >= hand_len {
            return false;
        }
        self.fold_pending = false;
        toggle_index(&mut self.wolf_selected, index);
        true
    }

    pub fn toggle_fold(&mut self) {
        self.player_selected.clear();
        self.wolf_selected.clear();
        self.fold_pending = !self.fold_pending;
    }

    pub fn clear(&mut self) {
        self.player_selected.clear();
        self.wolf_selected.clear();
        self.fold_pending = false;
    }

    pub fn is_empty(&self) -> bool {
        self.player_selected.is_empty() && self.wolf_selected.is_empty() && !self.fold_pending
    }

    pub const fn is_fold_selected(&self) -> bool {
        self.fold_pending
    }

    pub fn is_player_selected(&self, index: usize) -> bool {
        self.player_selected.contains(&index)
    }

    pub fn is_wolf_selected(&self, index: usize) -> bool {
        self.wolf_selected.contains(&index)
    }

    pub fn player_indices(&self) -> &[usize] {
        &self.player_selected
    }

    pub fn wolf_indices(&self) -> &[usize] {
        &self.wolf_selected
    }

    pub fn preview(&self, state: &MatchState) -> SelectionPreview {
        if self.fold_pending {
            let wolf_points = state.wolf_hand_sum();
            return SelectionPreview::Fold {
                wolf_points,
                description: format!("FOLD :: WOLF +{wolf_points} (end round)"),
            };
        }
        if self.is_empty() {
            return SelectionPreview::Empty;
        }
        match infer_move(
            state.player_hand(),
            state.wolf_hand(),
            &self.player_selected,
            &self.wolf_selected,
        ) {
            Ok(mv) => {
                let description = describe_move_consequence(&mv, state);
                SelectionPreview::Valid { mv, description }
            }
            Err(error) => {
                let description = error.to_string();
                SelectionPreview::Invalid { error, description }
            }
        }
    }
}

fn toggle_index(vec: &mut Vec<usize>, idx: usize) {
    if let Some(pos) = vec.iter().position(|&x| x == idx) {
        vec.remove(pos);
    } else {
        vec.push(idx);
        vec.sort_unstable();
    }
}

fn describe_move_consequence(mv: &CaptureMove, state: &MatchState) -> String {
    let p_str = mv
        .player_indices
        .iter()
        .map(|&i| state.player_hand()[i].to_string())
        .collect::<Vec<_>>()
        .join("+");
    let w_str = mv
        .wolf_indices
        .iter()
        .map(|&i| state.wolf_hand()[i].to_string())
        .collect::<Vec<_>>()
        .join("+");

    let top_hint = state
        .deck()
        .top_card()
        .map_or_else(|| "?".to_string(), |c| c.to_string());

    let consequence = match (mv.kind.draw_target(), mv.kind.draw_count()) {
        (DrawTarget::Player, 1) => format!("draw [{top_hint}] -> HAND"),
        (DrawTarget::Wolf, 1) => format!("deal [{top_hint}] -> WOLF"),
        (DrawTarget::Wolf, n) => format!("deal [{top_hint}] + {} hidden -> WOLF", n - 1),
        (DrawTarget::Player, n) => format!("draw {n} -> HAND"),
    };

    let op = match mv.kind {
        MoveKind::Over { .. } => ">",
        MoveKind::Perfect { .. } | MoveKind::Sum { .. } | MoveKind::Split { .. } => "=",
    };

    format!(
        "{} ({p_str} {op} {w_str}) :: {consequence}",
        mv.kind.label()
    )
}

/// Shared application session controller used by both `lobo-tui` and `lobo-gui`.
#[derive(Debug)]
pub struct GameSession {
    state: MatchState,
    selection: SelectionState,
    ledger: LedgerStore,
    storage: Box<dyn StorageBackend>,
    show_counter: bool,
    overlay: Overlay,
    notice: Option<String>,
    match_recorded: bool,
}

impl GameSession {
    pub fn new(rng: &mut impl Rng, storage: Box<dyn StorageBackend>) -> Self {
        let (ledger, notice) = match storage.load_ledger() {
            Ok(store) => (store, None),
            Err(err) => (
                LedgerStore::default(),
                Some(format!("warn: failed to read ledger ({err})")),
            ),
        };
        let state = MatchState::new_random(rng);
        let mut session = Self {
            state,
            selection: SelectionState::default(),
            ledger,
            storage,
            show_counter: false,
            overlay: Overlay::None,
            notice,
            match_recorded: false,
        };
        session.record_if_match_finished();
        session
    }

    pub fn with_default_storage(rng: &mut impl Rng) -> Self {
        let storage: Box<dyn StorageBackend> = match FileStorage::default_xdg() {
            Some(fs) => Box::new(fs),
            None => Box::new(MemoryStorage::default()),
        };
        Self::new(rng, storage)
    }

    pub fn from_state(state: MatchState, storage: Box<dyn StorageBackend>) -> Self {
        let ledger = storage.load_ledger().unwrap_or_default();
        let mut session = Self {
            state,
            selection: SelectionState::default(),
            ledger,
            storage,
            show_counter: false,
            overlay: Overlay::None,
            notice: None,
            match_recorded: false,
        };
        session.record_if_match_finished();
        session
    }

    pub const fn state(&self) -> &MatchState {
        &self.state
    }

    pub const fn selection(&self) -> &SelectionState {
        &self.selection
    }

    pub const fn ledger(&self) -> &LedgerStore {
        &self.ledger
    }

    pub const fn show_counter(&self) -> bool {
        self.show_counter
    }

    pub const fn overlay(&self) -> &Overlay {
        &self.overlay
    }

    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    pub fn preview(&self) -> SelectionPreview {
        self.selection.preview(&self.state)
    }

    pub fn toggle_player_card(&mut self, index: usize) {
        if self.state.round_status() != RoundStatus::InProgress {
            return;
        }
        self.notice = None;
        self.selection
            .toggle_player(index, self.state.player_hand().len());
    }

    pub fn toggle_wolf_card(&mut self, index: usize) {
        if self.state.round_status() != RoundStatus::InProgress {
            return;
        }
        self.notice = None;
        self.selection
            .toggle_wolf(index, self.state.wolf_hand().len());
    }

    pub fn clear_selection(&mut self) {
        self.selection.clear();
        self.notice = None;
    }

    pub fn commit_or_advance(&mut self, rng: &mut impl Rng) {
        self.notice = None;
        if self.state.round_status() != RoundStatus::InProgress {
            self.advance_round_or_match(rng);
            return;
        }

        if self.selection.is_fold_selected() {
            self.selection.clear();
            if let Err(err) = self.state.fold() {
                self.notice = Some(err.to_string());
            } else {
                self.record_if_match_finished();
            }
            return;
        }

        match self.state.play_capture(
            self.selection.player_indices(),
            self.selection.wolf_indices(),
        ) {
            Ok(_) => {
                self.selection.clear();
                self.record_if_match_finished();
            }
            Err(err) => {
                self.notice = Some(err.to_string());
            }
        }
    }

    pub fn toggle_fold(&mut self) {
        if self.state.round_status() != RoundStatus::InProgress {
            return;
        }
        self.notice = None;
        self.selection.toggle_fold();
    }

    pub fn undo(&mut self) {
        if self.state.round_status() != RoundStatus::InProgress {
            return;
        }
        self.selection.clear();
        match self.state.undo() {
            Ok(()) => self.notice = Some("undid last move".to_string()),
            Err(err) => self.notice = Some(err.to_string()),
        }
    }

    pub fn toggle_counter(&mut self) {
        self.show_counter = !self.show_counter;
        if self.show_counter {
            self.state.mark_counter_used();
        }
    }

    pub fn toggle_ledger(&mut self) {
        self.overlay = match self.overlay {
            Overlay::Ledger => Overlay::None,
            Overlay::None | Overlay::Help | Overlay::NewGame(_) => Overlay::Ledger,
        };
    }

    pub fn toggle_help(&mut self) {
        self.overlay = match self.overlay {
            Overlay::Help => Overlay::None,
            Overlay::None | Overlay::Ledger | Overlay::NewGame(_) => Overlay::Help,
        };
    }

    pub fn toggle_new_game_panel(&mut self) {
        self.overlay = match self.overlay {
            Overlay::NewGame(_) => Overlay::None,
            Overlay::None | Overlay::Help | Overlay::Ledger => {
                Overlay::NewGame(NewGameForm::from_config(self.state.config()))
            }
        };
    }

    pub fn close_overlay(&mut self) {
        self.overlay = Overlay::None;
    }

    pub fn new_game_set_difficulty(&mut self, difficulty: Difficulty) {
        if let Overlay::NewGame(form) = &mut self.overlay {
            form.difficulty = difficulty;
            form.focused = NewGameField::Difficulty;
        }
    }

    pub fn new_game_set_focus(&mut self, field: NewGameField) {
        if let Overlay::NewGame(form) = &mut self.overlay {
            form.focused = field;
        }
    }

    pub fn submit_new_game(&mut self, rng: &mut impl Rng) {
        let config = match &self.overlay {
            Overlay::NewGame(form) => form.build_config(rng),
            _ => return,
        };
        self.start_match_with_config(config);
    }

    pub fn start_match_with_config(&mut self, config: GameConfig) {
        self.state = MatchState::new_with_config(config);
        self.selection.clear();
        self.overlay = Overlay::None;
        self.match_recorded = false;
        self.notice = Some(format!(
            "new game: {} /{} seed {}",
            config.difficulty, config.target_score, config.seed
        ));
        self.record_if_match_finished();
    }

    pub fn quick_save(&mut self) {
        match self.storage.save_quicksave(&self.state) {
            Ok(()) => {
                self.notice = Some(format!(
                    "quicksaved (rnd {:02}, seed {})",
                    self.state.round_number(),
                    self.state.seed()
                ));
            }
            Err(err) => {
                self.notice = Some(format!("warn: quicksave failed ({err})"));
            }
        }
    }

    pub fn quick_restore(&mut self) {
        match self.storage.load_quicksave() {
            Ok(Some(saved)) => {
                let rnd = saved.round_number();
                let seed = saved.seed();
                self.match_recorded = saved.match_status() != MatchStatus::InProgress;
                self.state = saved;
                self.selection.clear();
                self.overlay = Overlay::None;
                self.notice = Some(format!("restored quicksave (rnd {rnd:02}, seed {seed})"));
            }
            Ok(None) => {
                self.notice = Some("no quicksave found".to_string());
            }
            Err(err) => {
                self.notice = Some(format!("warn: restore failed ({err})"));
            }
        }
    }

    pub fn advance_round_or_match(&mut self, rng: &mut impl Rng) {
        self.selection.clear();
        self.notice = None;
        if self.state.match_status() != MatchStatus::InProgress {
            let next_cfg = GameConfig::new(
                self.state.difficulty(),
                self.state.target_score(),
                generate_random_seed(rng),
            );
            self.start_match_with_config(next_cfg);
            return;
        }
        if self.state.round_status() != RoundStatus::InProgress {
            match self.state.start_next_round() {
                Ok(shuffled) => {
                    if shuffled {
                        self.notice = Some(format!(
                            "deck reshuffled ({} cards)",
                            self.state.difficulty().deck_size()
                        ));
                    }
                    self.record_if_match_finished();
                }
                Err(err) => self.notice = Some(err.to_string()),
            }
        }
    }

    fn record_if_match_finished(&mut self) {
        if self.match_recorded || self.state.match_status() == MatchStatus::InProgress {
            return;
        }
        if self.ledger.record_match(&self.state, now_unix_secs()) {
            self.match_recorded = true;
            if let Err(err) = self.storage.save_ledger(&self.ledger) {
                self.notice = Some(format!("warn: could not save ledger ({err})"));
            }
        }
    }

    fn handle_new_game_key(&mut self, key: KeyCommand, rng: &mut impl Rng) {
        match key {
            KeyCommand::Cancel | KeyCommand::F1 => self.overlay = Overlay::None,
            KeyCommand::Confirm => self.submit_new_game(rng),
            KeyCommand::Tab | KeyCommand::Down => {
                if let Overlay::NewGame(form) = &mut self.overlay {
                    form.focused = form.focused.next();
                }
            }
            KeyCommand::BackTab | KeyCommand::Up => {
                if let Overlay::NewGame(form) = &mut self.overlay {
                    form.focused = form.focused.prev();
                }
            }
            KeyCommand::Left => {
                if let Overlay::NewGame(form) = &mut self.overlay
                    && form.focused == NewGameField::Difficulty
                {
                    form.difficulty = form.difficulty.prev();
                }
            }
            KeyCommand::Right | KeyCommand::Space => {
                if let Overlay::NewGame(form) = &mut self.overlay
                    && form.focused == NewGameField::Difficulty
                {
                    form.difficulty = form.difficulty.next();
                }
            }
            KeyCommand::Backspace => {
                if let Overlay::NewGame(form) = &mut self.overlay {
                    form.backspace();
                }
            }
            KeyCommand::Char(ch) => {
                if let Overlay::NewGame(form) = &mut self.overlay {
                    form.push_char(ch);
                }
            }
            KeyCommand::F2 | KeyCommand::F3 | KeyCommand::Quit => {}
        }
    }

    pub fn handle_key(&mut self, key: KeyCommand, rng: &mut impl Rng) -> SessionOutcome {
        if key == KeyCommand::Quit {
            return SessionOutcome::Quit;
        }

        // Inside the New Game form, typed characters go to text inputs (so 'Q' can be typed in a seed!).
        if matches!(self.overlay, Overlay::NewGame(_)) {
            self.handle_new_game_key(key, rng);
            return SessionOutcome::Continue;
        }

        if key == KeyCommand::Char('Q') {
            return SessionOutcome::Quit;
        }

        // Function keys work even over Help/Ledger overlays for instant access.
        match key {
            KeyCommand::F1 => {
                self.toggle_new_game_panel();
                return SessionOutcome::Continue;
            }
            KeyCommand::F2 => {
                self.quick_save();
                return SessionOutcome::Continue;
            }
            KeyCommand::F3 => {
                self.quick_restore();
                return SessionOutcome::Continue;
            }
            _ => {}
        }

        if self.overlay != Overlay::None {
            match key {
                KeyCommand::Cancel
                | KeyCommand::Confirm
                | KeyCommand::Space
                | KeyCommand::Backspace => self.overlay = Overlay::None,
                KeyCommand::Char('?') => self.toggle_help(),
                KeyCommand::Char('l') => self.toggle_ledger(),
                _ => {}
            }
            return SessionOutcome::Continue;
        }

        match key {
            KeyCommand::Confirm | KeyCommand::Space => self.commit_or_advance(rng),
            KeyCommand::Cancel | KeyCommand::Backspace => self.clear_selection(),
            KeyCommand::Char('?') => self.toggle_help(),
            KeyCommand::Char('l') => self.toggle_ledger(),
            KeyCommand::Char('c') => self.toggle_counter(),
            KeyCommand::Char('f') => self.toggle_fold(),
            KeyCommand::Char('u') => self.undo(),
            KeyCommand::Char('n') => {
                if self.state.round_status() != RoundStatus::InProgress {
                    self.advance_round_or_match(rng);
                }
            }
            KeyCommand::Char(ch) => {
                if let Some(p_idx) = player_index_for_key(ch) {
                    self.toggle_player_card(p_idx);
                } else if let Some(w_idx) = wolf_index_for_key(ch) {
                    self.toggle_wolf_card(w_idx);
                }
            }
            KeyCommand::Tab
            | KeyCommand::BackTab
            | KeyCommand::Up
            | KeyCommand::Down
            | KeyCommand::Left
            | KeyCommand::Right
            | KeyCommand::F1
            | KeyCommand::F2
            | KeyCommand::F3
            | KeyCommand::Quit => {}
        }

        SessionOutcome::Continue
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;
    use crate::card::{Card, Deck, Rank, Suit};

    fn hand(vals: &[u8]) -> Vec<Card> {
        let suits = Suit::all();
        vals.iter()
            .enumerate()
            .map(|(i, &v)| Card::new(Rank::new(v).unwrap(), suits[i % suits.len()]))
            .collect()
    }

    fn mem_storage() -> Box<dyn StorageBackend> {
        Box::new(MemoryStorage::default())
    }

    #[test]
    fn all_hotkeys_are_strictly_disjoint() {
        let command_keys = ['f', 'u', 'c', 'l', 'n', '?', 'Q'];
        let mut seen = HashSet::new();

        for &k in PLAYER_KEYS
            .iter()
            .chain(WOLF_KEYS.iter())
            .chain(command_keys.iter())
        {
            assert!(seen.insert(k), "duplicate hotkey detected: '{k}'");
        }
    }

    #[test]
    fn qwerty_and_digits_toggle_selection_and_preview_moves_with_suits() {
        let mut rng = StdRng::seed_from_u64(1);
        let cfg = GameConfig::new(Difficulty::Hard, 100, 42);
        let deck = Deck::from_piles(Difficulty::Hard, hand(&[3, 1]), vec![], 1);
        let state = MatchState::from_custom_round(hand(&[6, 4, 2, 9]), hand(&[10, 5]), deck, cfg);
        let mut session = GameSession::from_state(state, mem_storage());

        session.handle_key(KeyCommand::Char('q'), &mut rng);
        session.handle_key(KeyCommand::Char('w'), &mut rng);
        session.handle_key(KeyCommand::Char('1'), &mut rng);

        match session.preview() {
            SelectionPreview::Valid { mv, description } => {
                assert_eq!(
                    mv.kind,
                    MoveKind::Sum {
                        target: Rank::new(10).unwrap()
                    }
                );
                assert!(description.contains("SUM"));
                assert!(description.contains("@6+#4 = @10"));
                assert!(description.contains("[#A] -> HAND"));
            }
            other => panic!("expected valid preview, got {other:?}"),
        }

        session.handle_key(KeyCommand::Confirm, &mut rng);
        assert!(session.selection().is_empty());
        assert_eq!(session.state().wolf_hand().len(), 1);
    }

    #[test]
    fn f1_new_game_panel_configures_difficulty_target_and_deterministic_seed() {
        let mut rng = StdRng::seed_from_u64(99);
        let mut session_a = GameSession::new(&mut rng, mem_storage());
        let mut session_b = GameSession::new(&mut rng, mem_storage());

        for s in [&mut session_a, &mut session_b] {
            // Open F1 panel -> default Hard, 100, empty seed
            s.handle_key(KeyCommand::F1, &mut rng);
            assert!(matches!(s.overlay(), Overlay::NewGame(_)));

            // Select Easy (Left from Hard -> Normal, Left -> Easy)
            s.handle_key(KeyCommand::Left, &mut rng);
            s.handle_key(KeyCommand::Left, &mut rng);

            // Tab to TargetScore, clear "100", type "50"
            s.handle_key(KeyCommand::Tab, &mut rng);
            s.handle_key(KeyCommand::Backspace, &mut rng);
            s.handle_key(KeyCommand::Backspace, &mut rng);
            s.handle_key(KeyCommand::Backspace, &mut rng);
            s.handle_key(KeyCommand::Char('5'), &mut rng);
            s.handle_key(KeyCommand::Char('0'), &mut rng);

            // Tab to Seed, type "2026"
            s.handle_key(KeyCommand::Tab, &mut rng);
            for ch in "2026".chars() {
                s.handle_key(KeyCommand::Char(ch), &mut rng);
            }

            // Confirm starts the new game
            s.handle_key(KeyCommand::Confirm, &mut rng);
            assert_eq!(s.overlay(), &Overlay::None);
            assert_eq!(s.state().difficulty(), Difficulty::Easy);
            assert_eq!(s.state().target_score(), 50);
            assert_eq!(s.state().seed(), 2026);
        }

        // Same seed + difficulty -> exact same dealt hands and deck!
        assert_eq!(
            session_a.state().player_hand(),
            session_b.state().player_hand()
        );
        assert_eq!(session_a.state().wolf_hand(), session_b.state().wolf_hand());
        assert_eq!(
            session_a.state().deck().draw_pile(),
            session_b.state().deck().draw_pile()
        );
    }

    #[test]
    fn f1_with_empty_seed_generates_random_seed() {
        let mut rng = StdRng::seed_from_u64(7);
        let mut session = GameSession::new(&mut rng, mem_storage());
        let first_seed = session.state().seed();

        session.handle_key(KeyCommand::F1, &mut rng);
        session.handle_key(KeyCommand::Confirm, &mut rng);
        assert_ne!(session.state().seed(), first_seed);
    }

    #[test]
    fn f2_quicksave_and_f3_restore_roundtrip_without_confirmation() {
        let mut rng = StdRng::seed_from_u64(10);
        let cfg = GameConfig::new(Difficulty::Normal, 90, 555_555);
        let state = MatchState::new_with_config(cfg);
        let mut session = GameSession::from_state(state, mem_storage());

        // Restore before any save shows notice without crashing
        session.handle_key(KeyCommand::F3, &mut rng);
        assert_eq!(session.notice(), Some("no quicksave found"));

        // F2 saves immediately
        let saved_snapshot = session.state().clone();
        session.handle_key(KeyCommand::F2, &mut rng);
        assert!(session.notice().unwrap().contains("quicksaved"));

        // Mutate state heavily (fold + advance round)
        if session.state().round_status() == RoundStatus::InProgress {
            session.handle_key(KeyCommand::Char('f'), &mut rng);
            session.handle_key(KeyCommand::Confirm, &mut rng);
        }
        session.handle_key(KeyCommand::Confirm, &mut rng);
        assert_eq!(session.state().round_number(), 2);

        // F3 restores exact snapshot immediately
        session.handle_key(KeyCommand::F3, &mut rng);
        assert_eq!(session.state(), &saved_snapshot);
        assert!(session.notice().unwrap().contains("restored quicksave"));
    }

    #[test]
    fn fold_requires_confirm_and_can_be_cancelled() {
        let mut rng = StdRng::seed_from_u64(42);
        let cfg = GameConfig::new(Difficulty::Hard, 100, 77);
        let deck = Deck::from_piles(Difficulty::Hard, hand(&[3, 1]), vec![], 1);
        let state = MatchState::from_custom_round(hand(&[6, 4, 2, 9]), hand(&[10, 5]), deck, cfg);
        let mut session = GameSession::from_state(state, mem_storage());

        // Select a card first, then press 'f' -> clears card selection and stages Fold without ending round
        session.handle_key(KeyCommand::Char('q'), &mut rng);
        assert_eq!(session.selection().player_indices(), &[0]);

        session.handle_key(KeyCommand::Char('f'), &mut rng);
        assert_eq!(session.state().round_status(), RoundStatus::InProgress);
        assert!(session.selection().is_fold_selected());
        assert_eq!(session.selection().player_indices(), &[0usize; 0]);
        assert!(matches!(
            session.preview(),
            SelectionPreview::Fold {
                wolf_points: 15,
                ..
            }
        ));

        // Pressing 'f' again toggles Fold off
        session.handle_key(KeyCommand::Char('f'), &mut rng);
        assert!(!session.selection().is_fold_selected());
        assert_eq!(session.preview(), SelectionPreview::Empty);

        // Selecting a card also clears staged Fold
        session.handle_key(KeyCommand::Char('f'), &mut rng);
        session.handle_key(KeyCommand::Char('q'), &mut rng);
        assert!(!session.selection().is_fold_selected());
        assert_eq!(session.selection().player_indices(), &[0]);

        // Esc cancels staged Fold
        session.handle_key(KeyCommand::Char('f'), &mut rng);
        session.handle_key(KeyCommand::Cancel, &mut rng);
        assert!(session.selection().is_empty());

        // Confirming with Space executes the fold
        session.handle_key(KeyCommand::Char('f'), &mut rng);
        session.handle_key(KeyCommand::Space, &mut rng);
        assert_eq!(
            session.state().round_status(),
            RoundStatus::WolfWon {
                points: 15,
                forced_fold: false
            }
        );
        assert!(session.selection().is_empty());
    }
}
