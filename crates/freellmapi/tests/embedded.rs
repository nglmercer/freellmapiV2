use freellmapi::{models, Config, ServerBuilder};

#[tokio::test]
async fn embedded_server_serves_http_and_shuts_down() {
    let _discovery_options = models::GetModelsOptions::default();
    let data_dir = std::env::temp_dir().join(format!(
        "freellmapi-runtime-test-{}-{}",
        std::process::id(),
        chrono_timestamp()
    ));
    std::fs::create_dir_all(&data_dir).unwrap();

    let mut config = Config::default();
    config.server.port = 0;
    config.database.path = Some(data_dir.join("embedded.db"));
    config.logging.enabled = false;

    let first = ServerBuilder::new(config.clone())
        .with_logging(false)
        .with_process_signals(false)
        .with_background_tasks(true)
        .start()
        .await
        .expect("embedded server starts with scoped background tasks");
    first
        .shutdown()
        .await
        .expect("background tasks stop with the first server");

    let server = ServerBuilder::new(config)
        .with_logging(false)
        .with_process_signals(false)
        .with_background_tasks(false)
        .start()
        .await
        .expect("embedded server restarts after shutdown");

    assert_ne!(server.local_addr().port(), 0);
    let response = reqwest::get(format!("{}/api/ping", server.url()))
        .await
        .expect("ping request succeeds");
    assert!(response.status().is_success());
    let body: serde_json::Value = response.json().await.unwrap();
    assert_eq!(body["status"], "ok");

    server.shutdown().await.expect("server shuts down cleanly");
}

fn chrono_timestamp() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos()
}
