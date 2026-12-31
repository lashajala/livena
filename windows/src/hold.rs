//! Decides from key presses when voice typing starts and ends: hold the key, speak, let go. The key stays usable for
//! normal shortcuts: another key pressed together with it means that this is not voice typing.

/// Shorter presses, and shortcuts, do not turn the microphone on.
pub const HOLD: f64 = 0.35;
/// A click or a turn of the wheel this soon (s) belongs to the key, as in Ctrl + click. Later it is only a mouse that was
/// touched while someone speaks, and must not throw away what they said.
const MOUSE: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Start,
    Finish,
    Cancel,
    /// It was a short press or a shortcut after all; nothing had started.
    Tap,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Idle,
    /// Down since then, alone so far.
    Waiting(f64),
    /// Down since then.
    Speaking(f64),
    /// Part of a shortcut: ignored until it is let go.
    Shortcut,
}

pub struct Hold {
    key: u32,
    state: State,
    others: Vec<u32>, // other keys that are down
}

impl Hold {
    pub fn new(key: u32) -> Hold {
        Hold { key, state: State::Idle, others: Vec::new() }
    }

    /// A new key to hold. Ends what the old one had started.
    pub fn set_key(&mut self, key: u32) -> Option<Action> {
        self.key = key;
        let was = std::mem::replace(&mut self.state, State::Idle);
        matches!(was, State::Speaking(_)).then_some(Action::Cancel)
    }

    /// A mouse button or the wheel.
    pub fn mouse(&mut self, now: f64) -> Option<Action> {
        match self.state {
            State::Waiting(_) => {
                self.state = State::Shortcut;
                Some(Action::Tap)
            }
            State::Speaking(since) if now - since < MOUSE => {
                self.state = State::Shortcut;
                Some(Action::Cancel)
            }
            _ => None,
        }
    }

    /// Keys that repeat while held come as `down` again.
    pub fn event(&mut self, key: u32, down: bool, now: f64) -> Option<Action> {
        if key != self.key {
            self.others.retain(|k| *k != key);
            if !down {
                return None;
            }
            // Every key-up can be missed (a locked screen, a program with more rights), so never remember many.
            if self.others.len() == 8 {
                self.others.remove(0);
            }
            self.others.push(key);
            let was = self.state;
            if was != State::Idle {
                self.state = State::Shortcut;
            }
            return match was {
                State::Speaking(_) => Some(Action::Cancel),
                State::Waiting(_) => Some(Action::Tap),
                _ => None,
            };
        }
        match (down, self.state) {
            (true, State::Idle) => {
                self.state = State::Waiting(now);
                None
            }
            (true, _) => None,
            (false, was) => {
                self.state = State::Idle;
                self.others.clear();
                match was {
                    State::Speaking(_) => Some(Action::Finish),
                    State::Waiting(_) => Some(Action::Tap),
                    _ => None,
                }
            }
        }
    }

    /// Call when `wait` says so. `is_down` asks the system whether a key is really down.
    pub fn tick(&mut self, now: f64, is_down: impl Fn(u32) -> bool) -> Option<Action> {
        match self.state {
            State::Waiting(since) if now - since >= HOLD => {
                self.others.retain(|k| is_down(*k));
                let alone = self.others.is_empty() && is_down(self.key);
                self.state = if alone { State::Speaking(since) } else { State::Shortcut };
                if !is_down(self.key) {
                    self.state = State::Idle;
                }
                Some(if alone { Action::Start } else { Action::Tap })
            }
            // The key-up was missed.
            State::Speaking(_) if !is_down(self.key) => {
                self.state = State::Idle;
                Some(Action::Finish)
            }
            State::Shortcut if !is_down(self.key) => {
                self.state = State::Idle;
                None
            }
            _ => None,
        }
    }

    /// How long until `tick` has something to do (s); None: only after a key press.
    pub fn wait(&self, now: f64) -> Option<f64> {
        match self.state {
            State::Idle => None,
            State::Waiting(since) => Some((since + HOLD - now).max(0.0)),
            State::Speaking(_) | State::Shortcut => Some(0.2),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: u32 = 0xA3;
    const C: u32 = 0x43;
    const SHIFT: u32 = 0xA0;

    #[test]
    fn hold_speak_let_go() {
        let mut h = Hold::new(CTRL);
        assert_eq!(h.event(CTRL, true, 0.0), None);
        assert_eq!(h.tick(0.1, |_| true), None);
        assert_eq!(h.event(CTRL, true, 0.2), None); // repeats
        assert_eq!(h.tick(HOLD, |k| k == CTRL), Some(Action::Start));
        assert_eq!(h.event(CTRL, true, 0.5), None);
        assert_eq!(h.event(CTRL, false, 3.0), Some(Action::Finish));
        assert_eq!(h.wait(3.0), None);
    }

    #[test]
    fn a_short_press_is_a_tap() {
        let mut h = Hold::new(CTRL);
        h.event(CTRL, true, 0.0);
        assert_eq!(h.event(CTRL, false, 0.1), Some(Action::Tap));
        assert_eq!(h.tick(0.4, |_| false), None);
    }

    #[test]
    fn ctrl_and_the_mouse_is_a_shortcut() {
        let mut h = Hold::new(CTRL);
        h.event(CTRL, true, 0.0);
        assert_eq!(h.mouse(0.2), Some(Action::Tap));
        assert_eq!(h.tick(0.5, |k| k == CTRL), None);
        h.event(CTRL, false, 0.6);
        h.event(CTRL, true, 1.0);
        assert_eq!(h.tick(1.4, |k| k == CTRL), Some(Action::Start));
        assert_eq!(h.mouse(2.0), Some(Action::Cancel));
        assert_eq!(h.event(CTRL, false, 2.1), None);
        assert_eq!(h.mouse(2.2), None);
    }

    #[test]
    fn the_mouse_does_not_stop_someone_who_speaks() {
        let mut h = Hold::new(CTRL);
        h.event(CTRL, true, 0.0);
        h.tick(0.4, |k| k == CTRL);
        assert_eq!(h.mouse(5.0), None);
        assert_eq!(h.event(CTRL, false, 6.0), Some(Action::Finish));
    }

    #[test]
    fn a_shortcut_stays_a_shortcut() {
        let mut h = Hold::new(CTRL);
        h.event(CTRL, true, 0.0);
        assert_eq!(h.event(C, true, 0.1), Some(Action::Tap));
        assert_eq!(h.event(C, false, 0.15), None);
        assert_eq!(h.tick(0.5, |k| k == CTRL), None); // still held after Ctrl + C
        assert_eq!(h.event(CTRL, false, 1.0), None);
        // and the next hold works
        h.event(CTRL, true, 2.0);
        assert_eq!(h.tick(2.4, |k| k == CTRL), Some(Action::Start));
    }

    #[test]
    fn another_key_while_speaking_cancels() {
        let mut h = Hold::new(CTRL);
        h.event(CTRL, true, 0.0);
        h.tick(0.4, |k| k == CTRL);
        assert_eq!(h.event(C, true, 1.0), Some(Action::Cancel));
        assert_eq!(h.event(CTRL, false, 1.5), None);
    }

    #[test]
    fn with_shift_already_down_it_is_a_shortcut() {
        let mut h = Hold::new(CTRL);
        h.event(SHIFT, true, 0.0);
        h.event(CTRL, true, 0.1);
        assert_eq!(h.tick(0.5, |_| true), Some(Action::Tap));
    }

    #[test]
    fn a_key_whose_release_was_missed_does_not_block() {
        let mut h = Hold::new(CTRL);
        h.event(SHIFT, true, 0.0); // its key-up never came
        h.event(CTRL, true, 9.0);
        assert_eq!(h.tick(9.4, |k| k == CTRL), Some(Action::Start));
        assert_eq!(h.tick(9.6, |_| false), Some(Action::Finish)); // and this one's neither
    }

    #[test]
    fn a_new_key_ends_the_old_one() {
        let mut h = Hold::new(CTRL);
        h.event(CTRL, true, 0.0);
        h.tick(0.4, |k| k == CTRL);
        assert_eq!(h.set_key(SHIFT), Some(Action::Cancel));
        assert_eq!(h.event(CTRL, false, 1.0), None);
    }
}
