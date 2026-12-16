// iced 0.13 has no composition event. Translate changes to marked text into
// edits at the current insertion point, with one key event per scalar.
use crate::core::{
    keyboard::{self, key, Key},
    Event, SmolStr,
};
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

fn press(ch: Option<char>) -> Event {
    let text = ch.map(|c| SmolStr::new(c.to_string()));
    let key = text
        .clone()
        .map(Key::Character)
        .unwrap_or(Key::Named(key::Named::Backspace));
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        modifiers: keyboard::Modifiers::empty(),
        location: keyboard::Location::Standard,
        text,
    })
}
#[derive(Default)]
pub(super) struct Composition(String);
impl Composition {
    pub(super) fn reset(&mut self) {
        self.0.clear();
    }
    pub(super) fn change(&mut self, new: &str, commit: bool, mut emit: impl FnMut(Event)) {
        let new: String = new.nfc().filter(|c| !c.is_control()).collect();
        let common = self
            .0
            .graphemes(true)
            .zip(new.graphemes(true))
            .take_while(|(x, y)| x == y)
            .count();
        for _ in self.0.graphemes(true).skip(common) {
            emit(press(None));
        }
        for ch in new.graphemes(true).skip(common).flat_map(str::chars) {
            emit(press(Some(ch)));
        }
        if commit {
            self.reset()
        } else {
            self.0 = new
        }
    }
}
