use speculoos::prelude::*;

use super::*;

#[test]
fn without_index_generated_ids_lose_their_mount_index() {
    assert_that!(without_index("a2ui-12-7-label a2ui-3-4-description"))
        .is_equal_to("a2ui-#-7-label a2ui-#-4-description".to_owned());
}

#[test]
fn without_index_other_text_is_kept() {
    assert_that!(without_index("a2ui-surface a2ui-x-1 a2ui-12"))
        .is_equal_to("a2ui-surface a2ui-x-1 a2ui-12".to_owned());
}

/// Every run case renders natively to its golden markup; `A2UI_BLESS=1` rewrites the file.
#[cfg(all(not(target_arch = "wasm32"), feature = "ssr"))]
#[test]
fn goldens_run_cases_render_to_their_golden_markup() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use a2ui_runtime::{AgentMessage, MessageLimits};

    use super::super::effects::resolve_refs;
    use super::super::host::{HostSpec, case_host};
    use super::super::runner::{RUN, adapter_cases, read_adapter};

    let mut rendered = Map::new();
    for case in adapter_cases().unwrap() {
        if !RUN.contains(&case.name.as_str()) {
            continue;
        }
        let at = case.at();
        let read = read_adapter(&case).unwrap();
        let sent = Rc::new(RefCell::new(Vec::new()));
        let outbound = Rc::clone(&sent);
        let (host, surface) = case_host(
            &HostSpec::adapter(&read),
            &at,
            move |message| outbound.borrow_mut().push(message),
            |_| {},
        )
        .unwrap();
        for message in leading_messages(&read) {
            let message = resolve_refs(&message, &sent.borrow(), &at).unwrap();
            let message = AgentMessage::from_json(&message, &MessageLimits::default()).unwrap();
            // A case may expect a message to fail; what the failure renders is in the golden.
            let _reported = host.handle(message);
        }
        let html = without_index(&host.render_surface_to_html(&surface));
        rendered.insert(case.name.clone(), Value::String(html));
    }
    assert_that!(rendered.len()).is_equal_to(20);

    if std::env::var_os("A2UI_BLESS").is_some() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN_PATH);
        let text = serde_json::to_string_pretty(&Value::Object(rendered)).unwrap() + "\n";
        std::fs::write(path, text).unwrap();
        return;
    }
    assert_that!(Value::Object(goldens().unwrap())).is_equal_to(Value::Object(rendered));
}
