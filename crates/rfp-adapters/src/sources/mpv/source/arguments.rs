//! ProcessStartInfo.Arguments parsing on Unix (.NET 9). Single quotes, shell
//! substitutions and newlines have no special meaning. Only space/tab separate
//! arguments, and double quotes follow the CRT backslash rules.

#[cfg(unix)]
pub(super) fn parse(text: &rfp_core::text::ClrString) -> Vec<rfp_core::text::ClrString> {
    const SPACE: u16 = b' ' as u16;
    const TAB: u16 = b'\t' as u16;
    const SLASH: u16 = b'\\' as u16;
    const QUOTE: u16 = b'"' as u16;
    let mut characters = text.utf16_units().peekable();
    let mut arguments = Vec::new();
    while characters.peek().is_some() {
        while characters.next_if(|c| matches!(*c, SPACE | TAB)).is_some() {}
        if characters.peek().is_none() {
            break;
        }
        let mut argument = Vec::new();
        let mut quoted = false;
        while let Some(&character) = characters.peek() {
            if character == SLASH {
                let mut count = 0;
                while characters.next_if_eq(&SLASH).is_some() {
                    count += 1;
                }
                if characters.peek() == Some(&QUOTE) {
                    argument.extend(std::iter::repeat_n(SLASH, count / 2));
                    if count % 2 != 0 {
                        argument.push(QUOTE);
                        characters.next();
                    }
                } else {
                    argument.extend(std::iter::repeat_n(SLASH, count));
                }
            } else if character == QUOTE {
                characters.next();
                if quoted && characters.next_if_eq(&QUOTE).is_some() {
                    argument.push(QUOTE);
                } else {
                    quoted = !quoted;
                }
            } else if matches!(character, SPACE | TAB) && !quoted {
                break;
            } else {
                argument.push(character);
                characters.next();
            }
        }
        arguments.push(rfp_core::text::ClrString::from_utf16(argument));
    }
    arguments
}
