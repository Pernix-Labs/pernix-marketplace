//! The assignee's first prompt (assignee-start C6, Q9 fixed template; P12 replaces). The title
//! is item data: the CLI writes it into a file, never into argv.

use pernix_model::{Item, ItemType};

pub fn start_prompt(item: &Item) -> String {
    let ty = match item.ty {
        ItemType::Spec => "spec",
        ItemType::OneOff => "one-off",
    };
    let agent = item.agent.as_ref().map_or("unknown", |a| a.as_str());
    let model = item.model.as_ref().map_or("unknown", |m| m.as_str());
    let id = item.id;
    format!(
        "You are the assignee of Pernix item {id} ({ty}): {title}\n\
         Read it:   pernix item show {id}\n\
         Watch it:  pernix watch\n\
         Prefix every pernix call with: PERNIX_AGENT={agent} PERNIX_MODEL={model}\n\
         Do the work the description asks. Record progress through pernix commands, never by editing .pernix/.\n",
        title = item.title,
    )
}
