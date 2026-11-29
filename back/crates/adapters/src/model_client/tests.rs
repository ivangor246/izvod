use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

use super::*;

#[tokio::test]
async fn cloud_requests_require_the_selected_providers_key() -> Result<()> {
    let client = ModelClient::new("http://localhost:11434", None)?;
    for provider in ["openai", "anthropic", "deepseek", "yandex"] {
        let selection = ModelSelection::parse(provider, "model")?;
        assert!(matches!(
            client.probe(&selection).await,
            Err(ProbeError::MissingCredential)
        ));
    }
    Ok(())
}

#[test]
fn yandex_uses_the_model_folder_and_its_own_endpoint() -> Result<()> {
    let client = ModelClient::new("http://localhost:11434", None)?;
    let selection = ModelSelection::parse("yandex", "gpt://folder/model/latest")?;
    let (target, options) = client.target(&selection, AuthData::from_single("fixture")).unwrap();
    assert_eq!(target.endpoint.base_url(), "https://ai.api.cloud.yandex.net/v1/");
    assert_eq!(target.model.adapter_kind, AdapterKind::OpenAI);
    assert_eq!(&*target.model.model_name, selection.model());
    assert!(
        options
            .extra_headers
            .unwrap()
            .iter()
            .any(|(k, v)| k == "OpenAI-Project" && v == "folder")
    );
    for model in ["model", "gpt:///model", "gpt://folder/"] {
        let selection = ModelSelection::parse("yandex", model)?;
        assert!(matches!(
            client.target(&selection, AuthData::None),
            Err(ProbeError::InvalidModel)
        ));
    }
    Ok(())
}

#[tokio::test]
async fn ollama_probe_sends_a_bounded_chat_and_requires_a_text_reply() -> Result<()> {
    for reply in ["OK", " "] {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}/prefix", listener.local_addr()?);
        let fixture = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            assert_eq!(line, "POST /prefix/api/chat HTTP/1.1\r\n");
            let mut length = None;
            loop {
                line.clear();
                socket.read_line(&mut line).await.unwrap();
                if line == "\r\n" {
                    break;
                }
                let (name, value) = line.split_once(':').unwrap();
                assert!(!name.eq_ignore_ascii_case("authorization"));
                if name.eq_ignore_ascii_case("content-length") {
                    length = Some(value.trim().parse::<usize>().unwrap());
                }
            }
            let mut body = vec![0; length.unwrap()];
            socket.read_exact(&mut body).await.unwrap();
            let request: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(request["model"], "fixture:local");
            assert_eq!(request["options"]["num_predict"], 256);
            assert_eq!(request["messages"][0]["role"], "user");
            let body = serde_json::json!({"message": {"role": "assistant", "content": reply}});
            let response =
                format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{body}");
            socket.get_mut().write_all(response.as_bytes()).await.unwrap();
        });
        let client = ModelClient::new(&url, None)?;
        let result = client.probe(&ModelSelection::parse("ollama", "fixture:local")?).await;
        fixture.await?;
        assert_eq!(result.is_ok(), reply == "OK");
    }
    Ok(())
}
