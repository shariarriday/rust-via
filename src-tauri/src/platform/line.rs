//! Steps waiting for their turn. Windows drops a keyboard hook that takes too long, so a
//! long text is typed a few keys at a time. What the user types meanwhile comes after it.

use std::collections::VecDeque;

use crate::engine::Step;

/// Keys typed in one go.
const FEW: usize = 16;

#[derive(Debug, Default)]
pub struct Line(VecDeque<Step>);

impl Line {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn add(&mut self, steps: Vec<Step>) {
        for step in steps {
            match step {
                Step::Text(text) => {
                    let all: Vec<char> = text.chars().collect();
                    let parts = all.chunks(FEW).map(|few| few.iter().collect());
                    self.0.extend(parts.map(Step::Text));
                }
                step => self.0.push_back(step),
            }
        }
    }

    /// Takes the first few out.
    pub fn take(&mut self) -> Vec<Step> {
        let (mut few, mut keys) = (Vec::new(), 0);
        while let Some(step) = self.0.front() {
            keys += match step {
                Step::Text(text) => text.chars().count(),
                _ => 1,
            };
            if keys > FEW {
                break;
            }
            few.extend(self.0.pop_front());
        }
        few
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Press;
    use crate::keys::Key;

    #[test]
    fn types_a_long_text_in_parts_and_in_order() {
        let key = |press| Step::Key(Key::ENTER, press);
        let mut line = Line::default();
        line.add(vec![key(Press::Up), Step::Text("é".repeat(40))]);
        let first = line.take();
        assert_eq!(first, [key(Press::Up)], "short parts, not cut again");
        // Pressed while the text is still being typed.
        line.add(vec![key(Press::Down)]);
        let mut rest = Vec::new();
        while !line.is_empty() {
            let few = line.take();
            assert!(!few.is_empty());
            rest.extend(few);
        }
        let text = |keys| Step::Text("é".repeat(keys));
        assert_eq!(rest, [text(16), text(16), text(8), key(Press::Down)]);
        assert!(line.take().is_empty());
    }

    #[test]
    fn types_a_few_keys_at_once() {
        let mut line = Line::default();
        let steps = vec![Step::Mask, Step::Text("hello".into()), Step::Mask];
        line.add(steps.clone());
        assert_eq!(line.take(), steps);
        assert!(line.is_empty());
    }
}
