//! Formulas: patterns written as sums, worked out for every LED of every
//! frame. `wave(x * 2 - beat)` is a wave rolling along the lights.
//!
//! A formula gives one number from where an LED is, the time, and what is
//! heard. It is read once into a short list of steps, checked as it is
//! read, and then only does arithmetic: it cannot loop, keep anything, or
//! reach outside the frame, so one from anywhere is safe to play. Whatever
//! goes wrong in the sums (a division by nothing, a root of a negative)
//! counts as 0.

use crate::effect::{hash2, noise2};
use std::f64::consts::TAU;

/// The longest formula, in characters.
pub const MAX_LENGTH: usize = 300;
/// How many values a formula may have waiting at once, and how deep its
/// brackets may go.
const DEPTH: usize = 32;

/// What a formula can ask for, and what each means. In the order of
/// [`Input`]'s fields.
pub const VARIABLES: [(&str, &str); 18] = [
    ("x", "across the lights, 0 at the left to 1 at the right"),
    ("y", "down the lights, 0 at the top to 1 at the bottom"),
    ("r", "distance from the middle, 0 to about 1"),
    ("a", "angle around the middle, 0 to 1 for a whole turn"),
    ("t", "seconds, always rising"),
    ("beat", "beats, always rising: 2.5 is halfway through the third beat"),
    ("bar", "bars of four beats, always rising"),
    ("level", "how loud it is, 0 to 1"),
    ("bass", "the bass, 0 to 1"),
    ("mid", "the mids, 0 to 1"),
    ("high", "the highs, 0 to 1"),
    ("kick", "1 on each beat of the music, then falling to 0"),
    ("hit", "1 on each hit heard, then falling to 0"),
    ("energy", "how big this part of the song is, 0 to 1"),
    ("light", "which light this is: 0, 1, 2 and so on"),
    ("lights", "how many lights there are"),
    ("pi", "3.14159"),
    ("tau", "6.28318, a whole turn for sin and cos"),
];

/// Other names people use for the same things.
const ALIASES: [(&str, &str); 9] = [
    ("time", "t"),
    ("beats", "beat"),
    ("bars", "bar"),
    ("radius", "r"),
    ("angle", "a"),
    ("volume", "level"),
    ("mids", "mid"),
    ("highs", "high"),
    ("treble", "high"),
];

/// The functions there are, how each is written, and what it gives.
pub const FUNCTIONS: [(&str, &str); 27] = [
    (
        "wave(n)",
        "a smooth swing from 0 to 1 and back, once for each whole n; 1 at n = 0",
    ),
    ("tri(n)", "the same with straight sides"),
    ("saw(n)", "climbs from 0 to 1, then drops, once for each whole n"),
    ("pulse(n, w)", "1 for the first part w of each whole n, else 0"),
    ("noise(p)", "smooth random hills, 0 to 1"),
    ("noise(p, q)", "the same over a plane"),
    ("rand(n)", "a random number from 0 to 1 for each whole n"),
    ("near(p, q, w)", "1 where p is q, falling to 0 at a distance of w"),
    ("smoothstep(p, q, n)", "0 below p, 1 above q, smooth between"),
    ("step(p, n)", "1 when n is at least p, else 0"),
    ("mix(p, q, k)", "p when k is 0, q when it is 1"),
    ("clamp(n)", "n kept between 0 and 1"),
    ("clamp(n, p, q)", "n kept between p and q"),
    ("if(c, p, q)", "p where c is not 0, else q"),
    ("sin(n)", "sine, in radians"),
    ("cos(n)", "cosine, in radians"),
    ("abs(n)", "without its sign"),
    ("sign(n)", "-1, 0 or 1"),
    ("floor(n)", "rounded down"),
    ("ceil(n)", "rounded up"),
    ("round(n)", "rounded to the nearest"),
    ("fract(n)", "what is after the point"),
    ("sqrt(n)", "square root"),
    ("exp(n)", "e to the n"),
    ("pow(n, p)", "n to the p; also n ^ p"),
    ("min(p, q)", "the smaller"),
    ("max(p, q)", "the larger"),
];

/// The values a formula reads, in the order of [`VARIABLES`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Input(pub [f64; VARIABLES.len()]);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Number(f64),
    Variable(u8),
    Negate,
    Not,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    Power,
    Less,
    LessEqual,
    Equal,
    And,
    Or,
    /// Picks one of two by a third: condition, then, otherwise.
    Choose,
    Call(Function),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Function {
    Wave,
    Tri,
    Fract,
    Pulse,
    Noise1,
    Noise2,
    Rand,
    Near,
    Smoothstep,
    StepAt,
    Mix,
    Clamp1,
    Clamp3,
    Sin,
    Cos,
    Abs,
    Sign,
    Floor,
    Ceil,
    Round,
    Sqrt,
    Exp,
    Min,
    Max,
}

/// A formula that has been read and is ready to use.
#[derive(Clone, Debug, PartialEq)]
pub struct Formula {
    steps: Vec<Step>,
}

impl Formula {
    /// Reads a formula. What is wrong with one that cannot be read is
    /// said in words for whoever wrote it.
    pub fn read(text: &str) -> Result<Self, String> {
        let length = text.chars().count();
        if length > MAX_LENGTH {
            return Err(format!(
                "a formula can have at most {MAX_LENGTH} characters; this has {length}"
            ));
        }
        let mut reader = Reader {
            words: words(text)?,
            at: 0,
            steps: Vec::new(),
            held: 0,
            nested: 0,
        };
        if reader.words.is_empty() {
            return Err("the formula is empty".into());
        }
        reader.choice()?;
        match reader.words.get(reader.at) {
            None => Ok(Self { steps: reader.steps }),
            Some(Word::Mark(")")) => Err("there is a ) with no ( before it".into()),
            Some(word) => Err(format!(
                "something is missing before {word}: a formula needs + - * / between its parts"
            )),
        }
    }

    /// The formula's value for one LED.
    pub fn value(&self, input: &Input) -> f64 {
        let mut stack = [0.0f64; DEPTH];
        let mut top = 0;
        // Reading a formula made sure it never holds more than `DEPTH`
        // values and never takes one that is not there.
        for step in &self.steps {
            match *step {
                Step::Number(n) => {
                    stack[top] = n;
                    top += 1;
                }
                Step::Variable(i) => {
                    stack[top] = input.0[i as usize];
                    top += 1;
                }
                Step::Negate => stack[top - 1] = -stack[top - 1],
                Step::Not => stack[top - 1] = truth(stack[top - 1] == 0.0),
                Step::Choose => {
                    top -= 2;
                    stack[top - 1] = if stack[top - 1] != 0.0 {
                        stack[top]
                    } else {
                        stack[top + 1]
                    };
                }
                Step::Call(function) => {
                    top -= function.takes() - 1;
                    stack[top - 1] = function.call(&stack[top - 1..]);
                }
                pair => {
                    top -= 1;
                    let (p, q) = (stack[top - 1], stack[top]);
                    stack[top - 1] = match pair {
                        Step::Add => p + q,
                        Step::Subtract => p - q,
                        Step::Multiply => p * q,
                        Step::Divide => p / q,
                        Step::Remainder => p.rem_euclid(q),
                        Step::Power => p.powf(q),
                        Step::Less => truth(p < q),
                        Step::LessEqual => truth(p <= q),
                        Step::Equal => truth((p - q).abs() < 1e-9),
                        Step::And => truth(p != 0.0 && q != 0.0),
                        _ => truth(p != 0.0 || q != 0.0),
                    };
                }
            }
            if !stack[top - 1].is_finite() {
                stack[top - 1] = 0.0;
            }
        }
        stack[0]
    }
}

fn truth(yes: bool) -> f64 {
    if yes { 1.0 } else { 0.0 }
}

/// A whole number as the noise functions take it, wrapping round.
fn whole(n: f64) -> u32 {
    n.floor().rem_euclid(4_294_967_296.0) as u32
}

/// Keeps a place in the noise where a 32-bit number still has room for
/// the part after the point: a tempo left running all day stays smooth.
fn place(n: f64) -> f32 {
    n.rem_euclid(65_536.0) as f32
}

impl Function {
    fn takes(self) -> usize {
        match self {
            Self::Near | Self::Smoothstep | Self::Mix | Self::Clamp3 => 3,
            Self::Pulse | Self::Noise2 | Self::StepAt | Self::Min | Self::Max => 2,
            _ => 1,
        }
    }

    fn call(self, given: &[f64]) -> f64 {
        let n = given[0];
        let q = |i: usize| given[i];
        match self {
            Self::Wave => 0.5 + 0.5 * (n.rem_euclid(1.0) * TAU).cos(),
            Self::Tri => (n.rem_euclid(1.0) * 2.0 - 1.0).abs(),
            Self::Fract => n.rem_euclid(1.0),
            Self::Pulse => truth(n.rem_euclid(1.0) < q(1)),
            Self::Noise1 => noise2(place(n), 0.5) as f64,
            Self::Noise2 => noise2(place(n), place(q(1))) as f64,
            Self::Rand => hash2(whole(n), 77) as f64,
            Self::Near => (1.0 - (n - q(1)).abs() / q(2).abs().max(1e-6)).clamp(0.0, 1.0),
            Self::Smoothstep => {
                let (low, high, n) = (n, q(1), q(2));
                let k = if (high - low).abs() < 1e-9 {
                    truth(n >= low)
                } else {
                    ((n - low) / (high - low)).clamp(0.0, 1.0)
                };
                k * k * (3.0 - 2.0 * k)
            }
            Self::StepAt => truth(q(1) >= n),
            Self::Mix => n + (q(1) - n) * q(2),
            Self::Clamp1 => n.clamp(0.0, 1.0),
            Self::Clamp3 => n.max(q(1).min(q(2))).min(q(1).max(q(2))),
            Self::Sin => n.sin(),
            Self::Cos => n.cos(),
            Self::Abs => n.abs(),
            Self::Sign => truth(n > 0.0) - truth(n < 0.0),
            Self::Floor => n.floor(),
            Self::Ceil => n.ceil(),
            Self::Round => n.round(),
            Self::Sqrt => n.max(0.0).sqrt(),
            Self::Exp => n.exp(),
            Self::Min => n.min(q(1)),
            Self::Max => n.max(q(1)),
        }
    }

    /// The function of a name, for as many values as it was given.
    fn named(name: &str, given: usize) -> Option<Self> {
        let found = match (name, given) {
            ("noise", 1) => Self::Noise1,
            ("noise", 2) => Self::Noise2,
            ("clamp", 1) => Self::Clamp1,
            ("clamp", 3) => Self::Clamp3,
            ("wave", _) => Self::Wave,
            ("tri", _) => Self::Tri,
            ("saw" | "fract", _) => Self::Fract,
            ("pulse", _) => Self::Pulse,
            ("rand", _) => Self::Rand,
            ("near", _) => Self::Near,
            ("smoothstep", _) => Self::Smoothstep,
            ("step", _) => Self::StepAt,
            ("mix", _) => Self::Mix,
            ("sin", _) => Self::Sin,
            ("cos", _) => Self::Cos,
            ("abs", _) => Self::Abs,
            ("sign", _) => Self::Sign,
            ("floor", _) => Self::Floor,
            ("ceil", _) => Self::Ceil,
            ("round", _) => Self::Round,
            ("sqrt", _) => Self::Sqrt,
            ("exp", _) => Self::Exp,
            ("min", _) => Self::Min,
            ("max", _) => Self::Max,
            _ => return None,
        };
        (found.takes() == given).then_some(found)
    }
}

/// The ways a function is written, for saying how it should have been.
fn written(name: &str) -> Vec<&'static str> {
    FUNCTIONS
        .iter()
        .map(|(form, _)| *form)
        .filter(|form| form.split('(').next() == Some(name))
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
enum Word {
    Number(f64),
    Name(String),
    Mark(&'static str),
}

impl std::fmt::Display for Word {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Number(n) => write!(f, "{n}"),
            Self::Name(name) => write!(f, "\"{name}\""),
            Self::Mark(mark) => write!(f, "{mark}"),
        }
    }
}

/// Splits a formula into numbers, names and marks.
fn words(text: &str) -> Result<Vec<Word>, String> {
    // The longer marks first, so "<=" is not read as "<".
    const MARKS: [&str; 21] = [
        "<=", ">=", "==", "!=", "&&", "||", "<", ">", "+", "-", "*", "/", "%", "^", "(", ")", ",", "?", ":", "!", "=",
    ];
    let mut out = Vec::new();
    let mut rest = text.trim_start();
    while let Some(first) = rest.chars().next() {
        let taken = if first.is_ascii_digit() || first == '.' {
            let end = rest
                .find(|c: char| !c.is_ascii_digit() && c != '.')
                .unwrap_or(rest.len());
            let number = &rest[..end];
            let value = number.parse().map_err(|_| format!("{number} is not a number"))?;
            out.push(Word::Number(value));
            end
        } else if first.is_ascii_alphabetic() || first == '_' {
            let end = rest
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(rest.len());
            out.push(Word::Name(rest[..end].to_ascii_lowercase()));
            end
        } else if let Some(mark) = MARKS.iter().find(|m| rest.starts_with(**m)) {
            out.push(Word::Mark(mark));
            mark.len()
        } else {
            return Err(format!("{first:?} means nothing in a formula"));
        };
        rest = rest[taken..].trim_start();
    }
    Ok(out)
}

struct Reader {
    words: Vec<Word>,
    at: usize,
    steps: Vec<Step>,
    /// Values waiting after the steps so far.
    held: usize,
    nested: usize,
}

impl Reader {
    fn take(&mut self, mark: &str) -> bool {
        let found = matches!(self.words.get(self.at), Some(Word::Mark(m)) if *m == mark);
        self.at += usize::from(found);
        found
    }

    /// Takes the first of some marks that comes next.
    fn take_any(&mut self, marks: &[&'static str]) -> Option<&'static str> {
        marks.iter().copied().find(|m| self.take(m))
    }

    /// Notes a step that takes some values and leaves one.
    fn push(&mut self, step: Step, takes: usize) -> Result<(), String> {
        self.held = self.held + 1 - takes;
        if self.held > DEPTH {
            return Err("the formula is too deep: use fewer brackets".into());
        }
        self.steps.push(step);
        Ok(())
    }

    /// `c ? p : q`, or anything below it.
    fn choice(&mut self) -> Result<(), String> {
        self.nested += 1;
        if self.nested > DEPTH {
            return Err("the formula is too deep: use fewer brackets".into());
        }
        self.either()?;
        if self.take("?") {
            self.choice()?;
            if !self.take(":") {
                return Err("a ? needs a : after it, as in x < 0.5 ? 1 : 0".into());
            }
            self.choice()?;
            self.push(Step::Choose, 3)?;
        }
        self.nested -= 1;
        Ok(())
    }

    fn either(&mut self) -> Result<(), String> {
        self.both()?;
        while self.take("||") {
            self.both()?;
            self.push(Step::Or, 2)?;
        }
        Ok(())
    }

    fn both(&mut self) -> Result<(), String> {
        self.compare()?;
        while self.take("&&") {
            self.compare()?;
            self.push(Step::And, 2)?;
        }
        Ok(())
    }

    fn compare(&mut self) -> Result<(), String> {
        self.sum()?;
        while let Some(mark) = self.take_any(&["<=", ">=", "==", "!=", "<", ">", "="]) {
            self.sum()?;
            match mark {
                "<" => self.push(Step::Less, 2)?,
                "<=" => self.push(Step::LessEqual, 2)?,
                "==" | "=" => self.push(Step::Equal, 2)?,
                // The other three are these the other way about.
                _ => {
                    let opposite = match mark {
                        ">" => Step::LessEqual,
                        ">=" => Step::Less,
                        _ => Step::Equal,
                    };
                    self.push(opposite, 2)?;
                    self.push(Step::Not, 1)?;
                }
            }
        }
        Ok(())
    }

    fn sum(&mut self) -> Result<(), String> {
        self.product()?;
        while let Some(mark) = self.take_any(&["+", "-"]) {
            self.product()?;
            self.push(if mark == "+" { Step::Add } else { Step::Subtract }, 2)?;
        }
        Ok(())
    }

    fn product(&mut self) -> Result<(), String> {
        self.signed()?;
        while let Some(mark) = self.take_any(&["*", "/", "%"]) {
            self.signed()?;
            let step = match mark {
                "*" => Step::Multiply,
                "/" => Step::Divide,
                _ => Step::Remainder,
            };
            self.push(step, 2)?;
        }
        Ok(())
    }

    fn signed(&mut self) -> Result<(), String> {
        // Signs are counted, not nested, so a row of them is no depth.
        let mut signs = Vec::new();
        while let Some(mark) = self.take_any(&["-", "+", "!"]) {
            signs.push(mark);
        }
        self.power()?;
        for mark in signs.iter().rev() {
            match *mark {
                "-" => self.push(Step::Negate, 1)?,
                "!" => self.push(Step::Not, 1)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn power(&mut self) -> Result<(), String> {
        self.part()?;
        if self.take("^") {
            self.nested += 1;
            if self.nested > DEPTH {
                return Err("the formula is too deep: use fewer powers".into());
            }
            self.signed()?;
            self.nested -= 1;
            self.push(Step::Power, 2)?;
        }
        Ok(())
    }

    fn part(&mut self) -> Result<(), String> {
        let word = self.words.get(self.at).cloned();
        self.at += 1;
        match word {
            Some(Word::Number(n)) => self.push(Step::Number(n), 0),
            Some(Word::Mark("(")) => {
                self.choice()?;
                self.close()
            }
            Some(Word::Name(name)) if self.take("(") => self.call(&name),
            Some(Word::Name(name)) => {
                let known = ALIASES
                    .iter()
                    .find(|(from, _)| *from == name)
                    .map_or(&*name, |(_, to)| to);
                match VARIABLES.iter().position(|(variable, _)| *variable == known) {
                    Some(i) => self.push(Step::Variable(i as u8), 0),
                    None if !written(&name).is_empty() => {
                        Err(format!("{name} needs brackets: {}", written(&name).join(" or ")))
                    }
                    None => Err(format!(
                        "there is no {name:?}; there are {}",
                        VARIABLES.map(|(variable, _)| variable).join(", ")
                    )),
                }
            }
            Some(word) => Err(format!("a number or a name should come before {word}")),
            None => Err("the formula stops short".into()),
        }
    }

    fn close(&mut self) -> Result<(), String> {
        if self.take(")") {
            Ok(())
        } else {
            Err("a ( has no ) to close it".into())
        }
    }

    fn call(&mut self, name: &str) -> Result<(), String> {
        let mut given = 0;
        if !self.take(")") {
            loop {
                self.choice()?;
                given += 1;
                if !self.take(",") {
                    break;
                }
            }
            self.close()?;
        }
        if name == "if" && given == 3 {
            return self.push(Step::Choose, 3);
        }
        if name == "pow" && given == 2 {
            return self.push(Step::Power, 2);
        }
        match Function::named(name, given) {
            Some(function) => self.push(Step::Call(function), given),
            None if written(name).is_empty() => {
                let mut names: Vec<&str> = FUNCTIONS
                    .iter()
                    .filter_map(|(form, _)| form.split('(').next())
                    .collect();
                names.dedup();
                Err(format!("there is no {name}(); there are {}", names.join(", ")))
            }
            None => Err(format!("{name} is written {}", written(name).join(" or "))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// A formula's value at a place and a beat.
    fn at(text: &str, x: f64, beat: f64) -> f64 {
        let mut input = Input::default();
        for (name, value) in [
            ("x", x),
            ("y", 0.25),
            ("beat", beat),
            ("bass", 0.5),
            ("pi", PI),
            ("tau", TAU),
        ] {
            input.0[VARIABLES.iter().position(|(n, _)| *n == name).unwrap()] = value;
        }
        Formula::read(text)
            .unwrap_or_else(|e| panic!("{text}: {e}"))
            .value(&input)
    }

    #[test]
    fn sums_are_worked_out_in_the_usual_order() {
        for (text, wanted) in [
            ("1 + 2 * 3", 7.0),
            ("(1 + 2) * 3", 9.0),
            ("2 ^ 3 ^ 2", 512.0),
            ("-2 ^ 2", -4.0),
            ("10 - 4 - 3", 3.0),
            ("7 % 4", 3.0),
            ("-1 % 4", 3.0),
            ("1 < 2 && 3 >= 3", 1.0),
            ("1 > 2 || 2 != 2", 0.0),
            ("!0 + !5", 1.0),
            ("x < 0.5 ? 10 : 20", 10.0),
            ("x > 0.5 ? 10 : x > 0.1 ? 20 : 30", 20.0),
            ("if(x == 0.25, 4, 5)", 4.0),
            ("pow(3, 2) + sqrt(16)", 13.0),
            ("clamp(5) + clamp(5, 2, 3) + clamp(-1)", 4.0),
            ("min(1, 2) + max(1, 2)", 3.0),
            ("near(0.5, 0.75, 0.5)", 0.5),
            ("mix(10, 20, 0.5)", 15.0),
            ("smoothstep(0, 1, 0.5) + step(0.5, 0.4)", 0.5),
            ("sin(pi / 2) + cos(tau)", 2.0),
            ("Bass * 2", 1.0),
            (".5 + 1.", 1.5),
        ] {
            assert!(
                (at(text, 0.25, 0.0) - wanted).abs() < 1e-9,
                "{text} = {}",
                at(text, 0.25, 0.0)
            );
        }
    }

    #[test]
    fn the_shapes_that_repeat_do_so_once_a_whole_number() {
        for n in [-3.0, 0.0, 7.0, 100_000.0] {
            assert!((at("wave(beat)", 0.0, n) - 1.0).abs() < 1e-6);
            assert!(at("wave(beat)", 0.0, n + 0.5) < 1e-6);
            assert!((at("tri(beat)", 0.0, n + 0.25) - 0.5).abs() < 1e-6);
            assert!((at("saw(beat)", 0.0, n + 0.75) - 0.75).abs() < 1e-6);
            assert_eq!(at("pulse(beat, 0.3)", 0.0, n + 0.2), 1.0);
            assert_eq!(at("pulse(beat, 0.3)", 0.0, n + 0.4), 0.0);
        }
        // One value for each whole number, and different ones.
        assert_eq!(at("rand(beat)", 0.0, 3.1), at("rand(beat)", 0.0, 3.9));
        assert_ne!(at("rand(beat)", 0.0, 3.0), at("rand(beat)", 0.0, 4.0));
        assert!((0.0..=1.0).contains(&at("noise(beat, x)", 0.3, 12.7)));
    }

    #[test]
    fn what_cannot_be_worked_out_is_nothing_and_never_escapes() {
        for text in [
            "1 / 0",
            "0 / 0",
            "sqrt(-1)",
            "(-1) ^ 0.5",
            "exp(9999)",
            "5 % 0",
            "1 / 0 - 1 / 0",
        ] {
            assert_eq!(at(text, 0.5, 1.0), 0.0, "{text}");
        }
        // It carries on from there.
        assert_eq!(at("1 / 0 + 3", 0.5, 1.0), 3.0);
    }

    #[test]
    fn a_formula_that_cannot_be_read_says_what_is_wrong() {
        for (text, said) in [
            ("", "empty"),
            ("2 x", "missing before \"x\""),
            ("wave(x", "no ) to close"),
            ("wave(x))", "no ( before"),
            ("wave", "needs brackets: wave(n)"),
            ("mix(1, 2)", "mix is written mix(p, q, k)"),
            ("clamp(1, 2)", "clamp(n) or clamp(n, p, q)"),
            ("wobble(x)", "there is no wobble()"),
            ("speed * 2", "there is no \"speed\"; there are x, y"),
            ("x ? 1", "needs a :"),
            ("x + ", "stops short"),
            ("* 2", "should come before *"),
            ("x; y", "';' means nothing"),
            ("1.2.3", "1.2.3 is not a number"),
        ] {
            let error = Formula::read(text).unwrap_err();
            assert!(error.contains(said), "{text}: {error}");
        }
        assert!(Formula::read(&"1+".repeat(200)).unwrap_err().contains("at most 300"));
        // Too deep is refused rather than overflowing anything.
        let deep = format!("{}x{}", "(".repeat(100), ")".repeat(100));
        assert!(Formula::read(&deep).unwrap_err().contains("too deep"));
        let powers = vec!["2"; 100].join("^");
        assert!(Formula::read(&powers).unwrap_err().contains("too deep"));
        let held = format!("{}1{}", "1+(".repeat(60), ")".repeat(60));
        assert!(Formula::read(&held).unwrap_err().contains("too deep"));
        assert!(
            Formula::read(&format!("{}x", "-".repeat(200))).is_ok(),
            "signs are no depth"
        );
    }

    #[test]
    fn everything_the_lists_describe_can_be_used() {
        for (name, _) in VARIABLES {
            assert!(Formula::read(name).is_ok(), "{name}");
        }
        for (form, _) in FUNCTIONS {
            // As described, with numbers for the names.
            let (name, rest) = form.split_once('(').unwrap();
            let given = rest.matches(',').count() + 1;
            let text = format!("{name}({})", vec!["0.5"; given].join(", "));
            assert!(Formula::read(&text).is_ok(), "{text}");
        }
        for (from, to) in ALIASES {
            assert_eq!(Formula::read(from), Formula::read(to));
        }
    }
}
