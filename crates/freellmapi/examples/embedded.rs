use freellmapi::{Config, ServerBuilder};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let data_dir = std::env::temp_dir().join(format!("freellmapi-embedded-{}", std::process::id()));
    std::fs::create_dir_all(&data_dir)?;

    let mut config = Config::default();
    config.server.port = 0; // choose an available local port
    config.database.path = Some(data_dir.join("freellmapi.db"));

    let server = ServerBuilder::new(config)
        .with_logging(false)
        .with_process_signals(false)
        .with_background_tasks(false)
        .start()
        .await?;

    println!("OpenAI-compatible endpoint: {}", server.openai_base_url());
    server.shutdown().await?;
    Ok(())
}
