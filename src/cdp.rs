use std::{sync::mpsc, thread, time::Duration};
use tauri::{Manager, WebviewWindow};
use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use windows_core::HSTRING;

pub use serde_json::json;

/// Runs a trusted, embedded JS function in this WebView only when launched
/// with --cdp-self-test. The script receives positional JSON arguments.
/// Return a distinct success code in 1..=99. 100 = dispatch failure,
/// 101 = protocol/script error, 102 = timeout. Does not open a port.
pub fn run_if_requested(
    window: &WebviewWindow,
    script: &'static str,
    args: serde_json::Value,
    timeout: Duration,
) {
    if !std::env::args_os().any(|arg| arg == "--cdp-self-test") {
        return;
    }
    let window = window.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(2));
        if !args.is_array() {
            window.app_handle().exit(101);
            return;
        }
        let (tx, rx) = mpsc::channel();
        let params = serde_json::json!({
            "expression": format!("({}\n)(...JSON.parse({}))", script.trim().trim_end_matches(';'), json!(args.to_string())),
            "awaitPromise": true,
            "returnByValue": true
        })
        .to_string();
        let _ = window.with_webview(move |view| unsafe {
            let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
                move |status, json| {
                    let code = status.ok().and_then(|_| exit_code(&json)).unwrap_or(101);
                    let _ = tx.send(code);
                    Ok(())
                },
            ));
            if let Ok(core) = view.controller().CoreWebView2() {
                let _ = core.CallDevToolsProtocolMethod(
                    &HSTRING::from("Runtime.evaluate"),
                    &HSTRING::from(params),
                    &handler,
                );
            }
        });
        window
            .app_handle()
            .exit(rx.recv_timeout(timeout).unwrap_or_else(|err| match err {
                mpsc::RecvTimeoutError::Timeout => 102,
                mpsc::RecvTimeoutError::Disconnected => 100,
            }));
    });
}

fn exit_code(json: &str) -> Option<i32> {
    let response: serde_json::Value = serde_json::from_str(json).ok()?;
    if response.get("exceptionDetails").is_some() || response.get("error").is_some() {
        return None;
    }
    let code = response["result"]["value"].as_i64()?;
    (1..100).contains(&code).then_some(code as i32)
}

#[test]
fn only_accept_successful_numeric_results() {
    for n in [1, 42, 99] {
        assert_eq!(
            exit_code(&json!({"result":{"value":n}}).to_string()),
            Some(n)
        );
    }
    for value in [json!(0), json!(100), json!("42"), json!(1.5)] {
        assert_eq!(
            exit_code(&json!({"result":{"value":value}}).to_string()),
            None
        );
    }
    assert_eq!(
        exit_code(r#"{"result":{"value":42},"exceptionDetails":{}}"#),
        None
    );
    assert_eq!(exit_code("invalid"), None);
}

/// Opt-in Debug-only IPC. Register in generate_handler! under the same cfg.
/// The main page must expose a synchronous __rustDesktopExitBlocker() returning
/// null when safe, otherwise a reason. Missing, throwing or async guards deny exit.
#[tauri::command]
pub async fn request_debug_exit(window: WebviewWindow) -> Result<(), String> {
    if window.label() != "main"
        || !window.url().is_ok_and(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.host_str() == Some("tauri.localhost")
                && url.port().is_none()
        })
    {
        return Err("Unexpected debug window".into());
    }
    let (tx, rx) = mpsc::channel();
    let params = json!({
        "expression": r#"(() => {
            if (location.origin !== 'http://tauri.localhost' &&
                location.origin !== 'https://tauri.localhost') return false;
            const reason = window.__rustDesktopExitBlocker();
            return reason === null ? true : typeof reason === 'string' ? reason : false;
        })()"#,
        "returnByValue": true
    })
    .to_string();
    window
        .with_webview(move |view| unsafe {
            let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
                move |status, result| {
                    let _ = tx.send(
                        status
                            .ok()
                            .and_then(|_| serde_json::from_str::<serde_json::Value>(&result).ok()),
                    );
                    Ok(())
                },
            ));
            if let Ok(core) = view.controller().CoreWebView2() {
                let _ = core.CallDevToolsProtocolMethod(
                    &HSTRING::from("Runtime.evaluate"),
                    &HSTRING::from(params),
                    &handler,
                );
            }
        })
        .map_err(|_| "Cannot check debug window")?;
    let result =
        tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(3)))
            .await
            .map_err(|_| "Exit guard stopped")?
            .map_err(|_| "Exit guard unavailable")?
            .ok_or("Invalid exit check")?;
    check_exit(&result)?;
    window.app_handle().exit(0);
    Ok(())
}

fn check_exit(result: &serde_json::Value) -> Result<(), String> {
    if result.get("exceptionDetails").is_none() && result.get("error").is_none() {
        match &result["result"]["value"] {
            serde_json::Value::Bool(true) => return Ok(()),
            serde_json::Value::String(reason) => return Err(reason.clone()),
            _ => {}
        }
    }
    Err("Debug exit requires a ready client guard".into())
}

#[test]
fn debug_exit_fails_closed() {
    assert!(check_exit(&json!({"result":{"value":true}})).is_ok());
    for reason in ["not ready", "syncing", "unsaved draft", "true"] {
        assert_eq!(
            check_exit(&json!({"result":{"value":reason}})),
            Err(reason.into())
        );
    }
    for response in [
        json!({}),
        json!({"result":{"value":false}}),
        json!({"result":{"value":null}}),
        json!({"result":{"value":{}}}),
        json!({"result":{"value":true},"error":{}}),
        json!({"result":{"value":true},"exceptionDetails":{}}),
    ] {
        assert!(check_exit(&response).is_err());
    }
}
