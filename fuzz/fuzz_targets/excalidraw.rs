//! Any text as excalidraw: reading never panics, and whatever is read can be written and read again.
#![no_main]
use bpmn_craft_core::excalidraw;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    if let Ok(d) = excalidraw::parse(text) {
        excalidraw::parse(&excalidraw::write(&d)).expect("what bpmn-craft writes, it reads");
    }
});
