//! A file that notes the keyboard's own lighting while something else shows, so it
//! outlives the app and the cable. See `Overrides::resume` for how it is read.

use std::path::PathBuf;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use super::overrides::{Original, Originals, STEADY};
use crate::device::Model;
use crate::store;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Note {
    #[serde(flatten)]
    model: Model,
    command: Vec<u8>,
    #[serde(flatten)]
    original: Original,
}

pub struct Notes {
    path: PathBuf,
    list: Vec<Note>,
    written: Option<Instant>,
    problem: Option<String>,
}

impl Notes {
    pub fn load(path: PathBuf) -> Self {
        // A broken file is set aside. What the keyboard shows is all there is to go by then.
        let (list, _) = store::load_or_default(&path);
        Self {
            path,
            list,
            written: None,
            problem: None,
        }
    }

    /// What was overridden on this model of keyboard when it was last noted.
    pub fn of(&self, model: Model) -> Originals {
        let notes = self.list.iter().filter(|note| note.model == model);
        notes
            .map(|note| (note.command.clone(), note.original.clone()))
            .collect()
    }

    /// Why the notes cannot be kept, if so.
    pub fn problem(&self) -> Option<String> {
        self.problem.clone()
    }

    pub fn write(&mut self, model: Model, originals: &Originals, now: Instant) {
        self.list.retain(|note| note.model != model);
        self.list
            .extend(originals.iter().map(|(command, original)| Note {
                model,
                command: command.clone(),
                original: original.clone(),
            }));
        self.written = Some(now);
        self.problem = store::save(&self.path, &self.list).err().map(|error| {
            format!("Your own lighting may be lost if the app ends suddenly: {error:#}")
        });
    }

    /// Writes what is new, if anything.
    pub fn catch_up(&mut self, model: Model, originals: &Originals, now: Instant) {
        if self.of(model) != *originals {
            self.write(model, originals, now);
        }
    }

    /// Writes news that can wait: seldom, however often it changes.
    pub fn follow(&mut self, model: Model, originals: &Originals, now: Instant) {
        if self.written.is_some_and(|at| now - at < STEADY) {
            return;
        }
        match self.problem {
            Some(_) => self.write(model, originals, now),
            None => self.catch_up(model, originals, now),
        }
    }
}
