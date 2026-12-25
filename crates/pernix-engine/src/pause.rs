//! Pause agents per project (pause-agents C2, C3): store a pause or resume in `settings.json`,
//! refuse agent starts of a paused project, show paused projects.

use pernix_model::text::{check_body, check_quote};
use pernix_model::wire::{self, PauseBy, PauseView, ProjectPauseChange};
use pernix_model::{Action, Actor, Item, RuleError};

use crate::core::{Core, CoreError};

impl Core {
    /// `POST /api/pauses` (C2): pause every named project, all or nothing.
    pub fn pause(
        &mut self,
        req: wire::PauseRequest,
        actor: &Actor,
    ) -> Result<wire::Pauses, CoreError> {
        self.change(
            req.projects,
            req.quote.as_deref(),
            req.reason.as_deref(),
            actor,
            true,
        )
    }

    /// `POST /api/pauses/resume` (C2): resume every named project, all or nothing. No stopping
    /// check: it works at any time (R7.6).
    pub fn resume(
        &mut self,
        req: wire::ResumeRequest,
        actor: &Actor,
    ) -> Result<wire::Pauses, CoreError> {
        self.change(req.projects, req.quote.as_deref(), None, actor, false)
    }

    /// Shared order of C2: actor, quote, reason, known projects, state, one save.
    fn change(
        &mut self,
        mut keys: Vec<String>,
        quote: Option<&str>,
        reason: Option<&str>,
        actor: &Actor,
        paused: bool,
    ) -> Result<wire::Pauses, CoreError> {
        let human = *actor == Actor::Human;
        let foreman = matches!(actor, Actor::Agent(a) if a.foreman);
        if !human && !foreman {
            return Err(CoreError::Rule(RuleError::HumanOnly {
                action: Action::PauseAgents,
            }));
        }
        if !human && quote.is_none() {
            return Err(CoreError::Rule(RuleError::HumanWordRequired));
        }
        if let Some(q) = quote {
            check_quote(q).map_err(|e| CoreError::Rule(RuleError::Text(e)))?;
        }
        let reason = match reason {
            Some(r) => check_body(r)
                .map_err(|_| CoreError::BadRequest("reason"))?
                .trim(),
            None => "",
        };
        let reason = (!reason.is_empty()).then(|| reason.to_owned());
        keys.sort_unstable();
        keys.dedup();
        if keys.is_empty() {
            return Err(CoreError::BadRequest("projects"));
        }
        // Projects named by the Pernix project key, the Orca project name (project_of, D1).
        let rows = &self.orca_projects.projects.rows;
        if keys.iter().any(|k| !rows.iter().any(|p| *p.name == **k)) {
            return Err(CoreError::NoEntry("project"));
        }
        if let Some(k) = keys
            .iter()
            .find(|k| self.project_pause(k).is_some() == paused)
        {
            let project = k.as_str().into();
            return Err(CoreError::Rule(if paused {
                RuleError::ProjectAlreadyPaused { project }
            } else {
                RuleError::ProjectNotPaused { project }
            }));
        }
        let at = self.cfg.clock.now();
        let mut next = self.settings.clone();
        // shortcut: no cap, each change is a human's word; cap it when settings.json grows.
        next.pauses
            .extend(keys.into_iter().map(|project| ProjectPauseChange {
                project,
                paused,
                reason: reason.clone(),
                at,
                by: *actor,
                quote: quote.map(str::to_owned),
            }));
        self.save_settings(next)?;
        // Task 4: the watch is told here (`watch.pauses_changed`), after the write (design C2).
        self.log.resync();
        Ok(wire::Pauses {
            pauses: self.pause_views(),
        })
    }

    /// The pause of `project` when it is paused now (C2).
    pub fn project_pause(&self, project: &str) -> Option<&ProjectPauseChange> {
        self.settings
            .paused()
            .find(|(k, _)| *k == project)
            .map(|(_, c)| c)
    }

    /// Every paused project, by key (C7).
    pub fn pause_views(&self) -> Vec<PauseView> {
        self.settings.paused().map(|(_, c)| view(c)).collect()
    }

    /// The view of `project`'s pause, absent when not paused (C7, R7.5).
    pub fn pause_view(&self, project: &str) -> Option<PauseView> {
        self.project_pause(project).map(view)
    }

    /// C3: an agent start of an item in a paused project is refused; nothing is written.
    pub(crate) fn refuse_paused(&self, item: &Item) -> Result<(), CoreError> {
        let project = item.project.as_str();
        match self.project_pause(project) {
            None => Ok(()),
            Some(c) => Err(CoreError::Rule(RuleError::ProjectPaused {
                project: project.into(),
                reason: c.reason.as_deref().map(Into::into),
            })),
        }
    }
}

fn view(c: &ProjectPauseChange) -> PauseView {
    PauseView {
        project: c.project.clone(),
        // The key is the Orca project name (D1), so the row's name is the key itself.
        name: c.project.clone(),
        reason: c.reason.clone(),
        by: if c.by == Actor::Human {
            PauseBy::Human
        } else {
            PauseBy::Foreman
        },
        at: c.at,
    }
}
