//! The words and lists the files of KiCad are made of.

/// A word, a text between quotes, or a list of them.
#[derive(Debug, Clone, PartialEq)]
pub enum Sx {
    /// A word, or a number.
    Word(String),
    /// What is between quotes.
    Text(String),
    /// What is between brackets.
    List(Vec<Self>),
}

impl Sx {
    /// Reads a list and all that is in it. `None` for anything else.
    pub fn read(text: &str) -> Option<Self> {
        // Each list that is open, inside the one before.
        let mut open: Vec<Vec<Self>> = Vec::new();
        let mut letters = text.chars().peekable();
        while let Some(letter) = letters.next() {
            let one = match letter {
                letter if letter.is_whitespace() => continue,
                '(' => {
                    open.push(Vec::new());
                    continue;
                }
                ')' => {
                    let list = Self::List(open.pop()?);
                    if open.is_empty() {
                        return letters.all(char::is_whitespace).then_some(list);
                    }
                    list
                }
                '"' => {
                    let mut text = String::new();
                    loop {
                        match letters.next()? {
                            '"' => break,
                            '\\' => text.push(letters.next()?),
                            letter => text.push(letter),
                        }
                    }
                    Self::Text(text)
                }
                letter => {
                    let mut word = String::from(letter);
                    let goes_on = |c: &char| !c.is_whitespace() && !matches!(c, '(' | ')' | '"');
                    while let Some(letter) = letters.next_if(goes_on) {
                        word.push(letter);
                    }
                    Self::Word(word)
                }
            };
            open.last_mut()?.push(one);
        }
        None
    }

    /// What is in a list, with its first word.
    pub fn items(&self) -> &[Self] {
        match self {
            Self::List(items) => items,
            _ => &[],
        }
    }

    /// The first word of a list.
    pub fn head(&self) -> Option<&str> {
        self.text(0)
    }

    /// Every list in it that starts with a word.
    pub fn all<'a>(&'a self, head: &'a str) -> impl Iterator<Item = &'a Self> {
        let items = self.items().iter();
        items.filter(move |item| item.head() == Some(head))
    }

    /// The first of them.
    pub fn get(&self, head: &str) -> Option<&Self> {
        self.items().iter().find(|item| item.head() == Some(head))
    }

    /// The word or text at a place of it.
    pub fn text(&self, n: usize) -> Option<&str> {
        match self.items().get(n)? {
            Self::Word(text) | Self::Text(text) => Some(text),
            Self::List(_) => None,
        }
    }

    /// The number at a place of it.
    pub fn number(&self, n: usize) -> Option<f64> {
        self.text(n)?.parse().ok()
    }

    /// The two after its first word, as the coordinates they are.
    pub fn pair(&self) -> Option<(f64, f64)> {
        Some((self.number(1)?, self.number(2)?))
    }

    /// Every list in it, at any depth, this one first.
    pub fn within(&self) -> Vec<&Self> {
        let mut all = vec![self];
        let mut n = 0;
        while let Some(one) = all.get(n) {
            let inside = one.items().iter();
            all.extend(inside.filter(|item| matches!(item, Self::List(_))));
            n += 1;
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_read_is_what_is_there() {
        let all = Sx::read(r#"(a (at 1.5 -2) "b \"c\" (d)" (e (f g)))"#).unwrap();
        assert_eq!(all.head(), Some("a"));
        assert_eq!(all.get("at").unwrap().pair(), Some((1.5, -2.0)));
        assert_eq!(all.text(2), Some("b \"c\" (d)"));
        assert_eq!(all.within().len(), 4);
        assert_eq!(all.all("e").count(), 1);
        for broken in ["", "a", "(a", "(a \"b)", ")", "(a) b"] {
            assert_eq!(Sx::read(broken), None, "{broken}");
        }
    }
}
