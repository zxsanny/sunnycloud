//! Live editing through the real `sunnycloud serve` binary on PostgreSQL 18 (`live_edit.md`, ADR-025): one walk with two
//! people in one file, a server that is killed before it saves, and the end of the share. The rules of a room are proved
//! by the tests of 22.

mod pipeline_support;
mod realtime_support;
mod root_support;
mod serve_support;

use std::time::{Duration, Instant};

use pipeline_support::{File, Pipeline, WITHIN, json_type, uuid_of};
use realtime_support::Socket;
use serde_json::json;
use serve_support::account::Account;
use serve_support::http::{Response, call};
use tokio_tungstenite::tungstenite::protocol::Message;
use uuid::Uuid;
use yrs::updates::decoder::Decode;
use yrs::{Doc, GetString, OffsetKind, Options, Text, Transact, Update};

const JOIN: u8 = 0x01;
const EDIT: u8 = 0x02;
const HELLO: u8 = 0x20;
const STATE: u8 = 0x21;
const CHANGED: u8 = 0x22;
const CONFIRMED: u8 = 0x23;

/// A browser with the file open.
struct Editor {
    socket: Socket,
    doc: Doc,
    room: Vec<u8>,
}

impl Editor {
    async fn open(pipeline: &Pipeline, account: &Account, route: &str) -> Editor {
        let headers = Socket::web_headers(&account.token);
        let socket = Socket::open_at(pipeline.stack.ports.public, route, &headers).await;
        let mut editor = Editor {
            socket: socket.expect("the handshake succeeds"),
            doc: Doc::with_options(Options {
                offset_kind: OffsetKind::Utf16,
                ..Options::default()
            }),
            room: Vec::new(),
        };
        let hello = editor.until(HELLO).await;
        editor.room = hello[6..].to_vec();
        editor.socket.send(&[&[JOIN][..], &[0; 16]].concat()).await;
        editor.receive(STATE).await;
        editor
    }

    /// The fields of the next frame of this kind.
    async fn until(&mut self, kind: u8) -> Vec<u8> {
        loop {
            match self.socket.next().await {
                Some(Message::Binary(frame)) if frame[0] == kind => return frame[1..].to_vec(),
                Some(Message::Binary(_) | Message::Ping(_)) => {}
                other => panic!("expected frame {kind:#x}, got {other:?}"),
            }
        }
    }

    async fn receive(&mut self, kind: u8) {
        let update = Update::decode_v1(&self.until(kind).await).expect("an update");
        self.doc.transact_mut().apply_update(update).expect("fits");
    }

    /// Types at the end and waits until the server has it for good.
    async fn types(&mut self, words: &str) {
        let text = self.doc.get_or_insert_text("text");
        let update = {
            let mut txn = self.doc.transact_mut();
            text.push(&mut txn, words);
            txn.encode_update_v1()
        };
        let frame = [&[EDIT][..], &1_u32.to_le_bytes(), &update].concat();
        self.socket.send(&frame).await;
        self.until(CONFIRMED).await;
    }

    fn text(&self) -> String {
        let text = self.doc.get_or_insert_text("text");
        text.get_string(&self.doc.transact())
    }
}

fn browser(
    pipeline: &Pipeline,
    account: &Account,
    method: &str,
    path: &str,
    body: &str,
) -> Response {
    let public = pipeline.stack.ports.public;
    let path = format!("/api/v1/{path}");
    let headers = if body.is_empty() {
        Vec::new()
    } else {
        vec![json_type()]
    };
    call(
        public,
        method,
        &path,
        &account.token,
        &headers,
        body.as_bytes(),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn two_people_edit_one_file_and_a_killed_server_loses_nothing_it_confirmed() {
    // Arrange
    let mut pipeline = Pipeline::start(&[]).await;
    let owner = &pipeline.account;
    let member = pipeline.stack.account().await;
    let file = File {
        key: Uuid::new_v4(),
        name: "list.txt".to_owned(),
        bytes: b"milk\r\n".to_vec(),
    };
    let (node, _) = pipeline.publish_small(owner.root, &file, None);
    let membership = format!("nodes/{node}/members/{}", member.id);
    let role = json!({"role": "editor"}).to_string();
    let granted = browser(&pipeline, owner, "PUT", &membership, &role);
    assert_eq!(granted.status, 200, "{granted:?}");
    let received = browser(&pipeline, &member, "GET", "received-shares", "").json();
    let share = uuid_of(&received["items"][0], "share_id");
    let own = format!("nodes/{node}/live");
    let shared = format!("received-shares/{share}/nodes/{node}/live");

    let stranger = pipeline.stack.account().await;
    let nowhere = format!("nodes/{}/live", Uuid::new_v4());

    // Act and assert: for somebody else the file is not there, by either way.
    let headers = Socket::web_headers(&stranger.token);
    for route in [&own, &shared, &nowhere] {
        let socket = Socket::open_at(pipeline.stack.ports.public, route, &headers).await;
        let code = socket.expect("the handshake").close_code().await;
        assert_eq!(code, Some(4404), "{route}");
    }

    // Act: both type, then the server is killed before a save is due.
    let mut ann = Editor::open(&pipeline, owner, &own).await;
    let mut bob = Editor::open(&pipeline, &member, &shared).await;
    ann.types("bread\n").await;
    bob.receive(CHANGED).await;
    bob.types("їжа\n").await;
    ann.receive(CHANGED).await;
    pipeline.server.crash();
    let before = [ann.text(), bob.text()];
    pipeline.server = pipeline.stack.spawn();
    pipeline.server.wait_ready(pipeline.stack.ports.ops, WITHIN);

    // Assert: saved without anybody coming back, with the line endings of the file, and the room goes on.
    assert_eq!(before, ["milk\nbread\nїжа\n", "milk\nbread\nїжа\n"]);
    let saved = "milk\r\nbread\r\nїжа\r\n".as_bytes();
    let deadline = Instant::now() + WITHIN;
    while pipeline.download(node) != saved {
        assert!(Instant::now() < deadline, "not saved after the restart");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(pipeline.children(pipeline.account.root).len(), 1, "no copy");
    let mut again = Editor::open(&pipeline, &member, &shared).await;
    assert_eq!((&again.room, again.text()), (&ann.room, ann.text()));

    let ended = browser(&pipeline, &pipeline.account, "DELETE", &membership, "");
    assert_eq!(ended.status, 204, "{ended:?}");
    assert_eq!(again.socket.close_code().await, Some(4404));
    pipeline.finish().await;
}
