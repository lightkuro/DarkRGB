//! AI assistants: lets a model such as Claude, or one running on this
//! computer, make scenes, patterns and layouts, over the Model Context
//! Protocol (MCP). An extension, off until it is switched on.
//!
//! An assistant's program starts `darkrgb mcp` and talks to it over that
//! program's input and output (`protocol.rs`). That process holds nothing:
//! it passes each call to the darkRGB that is running, on this computer
//! only (`POST /api/assistant`), which does it (`tools.rs`). So the list
//! of tools can be had with darkRGB closed, and a call then says to open it.

pub mod protocol;
mod rehearsal;
mod shapes;
pub mod tools;

use std::sync::Arc;

use base64::Engine as _;
use darkrgb_core::Show;
use serde_json::{Value, json};

use crate::app::Shared;
use crate::extensions::Extension;

/// What is remembered of what assistants have done since darkRGB started.
#[derive(Default)]
pub struct Memory {
    /// The show as each of their changes left it, newest last, so that
    /// taking one back never takes back something done by hand.
    after: Vec<Show>,
    /// The last tool used, and when, in seconds since 1970.
    pub last: Option<(String, i64)>,
}

/// How many changes an assistant can take back.
const REMEMBERED: usize = 20;

/// The parts of a show an assistant changes. Brightness and the like may
/// have moved since without that being a change to what it made.
fn same_work(a: &Show, b: &Show) -> bool {
    a.layers == b.layers
        && a.scenes == b.scenes
        && a.scene_sets == b.scene_sets
        && a.devices == b.devices
        && a.fixtures == b.fixtures
        && a.light_groups == b.light_groups
        && a.layer_groups == b.layer_groups
        && a.bindings == b.bindings
}

impl Shared {
    /// Changes the show for an assistant: all of it or nothing, checked,
    /// and as one step of undo.
    pub(crate) fn assistant_change<T>(&self, change: impl FnOnce(&mut Show) -> Result<T, String>) -> Result<T, String> {
        let made = {
            let mut show = self.show.lock().unwrap();
            let mut next = show.clone();
            let made = change(&mut next)?;
            next.validate()?;
            if *show == next {
                return Ok(made);
            }
            let before = std::mem::replace(&mut *show, next);
            self.history.lock().unwrap().remember_other(before);
            let mut memory = self.assistant.lock().unwrap();
            memory.after.push(show.clone());
            if memory.after.len() > REMEMBERED {
                memory.after.remove(0);
            }
            made
        };
        self.bump();
        Ok(made)
    }

    /// Takes back an assistant's last change, if nothing has been changed
    /// since: what a person did is theirs to undo.
    pub(crate) fn assistant_undo(self: &Arc<Self>) -> Result<(), String> {
        {
            let show = self.show.lock().unwrap();
            let mut memory = self.assistant.lock().unwrap();
            let Some(after) = memory.after.last() else {
                return Err("you have changed nothing that can be undone".into());
            };
            if !same_work(after, &show) {
                return Err(
                    "the show has been changed since, so undoing would take that back too; ask the person to press \
                     Undo, or change it back yourself"
                        .into(),
                );
            }
            memory.after.pop();
        }
        self.execute(&crate::commands::Command::Undo).map(|_| ())
    }

    /// Runs a tool for an assistant and gives its result as MCP has it.
    pub fn assistant_call(self: &Arc<Self>, tool: &str, given: Value) -> Value {
        if let Err(off) = self.require(Extension::Assistants) {
            return protocol::failed(&format!("{off}. Ask the person to switch that on."));
        }
        log::info!("an assistant used {tool}");
        self.assistant.lock().unwrap().last = Some((tool.to_string(), chrono::Local::now().timestamp()));
        match tools::call(self, tool, given) {
            Ok(reply) => {
                let mut content = vec![json!({ "type": "text", "text": reply.text })];
                if let Some(picture) = reply.picture {
                    content.push(json!({
                        "type": "image",
                        "data": base64::engine::general_purpose::STANDARD.encode(picture),
                        "mimeType": "image/png"
                    }));
                }
                json!({ "content": content, "isError": false })
            }
            Err(error) => protocol::failed(&error),
        }
    }

    /// For the interface, on this computer: how an assistant's program
    /// starts darkRGB's side, and what was last done.
    pub(crate) fn assistant_status(&self, port: u16) -> Value {
        // An AppImage's own file is run, not what it unpacks for a while.
        let program = std::env::var_os("APPIMAGE")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::current_exe().ok());
        let mut args = vec!["mcp".to_string()];
        if port != crate::DEFAULT_PORT {
            args.extend(["--port".to_string(), port.to_string()]);
        }
        let memory = self.assistant.lock().unwrap();
        json!({
            "command": program.map(|p| p.display().to_string()),
            "args": args,
            "last": memory.last.as_ref().map(|(tool, at)| json!({ "tool": tool, "at": at })),
        })
    }
}

#[cfg(test)]
mod tests;
