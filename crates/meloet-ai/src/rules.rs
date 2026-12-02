//! The AI link's writes as rules (`meloet_core::ai::Rule`): pure functions of the song that
//! the core thread runs when their turn comes, each giving back the one edit that core makes
//! one undoable step. What a rule has to tell besides its edit it keeps here, for the tool
//! that asked.

use std::sync::{Arc, Mutex, PoisonError};

use meloet_core::ai::{AiAsk, AiRefusal, Rule, RuleView};
use meloet_model::Edit;

pub mod notes;

/// What a rule told besides its edit.
pub struct Told<T>(Arc<Mutex<Option<T>>>);

impl<T> Told<T> {
    /// What the rule told as it ran; `None` when it has not run, or refused. It is told
    /// before core takes the edit: read it once the answer is `Done`.
    pub fn take(&self) -> Option<T> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// The ask that runs `rule`, and where what it tells is kept. `name`: what the ask does,
/// for the answer's text ("write notes").
pub fn ask<T: Send + 'static>(
    name: &'static str,
    rule: impl Fn(&RuleView<'_>) -> Result<(Edit, T), AiRefusal> + Send + Sync + 'static,
) -> (AiAsk, Told<T>) {
    let told = Arc::new(Mutex::new(None));
    let keep = told.clone();
    let rule = Rule::new(name, move |view| {
        let (edit, tells) = rule(view)?;
        *keep.lock().unwrap_or_else(PoisonError::into_inner) = Some(tells);
        Ok(edit)
    });
    (AiAsk::Rule(rule), Told(told))
}
