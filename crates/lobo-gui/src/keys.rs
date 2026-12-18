use gpui::Keystroke;
use lobo_core::input::KeyCommand;

pub fn translate_keystroke(ks: &Keystroke) -> Option<KeyCommand> {
    translate_parts(
        ks.key.as_str(),
        ks.key_char.as_deref(),
        ks.modifiers.control,
        ks.modifiers.shift,
    )
}

pub fn translate_parts(
    key: &str,
    key_char: Option<&str>,
    control: bool,
    shift: bool,
) -> Option<KeyCommand> {
    if control && key.eq_ignore_ascii_case("c") {
        return Some(KeyCommand::Quit);
    }

    match key.to_ascii_lowercase().as_str() {
        "enter" => return Some(KeyCommand::Confirm),
        "space" => return Some(KeyCommand::Space),
        "escape" => return Some(KeyCommand::Cancel),
        "backspace" => return Some(KeyCommand::Backspace),
        "tab" => {
            return Some(if shift {
                KeyCommand::BackTab
            } else {
                KeyCommand::Tab
            });
        }
        "up" => return Some(KeyCommand::Up),
        "down" => return Some(KeyCommand::Down),
        "left" => return Some(KeyCommand::Left),
        "right" => return Some(KeyCommand::Right),
        "f1" => return Some(KeyCommand::F1),
        "f2" => return Some(KeyCommand::F2),
        "f3" => return Some(KeyCommand::F3),
        _ => {}
    }

    if let Some(ch_str) = key_char
        && let Some(ch) = single_char(ch_str)
    {
        return Some(match ch {
            ' ' => KeyCommand::Space,
            other => KeyCommand::Char(other),
        });
    }

    if shift && key == "/" {
        return Some(KeyCommand::Char('?'));
    }
    if shift && key == "q" {
        return Some(KeyCommand::Char('Q'));
    }

    single_char(key).map(|ch| {
        if shift && ch == 'q' {
            KeyCommand::Char('Q')
        } else {
            KeyCommand::Char(ch)
        }
    })
}

fn single_char(s: &str) -> Option<char> {
    let mut chars = s.chars();
    let first = chars.next()?;
    if chars.next().is_none() {
        Some(first)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_gpui_keystroke_variants_including_function_and_nav_keys() {
        assert_eq!(
            translate_parts("q", Some("q"), false, false),
            Some(KeyCommand::Char('q'))
        );
        assert_eq!(
            translate_parts("q", Some("Q"), false, true),
            Some(KeyCommand::Char('Q'))
        );
        assert_eq!(
            translate_parts("c", None, true, false),
            Some(KeyCommand::Quit)
        );
        assert_eq!(
            translate_parts("enter", None, false, false),
            Some(KeyCommand::Confirm)
        );
        assert_eq!(
            translate_parts("space", Some(" "), false, false),
            Some(KeyCommand::Space)
        );
        assert_eq!(
            translate_parts("escape", None, false, false),
            Some(KeyCommand::Cancel)
        );
        assert_eq!(
            translate_parts("backspace", None, false, false),
            Some(KeyCommand::Backspace)
        );
        assert_eq!(
            translate_parts("tab", None, false, false),
            Some(KeyCommand::Tab)
        );
        assert_eq!(
            translate_parts("tab", None, false, true),
            Some(KeyCommand::BackTab)
        );
        assert_eq!(
            translate_parts("left", None, false, false),
            Some(KeyCommand::Left)
        );
        assert_eq!(
            translate_parts("f1", None, false, false),
            Some(KeyCommand::F1)
        );
        assert_eq!(
            translate_parts("f2", None, false, false),
            Some(KeyCommand::F2)
        );
        assert_eq!(
            translate_parts("f3", None, false, false),
            Some(KeyCommand::F3)
        );
        assert_eq!(
            translate_parts("F2", None, false, false),
            Some(KeyCommand::F2)
        );
        assert_eq!(
            translate_parts("F3", None, false, false),
            Some(KeyCommand::F3)
        );
        assert_eq!(
            translate_parts("/", Some("?"), false, true),
            Some(KeyCommand::Char('?'))
        );
    }
}
