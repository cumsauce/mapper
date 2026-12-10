use super::*;

fn run<T>(future: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(future)
}

fn text(result: &CallToolResult) -> String {
    result
        .content
        .iter()
        .filter_map(|c| c.as_text().map(|t| t.text.clone()))
        .collect()
}

#[test]
fn a_domain_error_is_a_tool_result_the_model_can_read() {
    let result = run(guarded(Duration::from_secs(5), || {
        Err(problem("no such entity `x`".into()))
    }))
    .expect("a result, not a protocol error");
    assert_eq!(result.is_error, Some(true));
    assert!(
        text(&result).contains("no such entity `x`"),
        "{}",
        text(&result)
    );
}

#[test]
fn a_panic_answers_that_call_and_the_next_one_runs() {
    let result = run(async {
        let first = guarded(Duration::from_secs(5), || panic!("boom")).await;
        let second = guarded(Duration::from_secs(5), || {
            Ok(CallToolResult::structured(json!({"ok": true})))
        })
        .await;
        (first, second)
    });
    let first = result.0.expect("a result");
    assert_eq!(first.is_error, Some(true));
    assert!(text(&first).contains("boom"), "{}", text(&first));
    assert_eq!(result.1.expect("a result").is_error, Some(false));
}

#[test]
fn a_timeout_says_the_outcome_is_unknown_and_cancels_a_call_not_yet_started() {
    let started = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&started);
    let result = run(async move {
        let result = guarded(Duration::from_millis(100), move || {
            std::thread::sleep(Duration::from_millis(400));
            // As a tool does when it finally gets the workspace.
            check_abandoned()?;
            flag.store(true, Ordering::Relaxed);
            Ok(CallToolResult::structured(json!({})))
        })
        .await;
        tokio::time::sleep(Duration::from_millis(600)).await;
        result
    })
    .expect("a result");
    assert_eq!(result.is_error, Some(true));
    assert!(
        text(&result).contains("outcome is unknown"),
        "{}",
        text(&result)
    );
    assert!(
        !started.load(Ordering::Relaxed),
        "the call ran after its caller gave up"
    );
}
