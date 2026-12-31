//! How commands ask: drawn questions where the terminal can do it, else lines.

use std::io::{self, Read};

use murmur_proto::{Failure, Secret};

use super::MAX_PASSWORD;
use crate::{
    CliError, Env,
    prompt::{Field, Menu, Offer, Rule, Screen, choose, edit, secret, yes_no},
};

/// Bounds memory. The daemon has its own, lower limit for messages.
const MAX_INPUT: u64 = 8 * 1024 * 1024;
const TRIES: usize = 3;
/// The daemon decides. This only tells while somebody types.
const LEAST_PASSWORD: usize = 10;

fn input(error: io::Error) -> CliError {
    CliError::Input(error.to_string())
}

fn terminal_error(error: io::Error) -> CliError {
    CliError::Terminal(error.to_string())
}

/// The answer to a drawn question.
fn drawn<T>(answer: io::Result<Option<T>>) -> Result<T, CliError> {
    answer.map_err(terminal_error)?.ok_or(CliError::Interrupted)
}

impl Env {
    pub fn can_ask(&self) -> bool {
        self.ask.is_some() && !self.json
    }

    /// The terminal, if questions can be drawn on it.
    fn screen(&mut self) -> Option<Box<dyn Screen>> {
        if !self.draws() {
            return None;
        }
        self.talk.rest();
        self.ask.as_mut()?.screen()
    }

    /// Asks for a line, or fails and names the flag to use instead.
    pub fn ask_line(
        &mut self,
        prompt: &str,
        what: &'static str,
        flag: &'static str,
    ) -> Result<String, CliError> {
        if let Some(mut screen) = self.screen() {
            let field = Field {
                question: prompt,
                start: "",
                check: &|_| Ok(()),
            };
            return drawn(edit(screen.as_mut(), &self.err_look(), &field));
        }
        self.talk.rest();
        match &mut self.ask {
            Some(ask) if !self.json => ask
                .line(prompt)
                .map_err(terminal_error)?
                .ok_or(CliError::Interrupted),
            _ => Err(CliError::NeedsInput { what, flag }),
        }
    }

    /// Asks for a text that `check` accepts, with a first one to change. Empty
    /// takes that one where nothing can be drawn.
    pub fn ask_checked(
        &mut self,
        (question, start): (&str, &str),
        check: &dyn Fn(&str) -> Result<(), Failure>,
        what: &'static str,
        flag: &'static str,
    ) -> Result<String, CliError> {
        if let Some(mut screen) = self.screen() {
            let check = |text: &str| {
                check(text)
                    .map_err(|failure| format!("{}. To fix it, {}.", failure.message, failure.fix))
            };
            let field = Field {
                question,
                start,
                check: &check,
            };
            return drawn(edit(screen.as_mut(), &self.err_look(), &field));
        }
        let shown = match start {
            "" => String::new(),
            start => format!(" [{start}]"),
        };
        loop {
            let mut answer = self.ask_line(&format!("{question}{shown}: "), what, flag)?;
            if answer.is_empty() {
                start.clone_into(&mut answer);
            }
            match check(&answer) {
                Ok(()) => return Ok(answer),
                Err(failure) => self.warn(&failure),
            }
        }
    }

    /// Asks for one of several, and returns its place.
    pub fn choose(
        &mut self,
        question: &str,
        offers: &[Offer],
        flag: &'static str,
    ) -> Result<usize, CliError> {
        let places = self.choose_from(question, offers, false, flag)?;
        places.first().copied().ok_or(CliError::Interrupted)
    }

    /// Asks for some of several if `several`, else for one.
    pub fn choose_from(
        &mut self,
        question: &str,
        offers: &[Offer],
        several: bool,
        flag: &'static str,
    ) -> Result<Vec<usize>, CliError> {
        if let Some(mut screen) = self.screen() {
            let menu = Menu {
                question,
                offers,
                several,
            };
            return drawn(choose(screen.as_mut(), &self.err_look(), &menu));
        }
        for (index, offer) in offers.iter().enumerate() {
            let mut text = format!("  {}  {}", index + 1, offer.label);
            if !offer.about.is_empty() {
                text += &format!("\n     {}", offer.about);
            }
            self.note(&text);
        }
        self.numbers(question, offers.len(), several, flag)
    }

    /// Asks for numbers from 1, and returns places from 0.
    fn numbers(
        &mut self,
        question: &str,
        count: usize,
        several: bool,
        flag: &'static str,
    ) -> Result<Vec<usize>, CliError> {
        let how = if several { ", such as 1 3" } else { "" };
        loop {
            let prompt = format!("{question} [1-{count}{how}] ");
            let answer = self.ask_line(&prompt, "a choice", flag)?;
            let words = answer.split([' ', ',']).filter(|word| !word.is_empty());
            let place = |word: &str| {
                let number = word.parse::<usize>().ok()?;
                (1..=count).contains(&number).then(|| number - 1)
            };
            match words.map(place).collect::<Option<Vec<_>>>() {
                Some(places) if places.len() == 1 || several && !places.is_empty() => {
                    return Ok(places);
                }
                _ => self.note(&format!("Please type a number from 1 to {count}.")),
            }
        }
    }

    /// Asks a yes or no question. An empty answer takes the default.
    pub fn agree(
        &mut self,
        question: &str,
        default: bool,
        flag: &'static str,
    ) -> Result<bool, CliError> {
        if let Some(mut screen) = self.screen() {
            return drawn(yes_no(screen.as_mut(), &self.err_look(), question, default));
        }
        let choices = if default { "[Y/n]" } else { "[y/N]" };
        loop {
            let prompt = format!("{question} {choices} ");
            let answer = self.ask_line(&prompt, "your confirmation", flag)?;
            match answer.to_lowercase().as_str() {
                "" => return Ok(default),
                "y" | "yes" => return Ok(true),
                "n" | "no" => return Ok(false),
                _ => self.note("Please answer y or n."),
            }
        }
    }

    /// Stops unless the Human agrees to something that cannot be undone.
    pub fn confirm(&mut self, question: &str, yes: bool) -> Result<(), CliError> {
        if yes {
            return Ok(());
        }
        self.confirm_with(question, false)
    }

    /// As `confirm`, with what Enter means.
    pub fn confirm_with(&mut self, question: &str, default: bool) -> Result<(), CliError> {
        match self.agree(question, default, "--yes")? {
            true => Ok(()),
            false => Err(CliError::Declined),
        }
    }

    fn secret(&mut self, prompt: &str, rule: Rule) -> Result<String, CliError> {
        if let Some(mut screen) = self.screen() {
            return drawn(secret(screen.as_mut(), &self.err_look(), prompt, rule));
        }
        self.talk.rest();
        match &mut self.ask {
            Some(ask) if !self.json => ask
                .secret(prompt)
                .map_err(terminal_error)?
                .ok_or(CliError::Interrupted),
            _ => Err(CliError::NeedsInput {
                what: "the murmur password",
                flag: "--password-stdin and pipe it in",
            }),
        }
    }

    /// Asks for the PIN, or returns `None` if nobody can type it. Claude Code
    /// shares its terminal with the commands it runs, so it is never used there.
    pub fn pin(&mut self, prompt: &str) -> Result<Option<Secret>, CliError> {
        self.pin_that(prompt, Rule::Known)
    }

    /// As `pin`, with what it has to be.
    pub fn pin_that(&mut self, prompt: &str, rule: Rule) -> Result<Option<Secret>, CliError> {
        self.talk.rest();
        let look = self.err_look();
        let draws = self.draws();
        let Some(terminal) = &mut self.pin_terminal else {
            return Ok(None);
        };
        if self.json || self.inside_claude {
            return Ok(None);
        }
        if let Some(mut screen) = draws.then(|| terminal.screen()).flatten() {
            let pin = drawn(secret(screen.as_mut(), &look, prompt, rule))?;
            return Ok(Some(Secret(pin)));
        }
        let pin = terminal.secret(prompt).map_err(terminal_error)?;
        pin.map(|pin| Some(Secret(pin)))
            .ok_or(CliError::Interrupted)
    }

    /// Whether somebody can type what nobody may see.
    pub fn can_type(&self) -> bool {
        self.pin_terminal.is_some() && !self.json && !self.inside_claude
    }

    /// The murmur password: from the script that pipes it in, or from a person at a
    /// terminal. `None` if there is neither.
    pub fn human_password(&mut self, prompt: &str) -> Result<Option<Secret>, CliError> {
        match self.is_piped {
            true => self.password(true).map(Some),
            false => self.pin(prompt),
        }
    }

    /// The PIN of the room, which a script writes on the line below the password.
    pub fn human_pin(&mut self) -> Result<Option<Secret>, CliError> {
        if !self.is_piped {
            return self.pin("PIN: ");
        }
        self.password(true)?;
        let pin = self.piped_line()?;
        Ok((!pin.0.is_empty()).then_some(pin))
    }

    /// The next line that a script wrote.
    pub fn piped_line(&mut self) -> Result<Secret, CliError> {
        self.password_line().map(Secret)
    }

    /// Asks for a key of Plane. It is never shown.
    pub fn plane_key(&mut self) -> Result<Secret, CliError> {
        let key = self.secret("Paste the key here, it is not shown: ", Rule::Known)?;
        Ok(Secret(key.trim().into()))
    }

    /// Reads an existing password.
    pub fn password(&mut self, from_stdin: bool) -> Result<Secret, CliError> {
        if let Some(password) = self.piped.as_ref().filter(|_| from_stdin) {
            return Ok(password.clone());
        }
        let password = Secret(match from_stdin {
            true => self.password_line()?,
            false => self.secret("Murmur password: ", Rule::Known)?,
        });
        if password.0.is_empty() {
            return Err(CliError::PasswordMissing);
        }
        if from_stdin {
            self.piped = Some(password.clone());
        }
        Ok(password)
    }

    /// Reads a new password, twice if it is typed.
    pub fn new_password(&mut self, from_stdin: bool) -> Result<Secret, CliError> {
        if from_stdin {
            return self.password(true);
        }
        for _ in 0..TRIES {
            let password = self.secret("New murmur password: ", Rule::New(LEAST_PASSWORD))?;
            if password.is_empty() {
                self.note("The password cannot be empty.");
                continue;
            }
            let again = Rule::Again(&password);
            if self.secret("Repeat the password: ", again)? == password {
                return Ok(Secret(password));
            }
            self.note("The passwords are different. Please try again.");
        }
        Err(CliError::PasswordMismatch)
    }

    fn password_line(&mut self) -> Result<String, CliError> {
        // One byte at a time, so nothing after the first line is taken.
        let mut line = Vec::new();
        let mut byte = [0];
        while self.stdin.read(&mut byte).map_err(input)? == 1 {
            match byte[0] {
                b'\n' => break,
                _ if line.len() >= MAX_PASSWORD => {
                    return Err(CliError::Input("the password is too long".into()));
                }
                byte => line.push(byte),
            }
        }
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        String::from_utf8(line)
            .map_err(|_| CliError::Input("the password is not valid UTF-8 text".into()))
    }

    /// Reads a whole text, telling a person at a terminal how to finish.
    pub fn read_text(&mut self) -> Result<String, CliError> {
        if self.can_ask() {
            let key = if cfg!(windows) {
                "Ctrl+Z and Enter"
            } else {
                "Ctrl+D"
            };
            self.note(&format!(
                "Type the text, then press {key} on an empty line."
            ));
        }
        let mut bytes = Vec::new();
        (&mut self.stdin)
            .take(MAX_INPUT + 1)
            .read_to_end(&mut bytes)
            .map_err(input)?;
        if bytes.len() as u64 > MAX_INPUT {
            return Err(CliError::Input("it is larger than 8 MiB".into()));
        }
        String::from_utf8(bytes).map_err(|_| CliError::Input("it is not valid UTF-8 text".into()))
    }
}
