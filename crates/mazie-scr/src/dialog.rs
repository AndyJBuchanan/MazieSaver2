//! The settings dialog. What the settings mean, their defaults and what is wrong with
//! them are in `mazie_render::Settings`: this only shows them. Laid out here instead of
//! in a resource file, in dialog units, which follow the size of the text.

use crate::host::{log, version, wide};
use mazie_render::{LONGEST, Often, SPEEDS, Settings, Style};
use std::path::PathBuf;
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    BST_CHECKED, CheckDlgButton, ICC_BAR_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, IsDlgButtonChecked,
    TBM_SETPOS, TBM_SETRANGEMAX, TBM_SETRANGEMIN, TBS_AUTOTICKS,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// Left out of windows-sys, or in a part of it with little else of use here.
const TBM_GETPOS: u32 = WM_USER;
const EM_LIMITTEXT: u32 = 0xc5;
const SS_ETCHEDHORZ: u32 = 0x10;
const DS_SHELLFONT: i32 = DS_SETFONT | DS_FIXEDSYS;

// ---- where they are kept: %LOCALAPPDATA%\MazieSaver2\settings.txt ----

fn path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("MazieSaver2").join("settings.txt"))
}

/// The defaults, if none are saved.
pub fn load() -> Settings {
    let text = path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    Settings::parse(&text)
}

fn save(settings: &Settings) -> Result<(), String> {
    let path = path().ok_or("LOCALAPPDATA is not set")?;
    let folder = path.parent().expect("it has a file name");
    std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&path, settings.text())).map_err(|e| e.to_string())
}

// ---- the controls ----

const DEFAULTS: i32 = 3;
const SPEED: i32 = 10;
const LONGEST_ROUND: i32 = 11;
const SEED: i32 = 12;
/// Then one for each kind of solve.
const SOLVE: i32 = 20;
const ANIMATED: i32 = 30;
const INSTANT: i32 = 31;
const HEDGES: i32 = 40;
/// Then ten numbers for each style, of which these are the parts.
const STYLES: i32 = 100;
const FLAT: i32 = 0;
const SOLID: i32 = 1;
const FOLLOW: i32 = 2;
const OFTEN: i32 = 3;

fn style_id(style: usize, part: i32) -> i32 {
    STYLES + 10 * style as i32 + part
}

const LIMITS: [&str; LONGEST.len()] = ["No limit", "1 minute", "2 minutes", "5 minutes"];

fn capital(name: &str) -> String {
    name[..1].to_uppercase() + &name[1..]
}

/// A dialog in the form Windows reads from memory: `DLGTEMPLATE`, then an item for
/// each control, in 16-bit words.
struct Template {
    words: Vec<u16>,
    items: u16,
}

/// Where the count of items is.
const COUNT: usize = 4;

impl Template {
    fn new(title: &str, width: i16, height: i16) -> Template {
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | (DS_MODALFRAME | DS_CENTER | DS_SHELLFONT) as u32;
        let mut template = Template { words: Vec::new(), items: 0 };
        template.long(style);
        template.long(0);
        // The count, the place and size, no menu, and the usual window class.
        template.words.extend([0, 0, 0, width as u16, height as u16, 0, 0]);
        template.text(title);
        template.words.push(8);
        template.text("MS Shell Dlg");
        template
    }

    fn long(&mut self, value: u32) {
        self.words.extend([value as u16, (value >> 16) as u16]);
    }

    fn text(&mut self, text: &str) {
        self.words.extend(wide(text));
    }

    fn item(&mut self, class: &str, id: i32, text: &str, style: u32, [x, y, width, height]: [i16; 4]) {
        // Each starts on a multiple of four bytes.
        if self.words.len() % 2 == 1 {
            self.words.push(0);
        }
        self.long(WS_CHILD | WS_VISIBLE | style);
        self.long(0);
        self.words.extend([x as u16, y as u16, width as u16, height as u16, id as u16]);
        self.text(class);
        self.text(text);
        self.words.push(0);
        self.items += 1;
    }

    fn label(&mut self, text: &str, x: i16, y: i16, width: i16) {
        self.item("STATIC", -1, text, 0, [x, y, width, 9]);
    }

    fn tick(&mut self, id: i32, text: &str, x: i16, y: i16, width: i16) {
        self.item("BUTTON", id, text, WS_TABSTOP | BS_AUTOCHECKBOX as u32, [x, y, width, 10]);
    }

    fn list(&mut self, id: i32, x: i16, y: i16) {
        // The height is that of the list when open.
        self.item("COMBOBOX", id, "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32, [x, y, 62, 80]);
    }

    fn button(&mut self, id: i32, text: &str, x: i16, y: i16, style: i32) {
        self.item("BUTTON", id, text, WS_TABSTOP | style as u32, [x, y, 50, 14]);
    }

    /// In whole 32-bit numbers, so that it starts on a multiple of four bytes.
    fn finish(mut self) -> Vec<u32> {
        self.words[COUNT] = self.items;
        self.words.push(0);
        self.words.chunks_exact(2).map(|w| w[0] as u32 | (w[1] as u32) << 16).collect()
    }
}

fn template() -> Vec<u32> {
    let mut t = Template::new(&format!("MazieSaver2 {} settings", env!("CARGO_PKG_VERSION")), 236, 226);
    let mut y = 8;
    for (i, style) in Style::MAZES.into_iter().enumerate() {
        t.label(&capital(style.name()), 8, y + 2, 46);
        // Pipes are never flat, so always 3D.
        if style != Style::Pipes {
            t.tick(style_id(i, FLAT), "2D", 58, y + 1, 26);
        }
        t.tick(style_id(i, SOLID), "3D", 88, y + 1, 26);
        t.tick(style_id(i, FOLLOW), "Follow", 118, y + 1, 40);
        t.list(style_id(i, OFTEN), 166, y);
        y += 17;
    }
    t.label("Hedges", 8, y + 2, 46);
    t.list(HEDGES, 166, y);
    y += 22;
    t.item("STATIC", -1, "", SS_ETCHEDHORZ, [8, y - 3, 220, 1]);
    y += 3;
    t.label("Solve", 8, y, 46);
    t.tick(SOLVE, "Search", 58, y, 40);
    t.tick(SOLVE + 1, "Route", 102, y, 38);
    t.tick(SOLVE + 2, "Answer only", 144, y, 60);
    y += 15;
    t.label("Build", 8, y, 46);
    t.tick(ANIMATED, "Animated", 58, y, 48);
    t.tick(INSTANT, "Instant", 110, y, 40);
    y += 15;
    t.label("Speed", 8, y, 46);
    t.label("Slow", 58, y, 18);
    t.item("msctls_trackbar32", SPEED, "", WS_TABSTOP | TBS_AUTOTICKS, [76, y - 3, 90, 16]);
    t.label("Fast", 170, y, 20);
    y += 17;
    t.label("Longest round", 8, y + 2, 50);
    t.list(LONGEST_ROUND, 58, y);
    y += 17;
    t.label("Start seed", 8, y + 2, 46);
    let edit = WS_TABSTOP | WS_BORDER | (ES_NUMBER | ES_AUTOHSCROLL) as u32;
    t.item("EDIT", SEED, "", edit, [58, y, 90, 12]);
    t.label("empty for random", 153, y + 2, 76);
    t.button(DEFAULTS, "Defaults", 8, 205, BS_PUSHBUTTON);
    t.button(IDOK, "OK", 124, 205, BS_DEFPUSHBUTTON);
    t.button(IDCANCEL, "Cancel", 178, 205, BS_PUSHBUTTON);
    t.finish()
}

// Each of these only asks things of a window; one that is not there does nothing.

fn send(dialog: HWND, id: i32, message: u32, w: usize, l: isize) -> isize {
    unsafe { SendDlgItemMessageW(dialog, id, message, w, l) }
}

fn set_tick(dialog: HWND, id: i32, on: bool) {
    unsafe { CheckDlgButton(dialog, id, if on { BST_CHECKED } else { 0 }) };
}

fn ticked(dialog: HWND, id: i32) -> bool {
    unsafe { IsDlgButtonChecked(dialog, id) == BST_CHECKED }
}

fn choose(dialog: HWND, id: i32, place: Option<usize>) {
    send(dialog, id, CB_SETCURSEL, place.unwrap_or(0), 0);
}

fn chosen(dialog: HWND, id: i32) -> usize {
    send(dialog, id, CB_GETCURSEL, 0, 0).max(0) as usize
}

fn fill(dialog: HWND, id: i32, choices: impl Iterator<Item = String>) {
    for choice in choices {
        send(dialog, id, CB_ADDSTRING, 0, wide(&choice).as_ptr() as isize);
    }
}

/// Put the choices in the lists, once.
fn prepare(dialog: HWND) {
    for id in (0..Style::MAZES.len()).map(|i| style_id(i, OFTEN)).chain([HEDGES]) {
        fill(dialog, id, Often::ALL.into_iter().map(|o| capital(o.name())));
    }
    fill(dialog, LONGEST_ROUND, LIMITS.into_iter().map(String::from));
    // Its places are counted from 0.
    send(dialog, SPEED, TBM_SETRANGEMIN, 0, 0);
    send(dialog, SPEED, TBM_SETRANGEMAX, 1, (SPEEDS.end() - SPEEDS.start()) as isize);
    // The most digits a seed can have.
    send(dialog, SEED, EM_LIMITTEXT, 20, 0);
}

fn show(dialog: HWND, settings: &Settings) {
    let place = |often: Often| Often::ALL.iter().position(|o| *o == often);
    for (i, look) in settings.looks.iter().enumerate() {
        set_tick(dialog, style_id(i, FLAT), look.flat);
        set_tick(dialog, style_id(i, SOLID), look.solid);
        set_tick(dialog, style_id(i, FOLLOW), look.follow);
        choose(dialog, style_id(i, OFTEN), place(look.often));
    }
    choose(dialog, HEDGES, place(settings.hedges));
    for (i, on) in settings.solves.iter().enumerate() {
        set_tick(dialog, SOLVE + i as i32, *on);
    }
    set_tick(dialog, ANIMATED, settings.animated);
    set_tick(dialog, INSTANT, settings.instant);
    send(dialog, SPEED, TBM_SETPOS, 1, (settings.speed - SPEEDS.start()) as isize);
    choose(dialog, LONGEST_ROUND, LONGEST.iter().position(|m| *m == settings.longest));
    let seed = wide(&settings.seed.map_or(String::new(), |s| s.to_string()));
    unsafe { SetDlgItemTextW(dialog, SEED, seed.as_ptr()) };
    grey(dialog);
}

/// A style that is off has nothing to choose.
fn grey(dialog: HWND) {
    for (i, style) in Style::MAZES.into_iter().enumerate() {
        let on = Often::ALL[chosen(dialog, style_id(i, OFTEN))] != Often::Off;
        for part in [FLAT, SOLID, FOLLOW] {
            let free = on && !(style == Style::Pipes && part == SOLID);
            unsafe { EnableWindow(GetDlgItem(dialog, style_id(i, part)), free as i32) };
        }
    }
}

/// The settings as now shown, or what is wrong with them.
fn read(dialog: HWND) -> Result<Settings, String> {
    let mut settings = Settings::DEFAULT;
    for (i, look) in settings.looks.iter_mut().enumerate() {
        look.flat = ticked(dialog, style_id(i, FLAT));
        look.solid = ticked(dialog, style_id(i, SOLID));
        look.follow = ticked(dialog, style_id(i, FOLLOW));
        look.often = Often::ALL[chosen(dialog, style_id(i, OFTEN))];
    }
    settings.hedges = Often::ALL[chosen(dialog, HEDGES)];
    settings.solves = std::array::from_fn(|i| ticked(dialog, SOLVE + i as i32));
    settings.animated = ticked(dialog, ANIMATED);
    settings.instant = ticked(dialog, INSTANT);
    settings.speed = SPEEDS.start() + send(dialog, SPEED, TBM_GETPOS, 0, 0) as i32;
    settings.longest = LONGEST[chosen(dialog, LONGEST_ROUND)];
    let mut text = [0u16; 32];
    let length = unsafe { GetDlgItemTextW(dialog, SEED, text.as_mut_ptr(), text.len() as i32) };
    let text = String::from_utf16_lossy(&text[..length as usize]);
    settings.seed = match text.trim() {
        "" => None,
        seed => Some(seed.parse().map_err(|_| format!("The start seed is a whole number up to {}, or empty for random.", u64::MAX))?),
    };
    settings.fault().map_or(Ok(settings), Err)
}

/// Save what is shown. What stopped it, if something did.
fn accept(dialog: HWND) -> Result<(), String> {
    let settings = read(dialog)?;
    save(&settings).map_err(|e| format!("The settings could not be saved: {e}"))?;
    log(&format!("settings saved: {}", settings.text()));
    Ok(())
}

unsafe extern "system" fn handle(dialog: HWND, message: u32, w: WPARAM, _: LPARAM) -> isize {
    match message {
        WM_INITDIALOG => {
            prepare(dialog);
            show(dialog, &load());
            1
        }
        WM_COMMAND => {
            let (id, what) = ((w & 0xffff) as i32, (w >> 16) as u32);
            match id {
                IDOK => match accept(dialog) {
                    Ok(()) => unsafe {
                        EndDialog(dialog, 1);
                    },
                    Err(e) => unsafe {
                        MessageBoxW(dialog, wide(&e).as_ptr(), wide("MazieSaver2").as_ptr(), MB_OK | MB_ICONWARNING);
                    },
                },
                IDCANCEL => unsafe {
                    EndDialog(dialog, 0);
                },
                DEFAULTS => show(dialog, &Settings::DEFAULT),
                _ if what == CBN_SELCHANGE => grey(dialog),
                _ => return 0,
            }
            1
        }
        _ => 0,
    }
}

/// Make the slider's window class known.
fn start() {
    let bars = INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_BAR_CLASSES };
    // SAFETY: `bars` is valid for the call.
    unsafe { InitCommonControlsEx(&bars) };
}

/// Show the dialog until it is closed, over `parent` if that is a window.
pub fn run(parent: Option<isize>) {
    let parent = parent.filter(|p| crate::host::window_exists(*p)).unwrap_or(0) as HWND;
    let template = template();
    // SAFETY: the template is laid out as Windows asks, on a multiple of four bytes, and
    // outlives the call.
    let ended = unsafe {
        // Sharp on screens with a scale, and sized for the main one.
        SetProcessDPIAware();
        start();
        DialogBoxIndirectParamW(GetModuleHandleW(std::ptr::null()), template.as_ptr().cast(), parent, Some(handle), 0)
    };
    if ended < 0 {
        let error = std::io::Error::last_os_error();
        log(&format!("the settings could not be shown: {error}"));
        let text = wide(&format!("MazieSaver2 {}\n\nThe settings could not be shown: {error}", version()));
        // SAFETY: both strings end in a zero and outlive the call.
        unsafe { MessageBoxW(parent, text.as_ptr(), wide("MazieSaver2").as_ptr(), MB_OK | MB_ICONWARNING) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The dialog itself, not shown, with settings kept in a folder of the test's own.
    #[test]
    fn the_dialog_shows_and_saves_settings() {
        let folder = std::env::temp_dir().join(format!("mazie-settings-{}", std::process::id()));
        // SAFETY: no other test reads or changes the environment.
        unsafe { std::env::set_var("LOCALAPPDATA", &folder) };
        assert_eq!(load(), Settings::DEFAULT);
        start();
        let template = template();
        let open = || {
            // SAFETY: as in `run`.
            let dialog = unsafe {
                CreateDialogIndirectParamW(GetModuleHandleW(std::ptr::null()), template.as_ptr().cast(), std::ptr::null_mut(), Some(handle), 0)
            };
            assert!(!dialog.is_null(), "{}", std::io::Error::last_os_error());
            dialog
        };
        let dialog = open();
        assert_eq!(read(dialog), Ok(Settings::DEFAULT));
        let other = "walls=3d+often lines=2d+follow+off pipes=3d+rare neon=2d+3d+normal caves=2d+rare \
                     hedges=often solve=route build=instant speed=-3 longest=5 seed=18446744073709551615";
        let other = Settings::parse(other);
        show(dialog, &other);
        assert_eq!(accept(dialog), Ok(()));
        assert_eq!(load(), other);
        // Shown again by a new dialog.
        let second = open();
        assert_eq!(read(second), Ok(other));
        send(second, SEED, WM_SETTEXT, 0, wide("99999999999999999999").as_ptr() as isize);
        assert!(accept(second).unwrap_err().contains("seed"));
        // SAFETY: both are ours.
        unsafe {
            SendMessageW(second, WM_COMMAND, DEFAULTS as usize, 0);
            assert_eq!(read(second), Ok(Settings::DEFAULT));
            set_tick(second, SOLVE, false);
            set_tick(second, SOLVE + 1, false);
            set_tick(second, SOLVE + 2, false);
            assert!(accept(second).is_err());
            DestroyWindow(second);
            DestroyWindow(dialog);
        }
        assert_eq!(load(), other);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
