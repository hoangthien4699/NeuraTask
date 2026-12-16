// Apple Simple Telex can commit the marked word without its delimiter.
// Only restore a literal space from the keyDown handling this commit.
pub(crate) fn commit_text(mut text: String, source: &str, space: bool) -> String {
    if space
        && source.starts_with("com.apple.inputmethod.Vietnamese")
        && !text.is_empty()
        && !text.ends_with(char::is_whitespace)
    {
        text.push(' ');
    }
    text
}
