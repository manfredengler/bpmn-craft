//! Any text as n8n: reading never panics, and whatever is read can be written and read again.
#![no_main]
use bpmn_craft_core::n8n;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    if let Ok(d) = n8n::parse(text) {
        n8n::parse(&n8n::write(&d)).expect("what bpmn-craft writes, it reads");
    }
});
