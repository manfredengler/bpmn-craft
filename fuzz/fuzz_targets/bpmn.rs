//! Any text as BPMN: reading never panics, and whatever is read can be written and read again.
#![no_main]
use bpmn_craft_core::bpmn;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    let (d, _) = bpmn::parse_partial(text);
    let written = bpmn::write(&d);
    bpmn::parse(&written).expect("what bpmn-craft writes, it reads");
});
