//! What Windows asks of a screen saver, from its command line:
//! `/s` run, `/p HWND` draw into the small preview window, `/c` (or nothing)
//! settings, `/c:HWND` over that window. Case does not matter, `-` works as well as `/`, and the handle
//! may follow a space, a colon or nothing.

#[derive(Debug, PartialEq)]
pub enum Mode {
    Screen,
    Preview(isize),
    /// Over this window, if one is given.
    Settings(Option<isize>),
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Mode, String> {
    let mut args = args.into_iter();
    let Some(first) = args.next() else { return Ok(Mode::Settings(None)) };
    let first = first.trim().to_ascii_lowercase();
    let flag = first.trim_start_matches(['/', '-']);
    let mut letters = flag.chars();
    let Some(letter) = letters.next() else { return Ok(Mode::Settings(None)) };
    match letter {
        's' => Ok(Mode::Screen),
        'c' | 'p' | 'l' => {
            let rest = letters.as_str().trim_start_matches([':', ' ']);
            let handle = if rest.is_empty() { args.next().unwrap_or_default() } else { rest.to_string() };
            let handle = handle.trim().trim_start_matches(':');
            let window = handle.parse::<u64>().map(|h| h as isize);
            if letter == 'c' {
                return Ok(Mode::Settings(window.ok()));
            }
            window.map(Mode::Preview).map_err(|_| format!("no window handle after {first}: {handle:?}"))
        }
        _ => Err(format!("unknown argument {first}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Mode, String> {
        super::parse(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn modes() {
        assert_eq!(parse(&[]), Ok(Mode::Settings(None)));
        assert_eq!(parse(&["/c"]), Ok(Mode::Settings(None)));
        assert_eq!(parse(&["/C:1234"]), Ok(Mode::Settings(Some(1234))));
        assert_eq!(parse(&["/s"]), Ok(Mode::Screen));
        assert_eq!(parse(&["-S"]), Ok(Mode::Screen));
    }

    #[test]
    fn preview_handle_in_any_style() {
        assert_eq!(parse(&["/p", "655622"]), Ok(Mode::Preview(655622)));
        assert_eq!(parse(&["/p:655622"]), Ok(Mode::Preview(655622)));
        assert_eq!(parse(&["/P655622"]), Ok(Mode::Preview(655622)));
        assert_eq!(parse(&["/p", ":655622"]), Ok(Mode::Preview(655622)));
        assert_eq!(parse(&["/p:18446744073709551615"]), Ok(Mode::Preview(-1)));
    }

    #[test]
    fn rejects_the_rest() {
        assert!(parse(&["/p"]).is_err());
        assert!(parse(&["/p", "window"]).is_err());
        assert!(parse(&["/x"]).is_err());
    }
}
