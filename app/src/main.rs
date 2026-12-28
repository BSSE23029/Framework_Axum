mod apis;

#[tokio::main]
async fn main() -> fw_server::Outcome {
    let app = fw_server::connect().await?;
    fw_server::run(app, apis::items::routes()).await
}
