use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

use super::*;

async fn serve(replies: Vec<(&'static str, Value, u16, Value)>) -> (Url, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = Url::parse(&format!("http://{}/bot123:fixture", listener.local_addr().unwrap())).unwrap();
    let server = tokio::spawn(async move {
        for (method, expected, status, reply) in replies {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut reader = BufReader::new(&mut socket);
            let mut line = String::new();
            reader.read_line(&mut line).await.unwrap();
            assert_eq!(line.trim_end(), format!("POST /bot123:fixture/{method} HTTP/1.1"));
            let mut length = None;
            loop {
                line.clear();
                reader.read_line(&mut line).await.unwrap();
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse::<usize>().ok();
                }
            }
            let mut data = vec![0; length.unwrap()];
            reader.read_exact(&mut data).await.unwrap();
            assert_eq!(serde_json::from_slice::<Value>(&data).unwrap(), expected);
            if status == 0 {
                continue; // Drop the connection after receiving the complete request.
            }
            let response = format!("HTTP/1.1 {status} Fixture\r\nConnection: close\r\n\r\n{reply}");
            socket.write_all(response.as_bytes()).await.unwrap();
        }
    });
    (base, server)
}

async fn verify_fixture(
    reference: ChatReference,
    replies: Vec<(&'static str, Value, u16, Value)>,
) -> Result<TelegramDestination, DestinationError> {
    let (base, server) = serve(replies).await;
    let result = Telegram::new(None).unwrap().verify_at(&base, &reference).await;
    tokio::time::timeout(Duration::from_secs(3), server)
        .await
        .unwrap()
        .unwrap();
    result
}

#[tokio::test]
async fn resolves_the_channel_and_checks_the_same_bots_posting_rights() {
    for allowed in [true, false] {
        let bot = json!({"id":123, "is_bot":true});
        let member = json!({"user":bot, "status":"administrator", "can_post_messages":allowed});
        let channel = json!({"id":-10042, "type":"channel", "title":"News"});
        let result = verify_fixture(
            ChatReference::Username("@news".into()),
            vec![
                ("getMe", json!({}), 200, json!({"ok":true,"result":bot})),
                (
                    "getChat",
                    json!({"chat_id":"@news"}),
                    200,
                    json!({"ok":true,"result":channel}),
                ),
                (
                    "getChatMember",
                    json!({"chat_id":-10042,"user_id":123}),
                    200,
                    json!({"ok":true,"result":member}),
                ),
            ],
        )
        .await;
        if allowed {
            let destination = result.unwrap();
            assert_eq!((destination.bot_id, destination.chat_id), (123, -10042));
            assert_eq!(destination.title, "News");
        } else {
            assert!(matches!(result, Err(DestinationError::CannotPost)));
        }
    }
}

#[tokio::test]
async fn rejects_groups_and_separates_invalid_tokens_from_upstream_failures() {
    let bot = json!({"id":123, "is_bot":true});
    let group = json!({"id":-99, "type":"supergroup","title":"Group"});
    let result = verify_fixture(
        ChatReference::Id(-99),
        vec![
            ("getMe", json!({}), 200, json!({"ok":true, "result":bot})),
            (
                "getChat",
                json!({"chat_id":-99}),
                200,
                json!({"ok":true,"result":group}),
            ),
        ],
    )
    .await;
    assert!(matches!(result, Err(DestinationError::InvalidChat)));
    for status in [401, 429, 500] {
        let result = verify_fixture(
            ChatReference::Id(-99),
            vec![("getMe", json!({}), status, json!({"ok":false}))],
        )
        .await;
        assert!(matches!(
            (status, result),
            (401, Err(DestinationError::InvalidCredential)) | (429 | 500, Err(DestinationError::Provider))
        ));
    }
}

#[tokio::test]
async fn sends_the_approved_plain_text_and_requires_a_matching_receipt() {
    let text = "Launch <confirmed>\n\nhttps://example.org/source?a=1&b=2";
    let sent = |chat, id| json!({"ok":true,"result":{"message_id":id,"chat":{"id":chat}}});
    for (status, reply, expected) in [
        (200, sent(-42, 9), "sent"),
        (403, json!({"ok":false,"error_code":403}), "rejected"),
        (403, json!({"ok":false}), "unconfirmed"),
        (500, json!({"ok":false,"error_code":500}), "unconfirmed"),
        (200, sent(-41, 9), "unconfirmed"),
        (200, sent(-42, 0), "unconfirmed"),
        (0, Value::Null, "unconfirmed"),
    ] {
        let (base, server) = serve(vec![
            (
                "getMe",
                json!({}),
                200,
                json!({"ok":true,"result":{"id":123,"is_bot":true}}),
            ),
            ("sendMessage", json!({"chat_id":-42,"text":text}), status, reply),
        ])
        .await;
        let bot = Telegram::new(None).unwrap().prepare_at(base, 123).await.unwrap();
        let actual = match bot.send(-42, text).await {
            Ok(9) => "sent",
            Err(SendError::Rejected) => "rejected",
            Err(SendError::Unconfirmed) => "unconfirmed",
            other => panic!("Unexpected receipt: {other:?}"),
        };
        assert_eq!(actual, expected);
        server.await.unwrap();
    }
}

#[tokio::test]
async fn replacing_the_bot_requires_linking_again() {
    let (base, server) = serve(vec![(
        "getMe",
        json!({}),
        200,
        json!({"ok":true,"result":{"id":124,"is_bot":true}}),
    )])
    .await;
    assert!(matches!(
        Telegram::new(None).unwrap().prepare_at(base, 123).await,
        Err(PreparationError::DifferentBot)
    ));
    server.await.unwrap();
}
