//! Prints the real read-only answers as JSON. Handy for bug reports: cargo run -p engine --example probe
use serde_json::json;
use engine::*;
fn main() {
    let r = |x: Result<serde_json::Value, String>| x.unwrap_or_else(|e| json!({ "error": e }));
    let facts: serde_json::Map<String, serde_json::Value> = ["hardware", "disks", "network", "users", "profiles", "services", "events", "apps", "health", "tasks", "windows"].into_iter().map(|w| (w.to_string(), r(facts::get(w)))).collect();
    println!("{}", json!({
        "build": win::build_number(),
        "get_metrics": r(metrics::read().map(|m| json!(m))),
        "get_memory": r(memory::state().map(|m| json!(m))),
        "list_tweaks": tweaks::list(),
        "scan_junk": r(junk::scan().map(|m| json!(m))),
        "list_startup": r(startup::list().map(|m| json!(m))),
        "list_processes": r(procs::list().map(|m| json!(m))),
        "get_live": r(procs::live(22).map(|m| json!(m))),
        "get_facts": facts,
        "list_ports": r(who::ports().map(|m| json!(m))),
        "list_history": r(history::views().map(|m| json!(m))),
        "list_drivers": r(drivers::installed()),
    }));
}
