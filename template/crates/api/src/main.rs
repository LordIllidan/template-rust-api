//! Entry point. Sub-commands: `serve` (default), `migrate` (apply migrations, a deployment step),
//! `openapi <path>` (write the `OpenAPI` document). Everything else lives in the library.

#[tokio::main]
async fn main() -> Result<(), api::hosting::BoxError> {
    // Arguments only select the sub-command (no security decision), hence the reviewed nosemgrep.
    let args: Vec<String> = std::env::args().skip(1).collect(); // nosemgrep
    api::hosting::cli::run(&args).await
}
