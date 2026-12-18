//! Any text as mermaid: reading never panics, and whatever is read can be written and read again.
#![no_main]
use bpmn_craft_core::mermaid;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    if let Ok(d) = mermaid::parse(text) {
        mermaid::parse(&mermaid::write(&d)).expect("what bpmn-craft writes, it reads");
    }
});
