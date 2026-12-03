#[test]
#[ignore = "manual workspace memory benchmark; set EPUB_TOOL_BENCH_EPUB"]
fn benchmark_workspace_streaming() {
    use epub_tool_core::{run, EngineConfig, EngineError, TaskOptions, TaskSpec, TaskType};
    use std::path::PathBuf;

    let input = PathBuf::from(std::env::var("EPUB_TOOL_BENCH_EPUB").expect("EPUB_TOOL_BENCH_EPUB"));
    let output =
        std::env::temp_dir().join(format!("epub-tool-stream-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&output);
    std::fs::create_dir_all(&output).unwrap();
    let spec = TaskSpec {
        task_id: "stream-bench".to_string(),
        task_type: TaskType::ReformatEpub,
        input_files: vec![input],
        output_dir: Some(output.clone()),
        options: TaskOptions::Empty,
    };
    let config = EngineConfig::new(output.join("bench.log"));
    let result = run(spec, config, |_| Ok::<(), EngineError>(())).expect("reformat");
    assert_eq!(result.status, "success");
    let _ = std::fs::remove_dir_all(&output);
}
