use freellmapi::{models, Config, ServerBuilder, ServerError};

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

    let occupied = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut occupied_config = config.clone();
    occupied_config.server.port = occupied.local_addr().unwrap().port();
    let occupied_result = ServerBuilder::new(occupied_config)
        .with_logging(false)
        .with_process_signals(false)
        .with_background_tasks(false)
        .start()
        .await;
    assert!(matches!(occupied_result, Err(ServerError::Io(_))));
    drop(occupied);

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

    std::env::set_var("FREELLMAPI_SHUTDOWN_TOKEN", "embedded-test-token");
    let shutdown_response = reqwest::Client::new()
        .post(format!("{}/api/shutdown", server.url()))
        .bearer_auth("embedded-test-token")
        .send()
        .await
        .expect("shutdown request succeeds");
    assert_eq!(shutdown_response.status(), 202);
    server
        .wait()
        .await
        .expect("endpoint shutdown completes cleanly");

    let mut restart_config = Config::default();
    restart_config.server.port = 0;
    restart_config.database.path = Some(data_dir.join("embedded.db"));
    restart_config.logging.enabled = false;
    let restarted = ServerBuilder::new(restart_config)
        .with_logging(false)
        .with_process_signals(false)
        .with_background_tasks(false)
        .start()
        .await
        .expect("embedded server restarts after endpoint shutdown");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut readonly = std::fs::metadata(&data_dir).unwrap().permissions();
        readonly.set_mode(0o555);
        std::fs::set_permissions(&data_dir, readonly).unwrap();
        let shutdown_result = restarted.shutdown().await;
        assert!(matches!(
            shutdown_result,
            Err(ServerError::StatePersistence(_))
        ));
        let mut writable = std::fs::metadata(&data_dir).unwrap().permissions();
        writable.set_mode(0o755);
        std::fs::set_permissions(&data_dir, writable).unwrap();
    }

    #[cfg(not(unix))]
    restarted
        .shutdown()
        .await
        .expect("final server shuts down cleanly");
}

fn chrono_timestamp() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos()
}
