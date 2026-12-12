//! docs/api/openapi.json is the committed contract: it must equal the document generated from code.

use std::path::Path;

#[tokio::test]
async fn committed_contract_matches_the_code() {
    let committed_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/api/openapi.json");
    let committed = std::fs::read_to_string(&committed_path).unwrap_or_default();

    assert!(
        committed.replace("\r\n", "\n") == api::hosting::openapi::document_json(),
        "docs/api/openapi.json is out of date: run `just build` (regenerates it), review the API \
         change (breaking?) and commit it"
    );
}

#[tokio::test]
async fn openapi_command_writes_the_document() {
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("openapi.json");
    let args = ["openapi".to_owned(), target.display().to_string()];

    api::hosting::cli::run(&args).await.unwrap();

    assert_eq!(
        std::fs::read_to_string(target).unwrap(),
        api::hosting::openapi::document_json()
    );
}
