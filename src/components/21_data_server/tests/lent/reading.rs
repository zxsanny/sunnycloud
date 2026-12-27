//! AZ-4748: the program's connection against the main server's hub over a real socket, and which
//! computers a file is asked from.

use std::sync::Arc;
use std::time::Duration;

use contracts::{LentChannels, LentReadError, LentReader, MAX_LENT_PIECE, StorageLending as _};
use futures_util::{SinkExt, StreamExt};
use sunnycloud_data_server::{LentReadingHub, LentStore, MainLentReader, ReadingChannel};
use tempfile::TempDir;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tokio_tungstenite::accept_async;
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

use crate::lent::support::{Machine, Site, data};

/// Takes the program's connections one after another and hands their frames to the hub, as 11 does.
async fn main_server(hub: Arc<LentReadingHub>, machine_id: Uuid) -> (String, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let address = format!("http://{}", listener.local_addr().expect("an address"));
    let task = tokio::spawn(async move {
        loop {
            let (stream, _) = listener.accept().await.expect("a connection");
            let mut socket = accept_async(stream).await.expect("an upgrade");
            let mut channel = hub.open(machine_id);
            loop {
                tokio::select! {
                    message = socket.next() => match message {
                        Some(Ok(Message::Binary(frame))) => channel.received(frame).expect("asked for"),
                        Some(Ok(_)) => {}
                        Some(Err(_)) | None => break,
                    },
                    frame = channel.next() => match frame {
                        Some(frame) => socket.send(Message::Binary(frame)).await.expect("sent"),
                        None => break,
                    },
                }
            }
        }
    });
    (address, task)
}

/// The program's store with `files` in place.
fn store(folder: &TempDir, files: &[(Uuid, &[u8])]) -> Arc<LentStore> {
    let store = LentStore::open(folder.path()).expect("the folder opens");
    for (id, bytes) in files {
        store.write_part(*id, 0, bytes).expect("written");
        store.install(*id).expect("in place");
    }
    Arc::new(store)
}

fn program(address: &str, store: Arc<LentStore>) -> JoinHandle<()> {
    let channel =
        ReadingChannel::new(address, "sc_smt_x".to_owned(), store).expect("a usable address");
    tokio::spawn(async move { match channel.run().await {} })
}

async fn until_connected(reader: &MainLentReader, blob_id: Uuid) -> Vec<Uuid> {
    for _ in 0..200 {
        let holders = reader.holders(blob_id).await.expect("holders");
        if !holders.is_empty() {
            return holders;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("never connected");
}

#[tokio::test]
async fn pieces_come_over_the_programs_own_connection_and_it_comes_back_after_a_cut() {
    // Arrange
    let site = Site::new().await;
    let mut machine = site.machine().await;
    let blob_id = site.env.committed(&data(1, 9 << 20)).await;
    site.step().await;
    site.sync(&mut machine).await;
    let whole = machine.files[&blob_id].clone();
    let hub = Arc::new(LentReadingHub::default());
    let reader = Arc::new(site.reader(hub.clone()));
    let folder = TempDir::new().expect("a folder");
    let (address, server) = main_server(hub.clone(), machine.id).await;
    let program = program(&address, store(&folder, &[(blob_id, &whole)]));
    let holders = until_connected(&reader, blob_id).await;

    // Act: more reads at once than may be open, of uneven ranges.
    let reads = (0..20_u64).map(|n| {
        let (reader, id) = (Arc::clone(&reader), machine.id);
        let (offset, len) = (n * 400_001, 1 + (n as u32) * 50_003);
        tokio::spawn(async move { (offset, len, reader.read(id, blob_id, offset, len).await) })
    });
    let answers = futures_util::future::join_all(reads.collect::<Vec<_>>()).await;
    let largest = reader.read(machine.id, blob_id, 0, MAX_LENT_PIECE).await;
    let past_the_end = reader
        .read(machine.id, blob_id, whole.len() as u64 - 1, 2)
        .await;
    let unknown = reader.read(machine.id, Uuid::new_v4(), 0, 1).await;
    drop(hub.open(machine.id));
    let holders_after = until_connected(&reader, blob_id).await;
    let after = reader.read(machine.id, blob_id, 5, 10).await;

    // Assert
    assert_eq!(holders, [machine.id]);
    assert_eq!(answers.len(), 20);
    for answer in answers {
        let (offset, len, bytes) = answer.expect("read");
        let start = offset as usize;
        assert_eq!(bytes.expect("answered"), whole[start..start + len as usize]);
    }
    assert_eq!(largest.expect("answered"), whole[..MAX_LENT_PIECE as usize]);
    assert!(matches!(past_the_end, Err(LentReadError::NotHeld)));
    assert!(matches!(unknown, Err(LentReadError::NotHeld)));
    assert_eq!(holders_after, [machine.id]);
    assert_eq!(after.expect("answered"), whole[5..15]);
    program.abort();
    server.abort();
    drop(reader);
    site.finish().await;
}

#[tokio::test]
async fn holders_are_connected_computers_with_a_copy_and_the_proven_one_comes_first() {
    // Arrange
    let site = Site::new().await;
    let (blob_id, one, two) = site.away(1).await;
    let stranger = site.machine().await;
    let hub = Arc::new(LentReadingHub::default());
    let reader = site.reader(hub.clone());
    let nobody = reader.holders(blob_id).await.expect("holders");
    let _open = [&one, &two, &stranger].map(|machine: &Machine| hub.open(machine.id));

    // Act
    reader.wrong_copy(one.id, blob_id).await.expect("recorded");
    let both = reader.holders(blob_id).await.expect("holders");
    site.env
        .db
        .admin_exec(&format!(
            "UPDATE accounts SET state = 'disabled' WHERE id = '{}'",
            two.owner.account_id
        ))
        .await;
    let active = reader.holders(blob_id).await.expect("holders");
    site.lending
        .remove_own(&one.owner, one.id)
        .await
        .expect("removed");
    let also_removed = reader.holders(blob_id).await.expect("holders");

    // Assert
    assert!(nobody.is_empty());
    assert_eq!(both, [two.id, one.id]);
    assert_eq!(active, [one.id]);
    assert_eq!(also_removed, [one.id]);
    assert_eq!(site.proven(&one).await, 0);
    drop((reader, _open));
    site.finish().await;
}
