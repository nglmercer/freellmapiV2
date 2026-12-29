//! Local dashboard for demo/parity.mjs. Only use a new, disposable database.
use server::{config::Config, runtime::ServerBuilder};
use std::{env, path::PathBuf};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let dist = PathBuf::from(args.next().ok_or("missing dashboard path")?);
    let db = PathBuf::from(args.next().ok_or("missing fixture database path")?);
    std::fs::File::create_new(&db)?;
    let mut config = Config::default();
    config.server.port = 0;
    config.server.static_dir = Some(dist);
    config.database.path = Some(db);
    let server = ServerBuilder::new(config)
        .with_logging(false)
        .with_background_tasks(false)
        .start()
        .await?;

    server::db::connection::db().lock().await.execute_batch(
        "INSERT INTO requests (platform, model_id, status, input_tokens, output_tokens,
                               latency_ms, error, created_at) VALUES
         ('groq','local-alpha','success',1245,240,112,NULL,strftime('%FT%TZ','now','-1 hour')),
         ('groq','local-alpha','error',120,0,280,'Fixture timeout',strftime('%FT%TZ','now','-2 hours')),
         ('google','local-beta','success',135,80,155,NULL,strftime('%FT%TZ','now','-2 days')),
         ('google','local-gamma','success',10,12,75,NULL,strftime('%FT%TZ','now','-9 days'));",
    )?;
    if args.next().as_deref() == Some(std::ffi::OsStr::new("index")) {
        server::db::connection::db().lock().await.execute_batch(
            "INSERT INTO models(platform,model_id,display_name,intelligence_rank,speed_rank) VALUES
            ('openrouter','anthropic/claude-haiku-5.5','Index fixture A',991,991),
            ('openrouter','anthropic/claude-opus-5.5','Index fixture B',992,992);",
        )?;
    }
    println!("{}", server.url());
    server.wait().await?;
    Ok(())
}
