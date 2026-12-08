#[tokio::main]
async fn main() {
    let builder = match server::runtime::ServerBuilder::from_config_file() {
        Ok(builder) => builder,
        Err(message) => {
            eprintln!("invalid configuration: {message}");
            std::process::exit(1);
        }
    };

    let server = match builder.start().await {
        Ok(server) => server,
        Err(error) => {
            eprintln!("failed to start server: {error}");
            std::process::exit(1);
        }
    };

    println!("Server running on {}", server.url());
    println!(
        "Proxy endpoint: {}/chat/completions",
        server.openai_base_url()
    );

    if let Err(error) = server.wait().await {
        eprintln!("server error: {error}");
        std::process::exit(1);
    }
}
