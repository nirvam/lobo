use lobo_core::card::{Card, Difficulty, Rank};
use lobo_core::engine::{MatchStatus, ROUNDS_PER_SHUFFLE, RoundStatus};
use lobo_core::input::{
    GameSession, NewGameField, NewGameForm, Overlay, SelectionPreview, player_key_label,
    wolf_key_label,
};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

const DIM: Style = Style::new().fg(Color::DarkGray);
const NORMAL: Style = Style::new().fg(Color::Gray);
const BRIGHT: Style = Style::new().fg(Color::White);
const SELECTED: Style = Style::new()
    .fg(Color::Black)
    .bg(Color::Yellow)
    .add_modifier(Modifier::BOLD);
const VALID: Style = Style::new().fg(Color::Green);
const INVALID: Style = Style::new().fg(Color::Red);
const ACCENT: Style = Style::new().fg(Color::Yellow);
const TOP_CARD: Style = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);

pub fn draw(frame: &mut Frame<'_>, session: &GameSession) {
    let area = frame.area();
    let counter_height = if session.show_counter() { 4 } else { 0 };

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(5),
            Constraint::Length(3),
            Constraint::Length(counter_height),
            Constraint::Length(4),
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(1),
        ])
        .split(area);

    render_header(frame, chunks[0], session);
    render_divider(frame, chunks[1]);
    render_wolf(frame, chunks[2], session);
    render_deck(frame, chunks[3], session);
    if session.show_counter() {
        render_counter(frame, chunks[4], session);
    }
    render_player(frame, chunks[5], session);
    render_preview(frame, chunks[6], session);
    render_lower_panes(frame, chunks[7], session);
    render_footer(frame, chunks[8], session);

    match session.overlay() {
        Overlay::None => {}
        Overlay::Help => render_help_overlay(frame, area),
        Overlay::Ledger => render_ledger_overlay(frame, area, session),
        Overlay::NewGame(form) => render_new_game_overlay(frame, area, form),
    }
}

fn render_header(frame: &mut Frame<'_>, area: Rect, session: &GameSession) {
    let st = session.state();
    let left = format!(
        "lobo :: {} :: seed {} :: rnd {:02} [{}/{}]",
        st.difficulty(),
        st.seed(),
        st.round_number(),
        st.deck().rounds_since_shuffle(),
        ROUNDS_PER_SHUFFLE
    );
    let target = st.target_score();
    let right = format!(
        "P: {:03} | W: {:03} (/{target})",
        st.player_score(),
        st.wolf_score(),
    );

    let width = usize::from(area.width);
    let pad = width.saturating_sub(left.len() + right.len());
    let line = Line::from(vec![
        Span::styled(left, NORMAL),
        Span::raw(" ".repeat(pad)),
        Span::styled(
            format!("P: {:03}", st.player_score()),
            if st.player_score() >= st.wolf_score() {
                VALID
            } else {
                NORMAL
            },
        ),
        Span::styled(" | ", DIM),
        Span::styled(
            format!("W: {:03}", st.wolf_score()),
            if st.wolf_score() > st.player_score() {
                INVALID
            } else {
                NORMAL
            },
        ),
        Span::styled(format!(" (/{target})"), DIM),
    ]);
    frame.render_widget(Paragraph::new(line), area);
}

fn render_divider(frame: &mut Frame<'_>, area: Rect) {
    let line = "-".repeat(usize::from(area.width));
    frame.render_widget(Paragraph::new(Line::styled(line, DIM)), area);
}

fn render_wolf(frame: &mut Frame<'_>, area: Rect, session: &GameSession) {
    let st = session.state();
    let title = format!(
        " WOLF [{}] (sum {}) ",
        st.wolf_hand().len(),
        st.wolf_hand_sum()
    );
    let block = Block::default()
        .title(Span::styled(title, DIM))
        .borders(Borders::ALL)
        .border_style(DIM);

    let inner = block.inner(area);
    frame.render_widget(block, area);

    if st.wolf_hand().is_empty() {
        frame.render_widget(Paragraph::new(Line::styled("  (empty)", VALID)), inner);
        return;
    }

    let lines = build_card_lines(
        st.wolf_hand(),
        usize::from(inner.width),
        wolf_key_label,
        |idx| session.selection().is_wolf_selected(idx),
    );
    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_deck(frame: &mut Frame<'_>, area: Rect, session: &GameSession) {
    let deck = session.state().deck();
    let top_text = deck
        .top_card()
        .map_or_else(|| "---".to_string(), |c| format!("{c:>3}"));

    let mut spans = vec![
        Span::styled("  DECK ", DIM),
        Span::styled(format!("[{:02}]", deck.draw_len()), NORMAL),
        Span::styled("   top: ", DIM),
        Span::styled(format!("[ {top_text} ]"), TOP_CARD),
    ];

    if session.show_counter() {
        spans.push(Span::styled(
            format!("   discard: [{:02}]", deck.discard_len()),
            DIM,
        ));
    }

    if let Some(notice) = session.notice() {
        spans.push(Span::styled(format!("   :: {notice}"), ACCENT));
    }

    let content = vec![Line::from(""), Line::from(spans)];
    frame.render_widget(Paragraph::new(content), area);
}

fn render_counter(frame: &mut Frame<'_>, area: Rect, session: &GameSession) {
    let deck = session.state().deck();
    let discarded = deck.rank_counts_discarded();
    let unseen = deck.rank_counts_unseen_in_draw();
    let ranks = Rank::for_difficulty(deck.difficulty());

    let mut header = String::from("  rank:");
    let mut seen_row = String::from("  seen:");
    let mut left_row = String::from("  left:");
    for rank in ranks {
        use std::fmt::Write;
        let _ = write!(header, " {rank:>2}");
        let _ = write!(seen_row, " {:>2}", discarded[rank.index()]);
        let _ = write!(left_row, " {:>2}", unseen[rank.index()]);
    }

    let block = Block::default()
        .title(Span::styled(" CARD TRACKER [c: hide] ", DIM))
        .borders(Borders::TOP)
        .border_style(DIM);

    let lines = vec![
        Line::styled(header, DIM),
        Line::styled(seen_row, NORMAL),
        Line::styled(left_row, ACCENT),
    ];
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn render_player(frame: &mut Frame<'_>, area: Rect, session: &GameSession) {
    let st = session.state();
    let title = format!(
        " HAND [{}] (sum {}) ",
        st.player_hand().len(),
        st.player_hand_sum()
    );
    let block = Block::default()
        .title(Span::styled(title, BRIGHT))
        .borders(Borders::ALL)
        .border_style(DIM);

    let inner = block.inner(area);
    frame.render_widget(block, area);

    if st.player_hand().is_empty() {
        frame.render_widget(Paragraph::new(Line::styled("  (empty)", DIM)), inner);
        return;
    }

    let lines = build_card_lines(
        st.player_hand(),
        usize::from(inner.width),
        player_key_label,
        |idx| session.selection().is_player_selected(idx),
    );
    frame.render_widget(Paragraph::new(lines), inner);
}

fn build_card_lines(
    cards: &[Card],
    max_width: usize,
    key_fn: impl Fn(usize) -> String,
    is_selected: impl Fn(usize) -> bool,
) -> Vec<Line<'static>> {
    let slot_width = 11usize;
    let per_row = (max_width.saturating_sub(2) / slot_width).max(1);
    let mut lines = Vec::new();

    for (row_idx, chunk) in cards.chunks(per_row).enumerate() {
        let mut spans = vec![Span::raw("  ")];
        for (offset, card) in chunk.iter().enumerate() {
            let idx = row_idx * per_row + offset;
            let key = key_fn(idx);
            let selected = is_selected(idx);
            let card_str = format!("{card:>3}");
            let token = if selected {
                format!("*[{key}] {card_str}*")
            } else {
                format!(" [{key}] {card_str} ")
            };
            let style = if selected { SELECTED } else { BRIGHT };
            spans.push(Span::styled(token, style));
            spans.push(Span::raw("  "));
        }
        lines.push(Line::from(spans));
    }

    lines
}

fn render_preview(frame: &mut Frame<'_>, area: Rect, session: &GameSession) {
    let st = session.state();
    let block = Block::default()
        .borders(Borders::TOP | Borders::BOTTOM)
        .border_style(DIM);

    let line = match st.match_status() {
        MatchStatus::PlayerWon => Line::from(vec![
            Span::styled(" > MATCH COMPLETE :: ", VALID),
            Span::styled(
                format!("PLAYER WINS {}-{} ", st.player_score(), st.wolf_score()),
                VALID.add_modifier(Modifier::BOLD),
            ),
            Span::styled(" [Enter/n: new match | F1: setup]", DIM),
        ]),
        MatchStatus::WolfWon => Line::from(vec![
            Span::styled(" > MATCH COMPLETE :: ", INVALID),
            Span::styled(
                format!("WOLF WINS {}-{} ", st.wolf_score(), st.player_score()),
                INVALID.add_modifier(Modifier::BOLD),
            ),
            Span::styled(" [Enter/n: new match | F1: setup]", DIM),
        ]),
        MatchStatus::InProgress => match st.round_status() {
            RoundStatus::PlayerWon { points } => Line::from(vec![
                Span::styled(
                    format!(
                        " > ROUND {:02} CLEAR :: PLAYER +{points} ",
                        st.round_number()
                    ),
                    VALID.add_modifier(Modifier::BOLD),
                ),
                Span::styled(" [Enter/n: next round]", DIM),
            ]),
            RoundStatus::WolfWon {
                points,
                forced_fold,
            } => {
                let reason = if forced_fold { "NO MOVES" } else { "FOLDED" };
                Line::from(vec![
                    Span::styled(
                        format!(
                            " > ROUND {:02} {reason} :: WOLF +{points} ",
                            st.round_number()
                        ),
                        INVALID.add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(" [Enter/n: next round]", DIM),
                ])
            }
            RoundStatus::InProgress => match session.preview() {
                SelectionPreview::Empty => Line::from(vec![
                    Span::styled(" > ", DIM),
                    Span::styled(
                        format!(
                            "select HAND [q-r] + WOLF [1-9]  (legal moves: {})",
                            st.legal_move_count()
                        ),
                        NORMAL,
                    ),
                ]),
                SelectionPreview::Fold { description, .. } => Line::from(vec![
                    Span::styled(" > ", ACCENT),
                    Span::styled(description, ACCENT.add_modifier(Modifier::BOLD)),
                    Span::styled("   [Enter/Space: confirm | Esc: cancel]", DIM),
                ]),
                SelectionPreview::Valid { description, .. } => Line::from(vec![
                    Span::styled(" > ", VALID),
                    Span::styled(description, VALID.add_modifier(Modifier::BOLD)),
                    Span::styled("   [Enter: commit]", DIM),
                ]),
                SelectionPreview::Invalid { description, .. } => Line::from(vec![
                    Span::styled(" > ", INVALID),
                    Span::styled(description, INVALID),
                    Span::styled("   [Esc: clear]", DIM),
                ]),
            },
        },
    };

    frame.render_widget(Paragraph::new(line).block(block), area);
}

fn render_lower_panes(frame: &mut Frame<'_>, area: Rect, session: &GameSession) {
    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(62), Constraint::Percentage(38)])
        .split(area);

    render_action_log(frame, panes[0], session);
    render_round_ledger(frame, panes[1], session);
}

fn render_action_log(frame: &mut Frame<'_>, area: Rect, session: &GameSession) {
    let block = Block::default()
        .title(Span::styled(" LOG ", DIM))
        .borders(Borders::RIGHT)
        .border_style(DIM);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let max_lines = usize::from(inner.height);
    let log = session.state().action_log();
    let skip = log.len().saturating_sub(max_lines);

    let lines: Vec<Line<'_>> = if log.is_empty() {
        vec![Line::styled("  (no actions yet)", DIM)]
    } else {
        log[skip..]
            .iter()
            .map(|entry| {
                Line::from(vec![
                    Span::styled(format!("  #{:<2} ", entry.step), DIM),
                    Span::styled(entry.summary.clone(), NORMAL),
                ])
            })
            .collect()
    };

    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_round_ledger(frame: &mut Frame<'_>, area: Rect, session: &GameSession) {
    let block = Block::default()
        .title(Span::styled(" LEDGER ", DIM))
        .borders(Borders::NONE);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let max_lines = usize::from(inner.height);
    let history = session.state().round_history();
    let skip = history.len().saturating_sub(max_lines);

    let lines: Vec<Line<'_>> = if history.is_empty() {
        vec![Line::styled("  R--  P:000  W:000", DIM)]
    } else {
        history[skip..]
            .iter()
            .map(|r| {
                let delta = if r.player_delta > 0 {
                    Span::styled(format!("P+{:<2}", r.player_delta), VALID)
                } else {
                    Span::styled(format!("W+{:<2}", r.wolf_delta), INVALID)
                };
                Line::from(vec![
                    Span::styled(format!("  R{:02} ", r.round_number), DIM),
                    delta,
                    Span::styled(
                        format!("  ({:03}:{:03})", r.player_total, r.wolf_total),
                        DIM,
                    ),
                ])
            })
            .collect()
    };

    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_footer(frame: &mut Frame<'_>, area: Rect, session: &GameSession) {
    let fold_tag = if session.selection().is_fold_selected() {
        "[f] fold*"
    } else {
        "[f] fold"
    };
    let undo_tag = if session.state().can_undo() {
        "[u] undo"
    } else {
        "[u] undo(-)"
    };
    let cnt_tag = if session.show_counter() {
        "[c] cnt*"
    } else {
        "[c] cnt"
    };
    let text = format!(
        "[F1] new  [F2] save  [F3] load  [q-r] hand  [1-9] wolf  {fold_tag}  {undo_tag}  {cnt_tag}  [l] stats  [?]  [Q]"
    );
    frame.render_widget(Paragraph::new(Line::styled(text, DIM)), area);
}

fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vertical[1])[1]
}

fn render_new_game_overlay(frame: &mut Frame<'_>, area: Rect, form: &NewGameForm) {
    let popup = centered_rect(72, 56, area);
    frame.render_widget(Clear, popup);

    let block = Block::default()
        .title(Span::styled(" NEW GAME [F1/Esc: cancel] ", ACCENT))
        .borders(Borders::ALL)
        .border_style(ACCENT);

    let diff_marker = if form.focused == NewGameField::Difficulty {
        ">"
    } else {
        " "
    };
    let score_marker = if form.focused == NewGameField::TargetScore {
        ">"
    } else {
        " "
    };
    let seed_marker = if form.focused == NewGameField::Seed {
        ">"
    } else {
        " "
    };

    let mut diff_spans = vec![Span::styled(
        format!(" {diff_marker} Difficulty   : "),
        BRIGHT,
    )];
    for diff in Difficulty::all() {
        let active = form.difficulty == diff;
        let label = format!(" {diff} ");
        diff_spans.push(Span::styled(
            if active {
                format!("[*{label}*]")
            } else {
                format!("[{label}]")
            },
            if active { SELECTED } else { DIM },
        ));
        diff_spans.push(Span::raw(" "));
    }

    let score_val = if form.target_score_input.is_empty() {
        "(100)".to_string()
    } else {
        form.target_score_input.clone()
    };
    let score_cursor = if form.focused == NewGameField::TargetScore {
        "_"
    } else {
        ""
    };

    let seed_val = if form.seed_input.is_empty() {
        "(random)".to_string()
    } else {
        form.seed_input.clone()
    };
    let seed_cursor = if form.focused == NewGameField::Seed {
        "_"
    } else {
        ""
    };

    let lines = vec![
        Line::raw(""),
        Line::from(diff_spans),
        Line::raw(""),
        Line::from(vec![
            Span::styled(format!(" {score_marker} Target Score : "), BRIGHT),
            Span::styled(
                format!("[ {score_val}{score_cursor} ]"),
                if form.focused == NewGameField::TargetScore {
                    ACCENT.add_modifier(Modifier::BOLD)
                } else {
                    NORMAL
                },
            ),
            Span::styled("  (default: 100)", DIM),
        ]),
        Line::raw(""),
        Line::from(vec![
            Span::styled(format!(" {seed_marker} Random Seed  : "), BRIGHT),
            Span::styled(
                format!("[ {seed_val}{seed_cursor} ]"),
                if form.focused == NewGameField::Seed {
                    ACCENT.add_modifier(Modifier::BOLD)
                } else {
                    NORMAL
                },
            ),
            Span::styled("  (empty = random)", DIM),
        ]),
        Line::raw(""),
        Line::styled(
            "   [Tab/Up/Down] field   [Left/Right] difficulty   [Enter] start   [Esc] cancel",
            DIM,
        ),
    ];

    frame.render_widget(
        Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: false }),
        popup,
    );
}

fn render_help_overlay(frame: &mut Frame<'_>, area: Rect) {
    let popup = centered_rect(78, 80, area);
    frame.render_widget(Clear, popup);

    let block = Block::default()
        .title(Span::styled(
            " LOBO :: RULES & KEYS [Esc/?: close] ",
            ACCENT,
        ))
        .borders(Borders::ALL)
        .border_style(ACCENT);

    let lines = vec![
        Line::styled(
            "GOAL: Empty the Wolf's hand. First to target score wins.",
            BRIGHT,
        ),
        Line::raw(""),
        Line::styled(
            "CARDS: Ranks A(1) through 8/9/10 across 5 cosmetic suits (@ # $ % &).",
            NORMAL,
        ),
        Line::raw(""),
        Line::styled("ACTIONS (auto-inferred from selected cards):", ACCENT),
        Line::styled(
            "  PERFECT : 1 HAND == 1 WOLF       -> draw 1 to HAND",
            NORMAL,
        ),
        Line::styled(
            "  SUM     : 2+ HAND sum == 1 WOLF  -> draw 1 to HAND",
            NORMAL,
        ),
        Line::styled(
            "  SPLIT   : 1 HAND == 2+ WOLF sum  -> deal 1 to WOLF",
            NORMAL,
        ),
        Line::styled(
            "  OVER    : 1 HAND > 1 WOLF        -> deal (diff) to WOLF",
            NORMAL,
        ),
        Line::styled(
            "  FOLD    : Stop round             -> Wolf scores its hand",
            NORMAL,
        ),
        Line::raw(""),
        Line::styled("CONTROLS:", ACCENT),
        Line::styled(
            "  F1        new game (difficulty, target score, deterministic seed)",
            NORMAL,
        ),
        Line::styled(
            "  F2 / F3   quick save / quick restore (single slot, instant)",
            NORMAL,
        ),
        Line::styled(
            "  q,w,e,r   toggle HAND cards      1-9,0,a-m  toggle WOLF cards",
            NORMAL,
        ),
        Line::styled(
            "  Enter/Spc commit / next round    Esc/Bksp   clear selection",
            NORMAL,
        ),
        Line::styled(
            "  f fold    u undo (in-round)      c counter  l stats  Q quit",
            NORMAL,
        ),
    ];

    frame.render_widget(
        Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: false }),
        popup,
    );
}

fn render_ledger_overlay(frame: &mut Frame<'_>, area: Rect, session: &GameSession) {
    let popup = centered_rect(76, 74, area);
    frame.render_widget(Clear, popup);

    let ledger = session.ledger();
    let block = Block::default()
        .title(Span::styled(
            " PERSISTENT LEDGER & STATS [Esc/l: close] ",
            ACCENT,
        ))
        .borders(Borders::ALL)
        .border_style(ACCENT);

    let mut lines = vec![
        Line::from(vec![
            Span::styled("  Matches : ", DIM),
            Span::styled(
                format!(
                    "{} played | {} won | {} lost ({:.1}%)",
                    ledger.matches_played,
                    ledger.matches_won,
                    ledger.matches_lost,
                    ledger.win_rate_pct()
                ),
                BRIGHT,
            ),
        ]),
        Line::from(vec![
            Span::styled("  Rounds  : ", DIM),
            Span::styled(
                format!(
                    "{} played | {} won | {} lost | best round: {}",
                    ledger.rounds_played,
                    ledger.rounds_won,
                    ledger.rounds_lost,
                    ledger.best_round_score
                ),
                NORMAL,
            ),
        ]),
        Line::from(vec![
            Span::styled("  Streaks : ", DIM),
            Span::styled(
                format!(
                    "current {} | best {}",
                    ledger.current_win_streak, ledger.best_win_streak
                ),
                NORMAL,
            ),
        ]),
        Line::raw(""),
        Line::styled("  RECENT MATCHES:", ACCENT),
    ];

    if ledger.recent_matches.is_empty() {
        lines.push(Line::styled("    (no completed matches recorded yet)", DIM));
    } else {
        for rec in ledger.recent_matches.iter().take(10) {
            let outcome = if rec.player_won {
                Span::styled("WIN ", VALID)
            } else {
                Span::styled("LOSS", INVALID)
            };
            let mut flags = String::new();
            if rec.used_undo {
                flags.push_str(" [u]");
            }
            if rec.used_counter {
                flags.push_str(" [c]");
            }
            lines.push(Line::from(vec![
                Span::raw("    "),
                outcome,
                Span::styled(
                    format!(
                        "  P:{:03} - W:{:03} (/{}) {:<6} seed:{} ({:02}r){flags}",
                        rec.player_score,
                        rec.wolf_score,
                        rec.target_score,
                        rec.difficulty.label(),
                        rec.seed,
                        rec.rounds
                    ),
                    NORMAL,
                ),
            ]));
        }
    }

    frame.render_widget(Paragraph::new(lines).block(block), popup);
}

#[cfg(test)]
mod tests {
    use lobo_core::card::{Card, Deck, Difficulty, Rank, Suit};
    use lobo_core::engine::{GameConfig, MatchState};
    use lobo_core::input::KeyCommand;
    use lobo_core::ledger::MemoryStorage;
    use rand::SeedableRng;
    use rand::rngs::StdRng;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    fn c(v: u8, suit: Suit) -> Card {
        Card::new(Rank::new(v).unwrap(), suit)
    }

    fn render_to_string(session: &GameSession) -> String {
        let backend = TestBackend::new(104, 28);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| draw(f, session)).unwrap();

        let buf = terminal.backend().buffer();
        let mut out = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn renders_suit_glyphs_ace_and_current_seed_in_stealth_view() {
        let cfg = GameConfig::new(Difficulty::Hard, 100, 482_917_351);
        let deck = Deck::from_piles(
            Difficulty::Hard,
            vec![c(2, Suit::At), c(5, Suit::Ampersand)],
            vec![c(9, Suit::Hash)],
            1,
        );
        let state = MatchState::from_custom_round(
            vec![
                c(1, Suit::At),
                c(9, Suit::Hash),
                c(10, Suit::Dollar),
                c(8, Suit::Percent),
            ],
            vec![c(10, Suit::At), c(5, Suit::Ampersand)],
            deck,
            cfg,
        );
        let session = GameSession::from_state(state, Box::new(MemoryStorage::default()));

        let screen = render_to_string(&session);
        assert!(screen.contains("seed 482917351"));
        assert!(screen.contains("@A"));
        assert!(screen.contains("#9"));
        assert!(screen.contains("$10"));
        assert!(screen.contains("%8"));
        assert!(screen.contains("&5"));
        assert!(!screen.contains("CARD TRACKER"));
    }

    #[test]
    fn f1_new_game_overlay_and_quicksave_notice_render_cleanly() {
        let mut rng = StdRng::seed_from_u64(2);
        let mut session = GameSession::new(&mut rng, Box::new(MemoryStorage::default()));

        session.handle_key(KeyCommand::F2, &mut rng);
        let saved_screen = render_to_string(&session);
        assert!(saved_screen.contains("quicksaved"));

        session.handle_key(KeyCommand::F1, &mut rng);
        let new_game_screen = render_to_string(&session);
        assert!(new_game_screen.contains("NEW GAME"));
        assert!(new_game_screen.contains("Difficulty"));
        assert!(new_game_screen.contains("Target Score"));
        assert!(new_game_screen.contains("Random Seed"));
        assert!(new_game_screen.contains("(random)"));
    }
}
