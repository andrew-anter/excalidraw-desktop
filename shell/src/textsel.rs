//! Android-style text selection in page text fields (textsel.js): hold to
//! select a word and get a Cut / Copy / Paste / Select all bar. The bar's
//! buttons run WebKit editing commands from here: pen taps reach the page as
//! script events (pen.rs), and the page's clipboard API refuses those.

use webkit6::{prelude::*, UserContentInjectedFrames, UserScript, UserScriptInjectionTime, WebView};

pub fn install(wv: &WebView) {
    let ucm = wv.user_content_manager().expect("webview without user content manager");
    ucm.register_script_message_handler("editCommand", None);
    ucm.add_script(&UserScript::new(
        include_str!("textsel.js"),
        UserContentInjectedFrames::TopFrame,
        UserScriptInjectionTime::End,
        &[],
        &[],
    ));
    let view = wv.downgrade();
    ucm.connect_script_message_received(Some("editCommand"), move |_, v| {
        let cmd = v.to_str();
        if let Some(wv) = view.upgrade().filter(|_| ["Cut", "Copy", "Paste", "SelectAll"].contains(&cmd.as_str())) {
            wv.execute_editing_command(&cmd);
        }
    });
}
