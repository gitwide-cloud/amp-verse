//! Minimal interoperable process module. Logs go to stderr, protocol to stdout.
use serde_json::json;
use std::io::{self, BufRead, Write};
fn main() {
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(request) = serde_json::from_str::<amp_plugin::Request>(&line) else {
            break;
        };
        let mut count = request.message.clone();
        let state = match &mut count {
            amp_plugin::HostMessage::Render { state, .. } => state.clone(),
            amp_plugin::HostMessage::Action { state, .. } => {
                json!({"count":state["count"].as_u64().unwrap_or(0)+1})
            }
        };
        let reply = json!({"request_id":request.request_id,"state":state,"tree":{"kind":"column","id":"root","children":[{"kind":"heading","id":"title","text":"Community module"},{"kind":"label","id":"count","text":format!("{} actions",state["count"].as_u64().unwrap_or(0))},{"kind":"button","id":"increment","text":"Try an action","action":{"name":"increment","args":{}}}]}});
        println!("{reply}");
        if io::stdout().flush().is_err() {
            break;
        }
    }
}
