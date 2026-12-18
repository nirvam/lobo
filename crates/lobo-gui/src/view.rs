use gpui::{
    App, Context, FocusHandle, Focusable, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, StatefulInteractiveElement, Styled, Window, div, px, rgb,
    rgba,
};
use lobo_core::card::{Difficulty, Rank};
use lobo_core::engine::{MatchStatus, ROUNDS_PER_SHUFFLE, RoundStatus};
use lobo_core::input::{
    GameSession, NewGameField, NewGameForm, Overlay, SelectionPreview, SessionOutcome,
    player_key_label, wolf_key_label,
};
use rand::rng;

use crate::keys::translate_keystroke;

const BG_MAIN: u32 = 0x0011_1316;
const BG_PANEL: u32 = 0x0016_191e;
const BG_CARD: u32 = 0x001a_1e24;
const BG_SELECTED: u32 = 0x00d7_af5f;
const BORDER_DIM: u32 = 0x002a_3038;
const FG_DIM: u32 = 0x0067_707c;
const FG_NORMAL: u32 = 0x00a9_b1b8;
const FG_BRIGHT: u32 = 0x00d6_dce2;
const FG_SELECTED: u32 = 0x0011_1316;
const FG_VALID: u32 = 0x0087_af87;
const FG_INVALID: u32 = 0x00af_5f5f;
const FG_ACCENT: u32 = 0x00d7_af5f;
const FG_TOP: u32 = 0x007a_a2b8;

#[cfg(target_family = "wasm")]
const FONT_FAMILY: &str = "JetBrains Mono NL";
#[cfg(not(target_family = "wasm"))]
const FONT_FAMILY: &str = "monospace";

pub struct LoboView {
    session: GameSession,
    focus_handle: FocusHandle,
}

impl LoboView {
    pub fn new(session: GameSession, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        Self {
            session,
            focus_handle,
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cmd) = translate_keystroke(&event.keystroke) {
            if event.is_held
                && !(matches!(self.session.overlay(), Overlay::NewGame(_))
                    && matches!(cmd, lobo_core::input::KeyCommand::Backspace))
            {
                return;
            }
            let mut thread_rng = rng();
            if self.session.handle_key(cmd, &mut thread_rng) == SessionOutcome::Quit {
                #[cfg(not(target_family = "wasm"))]
                {
                    cx.quit();
                    return;
                }
            }
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn render_header(&self) -> impl IntoElement {
        let st = self.session.state();
        let left = format!(
            "lobo :: {} :: seed {} :: rnd {:02} [{}/{}]",
            st.difficulty(),
            st.seed(),
            st.round_number(),
            st.deck().rounds_since_shuffle(),
            ROUNDS_PER_SHUFFLE
        );
        let target = st.target_score();
        let p_color = if st.player_score() >= st.wolf_score() {
            FG_VALID
        } else {
            FG_NORMAL
        };
        let w_color = if st.wolf_score() > st.player_score() {
            FG_INVALID
        } else {
            FG_NORMAL
        };

        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .pb_2()
            .border_b_1()
            .border_color(rgb(BORDER_DIM))
            .child(div().text_color(rgb(FG_NORMAL)).child(left))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(
                        div()
                            .text_color(rgb(p_color))
                            .child(format!("P: {:03}", st.player_score())),
                    )
                    .child(div().text_color(rgb(FG_DIM)).child("|"))
                    .child(
                        div()
                            .text_color(rgb(w_color))
                            .child(format!("W: {:03}", st.wolf_score())),
                    )
                    .child(div().text_color(rgb(FG_DIM)).child(format!("(/{target})"))),
            )
    }

    fn render_wolf_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let st = self.session.state();
        let title = format!(
            "WOLF [{}] (sum {})",
            st.wolf_hand().len(),
            st.wolf_hand_sum()
        );

        let cards_row = if st.wolf_hand().is_empty() {
            div().text_color(rgb(FG_VALID)).px_1().child("(empty)")
        } else {
            let mut row = div().flex().flex_row().flex_wrap().gap_2();
            for (idx, card) in st.wolf_hand().iter().enumerate() {
                let selected = self.session.selection().is_wolf_selected(idx);
                let key = wolf_key_label(idx);
                let card_str = format!("{card:>3}");
                let label = if selected {
                    format!("*[{key}] {card_str}*")
                } else {
                    format!(" [{key}] {card_str} ")
                };
                row = row.child(
                    div()
                        .id(("wolf-card", idx))
                        .px_2()
                        .py_1()
                        .border_1()
                        .border_color(rgb(if selected { BG_SELECTED } else { BORDER_DIM }))
                        .bg(rgb(if selected { BG_SELECTED } else { BG_CARD }))
                        .text_color(rgb(if selected { FG_SELECTED } else { FG_BRIGHT }))
                        .font_weight(if selected {
                            FontWeight::BOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _ev, _window, cx| {
                            this.session.toggle_wolf_card(idx);
                            cx.notify();
                        }))
                        .child(label),
                );
            }
            row
        };

        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .border_1()
            .border_color(rgb(BORDER_DIM))
            .bg(rgb(BG_PANEL))
            .child(div().text_color(rgb(FG_DIM)).text_xs().child(title))
            .child(cards_row)
    }

    fn render_deck_strip(&self) -> impl IntoElement {
        let deck = self.session.state().deck();
        let top_text = deck
            .top_card()
            .map_or_else(|| "---".to_string(), |c| format!("{c:>3}"));

        let mut strip = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .px_2()
            .py_1()
            .child(
                div()
                    .text_color(rgb(FG_NORMAL))
                    .child(format!("DECK [{:02}]", deck.draw_len())),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(div().text_color(rgb(FG_DIM)).child("top:"))
                    .child(
                        div()
                            .text_color(rgb(FG_TOP))
                            .font_weight(FontWeight::BOLD)
                            .child(format!("[ {top_text} ]")),
                    ),
            );

        if self.session.show_counter() {
            strip = strip.child(
                div()
                    .text_color(rgb(FG_DIM))
                    .child(format!("discard: [{:02}]", deck.discard_len())),
            );
        }

        if let Some(notice) = self.session.notice() {
            strip = strip.child(
                div()
                    .text_color(rgb(FG_ACCENT))
                    .child(format!(":: {notice}")),
            );
        }

        strip
    }

    fn render_counter_panel(&self) -> impl IntoElement {
        let deck = self.session.state().deck();
        let discarded = deck.rank_counts_discarded();
        let unseen = deck.rank_counts_unseen_in_draw();
        let ranks = Rank::for_difficulty(deck.difficulty());

        let mut header = String::from("rank:");
        let mut seen_row = String::from("seen:");
        let mut left_row = String::from("left:");
        for rank in ranks {
            use std::fmt::Write;
            let _ = write!(header, " {rank:>2}");
            let _ = write!(seen_row, " {:>2}", discarded[rank.index()]);
            let _ = write!(left_row, " {:>2}", unseen[rank.index()]);
        }

        div()
            .flex()
            .flex_col()
            .gap_1()
            .px_2()
            .py_1()
            .border_1()
            .border_color(rgb(BORDER_DIM))
            .bg(rgb(BG_PANEL))
            .text_xs()
            .child(div().text_color(rgb(FG_DIM)).child(header))
            .child(div().text_color(rgb(FG_NORMAL)).child(seen_row))
            .child(div().text_color(rgb(FG_ACCENT)).child(left_row))
    }

    fn render_player_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let st = self.session.state();
        let title = format!(
            "HAND [{}] (sum {})",
            st.player_hand().len(),
            st.player_hand_sum()
        );

        let cards_row = if st.player_hand().is_empty() {
            div().text_color(rgb(FG_DIM)).px_1().child("(empty)")
        } else {
            let mut row = div().flex().flex_row().flex_wrap().gap_2();
            for (idx, card) in st.player_hand().iter().enumerate() {
                let selected = self.session.selection().is_player_selected(idx);
                let key = player_key_label(idx);
                let card_str = format!("{card:>3}");
                let label = if selected {
                    format!("*[{key}] {card_str}*")
                } else {
                    format!(" [{key}] {card_str} ")
                };
                row = row.child(
                    div()
                        .id(("player-card", idx))
                        .px_2()
                        .py_1()
                        .border_1()
                        .border_color(rgb(if selected { BG_SELECTED } else { BORDER_DIM }))
                        .bg(rgb(if selected { BG_SELECTED } else { BG_CARD }))
                        .text_color(rgb(if selected { FG_SELECTED } else { FG_BRIGHT }))
                        .font_weight(if selected {
                            FontWeight::BOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _ev, _window, cx| {
                            this.session.toggle_player_card(idx);
                            cx.notify();
                        }))
                        .child(label),
                );
            }
            row
        };

        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .border_1()
            .border_color(rgb(BORDER_DIM))
            .bg(rgb(BG_PANEL))
            .child(div().text_color(rgb(FG_BRIGHT)).text_xs().child(title))
            .child(cards_row)
    }

    fn preview_status_text(&self) -> (String, u32, &'static str) {
        let st = self.session.state();

        match st.match_status() {
            MatchStatus::PlayerWon => (
                format!(
                    "> MATCH COMPLETE :: PLAYER WINS {}-{}",
                    st.player_score(),
                    st.wolf_score()
                ),
                FG_VALID,
                "[new]",
            ),
            MatchStatus::WolfWon => (
                format!(
                    "> MATCH COMPLETE :: WOLF WINS {}-{}",
                    st.wolf_score(),
                    st.player_score()
                ),
                FG_INVALID,
                "[new]",
            ),
            MatchStatus::InProgress => match st.round_status() {
                RoundStatus::PlayerWon { points } => (
                    format!("> ROUND {:02} CLEAR :: PLAYER +{points}", st.round_number()),
                    FG_VALID,
                    "[next]",
                ),
                RoundStatus::WolfWon {
                    points,
                    forced_fold,
                } => {
                    let reason = if forced_fold { "NO MOVES" } else { "FOLDED" };
                    (
                        format!(
                            "> ROUND {:02} {reason} :: WOLF +{points}",
                            st.round_number()
                        ),
                        FG_INVALID,
                        "[next]",
                    )
                }
                RoundStatus::InProgress => match self.session.preview() {
                    SelectionPreview::Empty => (
                        format!(
                            "> select HAND [q-r] + WOLF [1-9]  (legal moves: {})",
                            st.legal_move_count()
                        ),
                        FG_NORMAL,
                        "[ok]",
                    ),
                    SelectionPreview::Fold { description, .. } => {
                        (format!("> {description}"), FG_ACCENT, "[ok]")
                    }
                    SelectionPreview::Valid { description, .. } => {
                        (format!("> {description}"), FG_VALID, "[ok]")
                    }
                    SelectionPreview::Invalid { description, .. } => {
                        (format!("> {description}"), FG_INVALID, "[ok]")
                    }
                },
            },
        }
    }

    fn action_btn(
        id: &'static str,
        label: &'static str,
        color: u32,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self) + 'static,
    ) -> impl IntoElement {
        div()
            .id(id)
            .px_1()
            .text_color(rgb(color))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _ev, _window, cx| {
                action(this);
                cx.notify();
            }))
            .child(label)
    }

    fn render_action_buttons(
        &self,
        commit_label: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let st = self.session.state();
        let in_progress = st.round_status() == RoundStatus::InProgress;
        let fold_selected = self.session.selection().is_fold_selected();
        let commit_color = match (in_progress, self.session.preview()) {
            (false, _) | (true, SelectionPreview::Valid { .. }) => FG_VALID,
            (true, SelectionPreview::Fold { .. }) => FG_ACCENT,
            (true, SelectionPreview::Empty | SelectionPreview::Invalid { .. }) => FG_DIM,
        };
        let (fold_label, fold_color) = match (in_progress, fold_selected) {
            (true, true) => ("[f:fold*]", FG_ACCENT),
            (true, false) => ("[f:fold]", FG_INVALID),
            (false, _) => ("[f:fold]", FG_DIM),
        };
        let undo_color = if st.can_undo() { FG_ACCENT } else { FG_DIM };
        let cnt_color = if self.session.show_counter() {
            FG_ACCENT
        } else {
            FG_DIM
        };

        div()
            .flex()
            .flex_row()
            .gap_1()
            .text_xs()
            .child(Self::action_btn(
                "btn-commit",
                commit_label,
                commit_color,
                cx,
                |this| {
                    let mut thread_rng = rng();
                    this.session.commit_or_advance(&mut thread_rng);
                },
            ))
            .child(Self::action_btn(
                "btn-fold",
                fold_label,
                fold_color,
                cx,
                |this| this.session.toggle_fold(),
            ))
            .child(Self::action_btn(
                "btn-undo",
                "[u:undo]",
                undo_color,
                cx,
                |this| this.session.undo(),
            ))
            .child(Self::action_btn(
                "btn-new",
                "[F1:new]",
                FG_DIM,
                cx,
                |this| {
                    this.session.toggle_new_game_panel();
                },
            ))
            .child(Self::action_btn(
                "btn-save",
                "[F2:save]",
                FG_DIM,
                cx,
                |this| this.session.quick_save(),
            ))
            .child(Self::action_btn(
                "btn-load",
                "[F3:load]",
                FG_DIM,
                cx,
                |this| this.session.quick_restore(),
            ))
            .child(Self::action_btn(
                "btn-cnt",
                "[c:cnt]",
                cnt_color,
                cx,
                |this| {
                    this.session.toggle_counter();
                },
            ))
            .child(Self::action_btn(
                "btn-stats",
                "[l:stats]",
                FG_DIM,
                cx,
                |this| this.session.toggle_ledger(),
            ))
            .child(Self::action_btn("btn-help", "[?]", FG_DIM, cx, |this| {
                this.session.toggle_help();
            }))
    }

    fn render_preview_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (text, color, commit_label) = self.preview_status_text();

        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2()
            .py_1()
            .border_t_1()
            .border_b_1()
            .border_color(rgb(BORDER_DIM))
            .child(div().text_color(rgb(color)).child(text))
            .child(self.render_action_buttons(commit_label, cx))
    }

    fn render_lower_panes(&self) -> impl IntoElement {
        let st = self.session.state();

        let mut log_col = div()
            .flex()
            .flex_col()
            .flex_1()
            .gap_1()
            .p_2()
            .border_r_1()
            .border_color(rgb(BORDER_DIM))
            .child(div().text_color(rgb(FG_DIM)).text_xs().child("LOG"));

        let log = st.action_log();
        if log.is_empty() {
            log_col = log_col.child(
                div()
                    .text_color(rgb(FG_DIM))
                    .text_xs()
                    .child("(no actions yet)"),
            );
        } else {
            let skip = log.len().saturating_sub(10);
            for entry in &log[skip..] {
                log_col = log_col.child(
                    div()
                        .text_color(rgb(FG_NORMAL))
                        .text_xs()
                        .child(format!("#{:<2} {}", entry.step, entry.summary)),
                );
            }
        }

        let mut ledger_col = div()
            .flex()
            .flex_col()
            .w(px(260.0))
            .gap_1()
            .p_2()
            .child(div().text_color(rgb(FG_DIM)).text_xs().child("LEDGER"));

        let history = st.round_history();
        if history.is_empty() {
            ledger_col = ledger_col.child(
                div()
                    .text_color(rgb(FG_DIM))
                    .text_xs()
                    .child("R--  P:000  W:000"),
            );
        } else {
            let skip = history.len().saturating_sub(10);
            for round in &history[skip..] {
                let (delta, color) = if round.player_delta > 0 {
                    (format!("P+{:<2}", round.player_delta), FG_VALID)
                } else {
                    (format!("W+{:<2}", round.wolf_delta), FG_INVALID)
                };
                ledger_col = ledger_col.child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .text_xs()
                        .child(
                            div()
                                .text_color(rgb(FG_DIM))
                                .child(format!("R{:02}", round.round_number)),
                        )
                        .child(div().text_color(rgb(color)).child(delta))
                        .child(div().text_color(rgb(FG_DIM)).child(format!(
                            "({:03}:{:03})",
                            round.player_total, round.wolf_total
                        ))),
                );
            }
        }

        div()
            .flex()
            .flex_row()
            .flex_1()
            .w_full()
            .border_1()
            .border_color(rgb(BORDER_DIM))
            .bg(rgb(BG_PANEL))
            .child(log_col)
            .child(ledger_col)
    }

    fn render_footer() -> impl IntoElement {
        div()
            .w_full()
            .pt_1()
            .text_xs()
            .text_color(rgb(FG_DIM))
            .child("[F1] new  [F2] save  [F3] load  [q-r] hand  [1-9] wolf  [Enter] ok  [f] fold  [u] undo  [c] cnt  [l] stats  [?]  [Q]")
    }

    fn render_overlay(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let modal = match self.session.overlay() {
            Overlay::None => return div(),
            Overlay::Help => Self::render_help_modal(cx),
            Overlay::Ledger => self.render_ledger_modal(cx),
            Overlay::NewGame(form) => Self::render_new_game_modal(form, cx),
        };

        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x090b_0ecc))
            .child(modal)
    }

    fn modal_shell(
        title: &'static str,
        close_id: &'static str,
        close_label: &'static str,
        width: f32,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .w(px(width))
            .p_3()
            .border_1()
            .border_color(rgb(FG_ACCENT))
            .bg(rgb(BG_MAIN))
            .text_xs()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .pb_1()
                    .border_b_1()
                    .border_color(rgb(BORDER_DIM))
                    .child(div().text_color(rgb(FG_ACCENT)).child(title))
                    .child(Self::action_btn(
                        close_id,
                        close_label,
                        FG_DIM,
                        cx,
                        |this| this.session.close_overlay(),
                    )),
            )
    }

    fn render_difficulty_row(form: &NewGameForm, cx: &mut Context<Self>) -> gpui::Div {
        let focused = form.focused == NewGameField::Difficulty;
        let mut row = div().flex().flex_row().items_center().gap_2().child(
            div()
                .w(px(140.0))
                .text_color(rgb(if focused { FG_ACCENT } else { FG_BRIGHT }))
                .child(format!("{} Difficulty:", if focused { ">" } else { " " })),
        );

        for (i, diff) in Difficulty::all().into_iter().enumerate() {
            let active = form.difficulty == diff;
            row = row.child(
                div()
                    .id(("diff-opt", i))
                    .px_2()
                    .py_1()
                    .border_1()
                    .border_color(rgb(if active { BG_SELECTED } else { BORDER_DIM }))
                    .bg(rgb(if active { BG_SELECTED } else { BG_CARD }))
                    .text_color(rgb(if active { FG_SELECTED } else { FG_NORMAL }))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                        this.session.new_game_set_difficulty(diff);
                        cx.notify();
                    }))
                    .child(diff.to_string()),
            );
        }
        row
    }

    #[allow(clippy::too_many_arguments)]
    fn render_form_input_row(
        id: &'static str,
        label: &'static str,
        value: &str,
        placeholder: &'static str,
        hint: &'static str,
        field: NewGameField,
        focused: bool,
        box_width: f32,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let display = if value.is_empty() {
            if focused {
                "_".to_string()
            } else {
                placeholder.to_string()
            }
        } else if focused {
            format!("{value}_")
        } else {
            value.to_string()
        };

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                div()
                    .w(px(140.0))
                    .text_color(rgb(if focused { FG_ACCENT } else { FG_BRIGHT }))
                    .child(format!("{} {label}:", if focused { ">" } else { " " })),
            )
            .child(
                div()
                    .id(id)
                    .w(px(box_width))
                    .px_2()
                    .py_1()
                    .border_1()
                    .border_color(rgb(if focused { FG_ACCENT } else { BORDER_DIM }))
                    .bg(rgb(BG_CARD))
                    .text_color(rgb(if value.is_empty() && !focused {
                        FG_DIM
                    } else {
                        FG_BRIGHT
                    }))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                        this.session.new_game_set_focus(field);
                        cx.notify();
                    }))
                    .child(display),
            )
            .child(div().text_color(rgb(FG_DIM)).child(hint))
    }

    fn render_new_game_modal(form: &NewGameForm, cx: &mut Context<Self>) -> gpui::Div {
        Self::modal_shell(
            "NEW GAME [F1]",
            "close-new-game",
            "[Esc: cancel]",
            580.0,
            cx,
        )
        .gap_3()
        .child(Self::render_difficulty_row(form, cx))
        .child(Self::render_form_input_row(
            "input-target-score",
            "Target Score",
            &form.target_score_input,
            "(100)",
            "(default: 100)",
            NewGameField::TargetScore,
            form.focused == NewGameField::TargetScore,
            140.0,
            cx,
        ))
        .child(Self::render_form_input_row(
            "input-seed",
            "Random Seed",
            &form.seed_input,
            "(random)",
            "(empty = random)",
            NewGameField::Seed,
            form.focused == NewGameField::Seed,
            220.0,
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .pt_2()
                .border_t_1()
                .border_color(rgb(BORDER_DIM))
                .child(
                    div()
                        .text_color(rgb(FG_DIM))
                        .child("[Tab/Up/Down] field  [Left/Right] diff"),
                )
                .child(
                    div()
                        .id("btn-start-new-game")
                        .px_2()
                        .py_1()
                        .border_1()
                        .border_color(rgb(FG_VALID))
                        .text_color(rgb(FG_VALID))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _ev, _window, cx| {
                            let mut thread_rng = rng();
                            this.session.submit_new_game(&mut thread_rng);
                            cx.notify();
                        }))
                        .child("[Enter: start game]"),
                ),
        )
    }

    fn render_help_modal(cx: &mut Context<Self>) -> gpui::Div {
        let lines = [
            "GOAL: Empty the Wolf's hand. First to target score wins.",
            "CARDS: Ranks A(1)..8/9/10 across 5 cosmetic ASCII suits (@ # $ % &).",
            "",
            "ACTIONS (auto-inferred from selected cards):",
            "  PERFECT : 1 HAND == 1 WOLF       -> draw 1 to HAND",
            "  SUM     : 2+ HAND sum == 1 WOLF  -> draw 1 to HAND",
            "  SPLIT   : 1 HAND == 2+ WOLF sum  -> deal 1 to WOLF",
            "  OVER    : 1 HAND > 1 WOLF        -> deal (diff) to WOLF",
            "  FOLD    : Stop round             -> Wolf scores its hand",
            "",
            "CONTROLS:",
            "  F1        new game (difficulty, target score, deterministic seed)",
            "  F2 / F3   quick save / quick restore (single slot, instant)",
            "  q,w,e,r   toggle HAND cards      1-9,0,a-m  toggle WOLF cards",
            "  Enter/Spc commit / next round    Esc/Bksp   clear selection",
            "  f fold    u undo (in-round)      c counter  l stats  Q quit",
        ];

        let mut body = div().flex().flex_col().gap_1().text_xs();
        for line in lines {
            body = body.child(div().text_color(rgb(FG_NORMAL)).child(line));
        }

        Self::modal_shell(
            "LOBO :: RULES & KEYS",
            "close-help",
            "[Esc: close]",
            640.0,
            cx,
        )
        .child(body)
    }

    fn render_ledger_modal(&self, cx: &mut Context<Self>) -> gpui::Div {
        let ledger = self.session.ledger();
        let mut body = div()
            .flex()
            .flex_col()
            .gap_1()
            .text_xs()
            .child(div().text_color(rgb(FG_BRIGHT)).child(format!(
                "Matches : {} played | {} won | {} lost ({:.1}%)",
                ledger.matches_played,
                ledger.matches_won,
                ledger.matches_lost,
                ledger.win_rate_pct()
            )))
            .child(div().text_color(rgb(FG_NORMAL)).child(format!(
                "Rounds  : {} played | {} won | {} lost | best round: {}",
                ledger.rounds_played,
                ledger.rounds_won,
                ledger.rounds_lost,
                ledger.best_round_score
            )))
            .child(div().text_color(rgb(FG_NORMAL)).child(format!(
                "Streaks : current {} | best {}",
                ledger.current_win_streak, ledger.best_win_streak
            )))
            .child(
                div()
                    .pt_2()
                    .text_color(rgb(FG_ACCENT))
                    .child("RECENT MATCHES:"),
            );

        if ledger.recent_matches.is_empty() {
            body = body.child(
                div()
                    .text_color(rgb(FG_DIM))
                    .child("  (no completed matches recorded yet)"),
            );
        } else {
            for rec in ledger.recent_matches.iter().take(10) {
                let (tag, color) = if rec.player_won {
                    ("WIN ", FG_VALID)
                } else {
                    ("LOSS", FG_INVALID)
                };
                let mut flags = String::new();
                if rec.used_undo {
                    flags.push_str(" [u]");
                }
                if rec.used_counter {
                    flags.push_str(" [c]");
                }
                body = body.child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(div().text_color(rgb(color)).child(format!("  {tag}")))
                        .child(div().text_color(rgb(FG_NORMAL)).child(format!(
                            "P:{:03} - W:{:03} (/{}) {:<6} seed:{} ({:02}r){flags}",
                            rec.player_score,
                            rec.wolf_score,
                            rec.target_score,
                            rec.difficulty.label(),
                            rec.seed,
                            rec.rounds
                        ))),
                );
            }
        }

        Self::modal_shell(
            "PERSISTENT LEDGER & STATS",
            "close-ledger",
            "[Esc: close]",
            640.0,
            cx,
        )
        .child(body)
    }
}

impl Focusable for LoboView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for LoboView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .gap_2()
            .p_3()
            .bg(rgb(BG_MAIN))
            .text_color(rgb(FG_NORMAL))
            .text_sm()
            .font_family(FONT_FAMILY)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .child(self.render_header())
            .child(self.render_wolf_panel(cx))
            .child(self.render_deck_strip());

        if self.session.show_counter() {
            root = root.child(self.render_counter_panel());
        }

        root = root
            .child(self.render_player_panel(cx))
            .child(self.render_preview_bar(cx))
            .child(self.render_lower_panes())
            .child(Self::render_footer());

        if *self.session.overlay() != Overlay::None {
            root = root.child(self.render_overlay(cx));
        }

        root
    }
}
