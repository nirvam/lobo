mod ui;

use std::io;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use lobo_core::input::{GameSession, KeyCommand, SessionOutcome};
use rand::rng;

pub fn translate_key_event(key: KeyEvent) -> Option<KeyCommand> {
    if key.kind != KeyEventKind::Press {
        return None;
    }

    if key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('c' | 'C'))
    {
        return Some(KeyCommand::Quit);
    }

    match key.code {
        KeyCode::Enter => Some(KeyCommand::Confirm),
        KeyCode::Char(' ') => Some(KeyCommand::Space),
        KeyCode::Esc => Some(KeyCommand::Cancel),
        KeyCode::Backspace => Some(KeyCommand::Backspace),
        KeyCode::Tab => Some(KeyCommand::Tab),
        KeyCode::BackTab => Some(KeyCommand::BackTab),
        KeyCode::Up => Some(KeyCommand::Up),
        KeyCode::Down => Some(KeyCommand::Down),
        KeyCode::Left => Some(KeyCommand::Left),
        KeyCode::Right => Some(KeyCommand::Right),
        KeyCode::F(1) => Some(KeyCommand::F1),
        KeyCode::F(5) => Some(KeyCommand::F5),
        KeyCode::F(6) => Some(KeyCommand::F6),
        KeyCode::Char(ch) => Some(KeyCommand::Char(ch)),
        _ => None,
    }
}

fn run_loop(terminal: &mut ratatui::DefaultTerminal) -> io::Result<()> {
    let mut thread_rng = rng();
    let mut session = GameSession::with_default_storage(&mut thread_rng);

    loop {
        terminal.draw(|frame| ui::draw(frame, &session))?;

        if event::poll(Duration::from_millis(250))?
            && let Event::Key(key_event) = event::read()?
            && let Some(cmd) = translate_key_event(key_event)
            && session.handle_key(cmd, &mut thread_rng) == SessionOutcome::Quit
        {
            break;
        }
    }

    Ok(())
}

fn main() -> io::Result<()> {
    let mut terminal = ratatui::init();
    let result = run_loop(&mut terminal);
    ratatui::restore();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, modifiers)
    }

    #[test]
    fn translates_standard_function_and_navigation_keys() {
        assert_eq!(
            translate_key_event(press(KeyCode::Char('q'), KeyModifiers::NONE)),
            Some(KeyCommand::Char('q'))
        );
        assert_eq!(
            translate_key_event(press(KeyCode::Char('Q'), KeyModifiers::SHIFT)),
            Some(KeyCommand::Char('Q'))
        );
        assert_eq!(
            translate_key_event(press(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Some(KeyCommand::Quit)
        );
        assert_eq!(
            translate_key_event(press(KeyCode::Enter, KeyModifiers::NONE)),
            Some(KeyCommand::Confirm)
        );
        assert_eq!(
            translate_key_event(press(KeyCode::Char(' '), KeyModifiers::NONE)),
            Some(KeyCommand::Space)
        );
        assert_eq!(
            translate_key_event(press(KeyCode::Esc, KeyModifiers::NONE)),
            Some(KeyCommand::Cancel)
        );
        assert_eq!(
            translate_key_event(press(KeyCode::Backspace, KeyModifiers::NONE)),
            Some(KeyCommand::Backspace)
        );
        assert_eq!(
            translate_key_event(press(KeyCode::F(1), KeyModifiers::NONE)),
            Some(KeyCommand::F1)
        );
        assert_eq!(
            translate_key_event(press(KeyCode::F(5), KeyModifiers::NONE)),
            Some(KeyCommand::F5)
        );
        assert_eq!(
            translate_key_event(press(KeyCode::F(6), KeyModifiers::NONE)),
            Some(KeyCommand::F6)
        );
        assert_eq!(
            translate_key_event(press(KeyCode::Tab, KeyModifiers::NONE)),
            Some(KeyCommand::Tab)
        );
        assert_eq!(
            translate_key_event(press(KeyCode::Left, KeyModifiers::NONE)),
            Some(KeyCommand::Left)
        );
    }

    #[test]
    fn ignores_key_release_events() {
        let mut ev = press(KeyCode::Char('q'), KeyModifiers::NONE);
        ev.kind = KeyEventKind::Release;
        assert_eq!(translate_key_event(ev), None);
    }
}
