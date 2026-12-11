mod away;
mod first;
mod restored;

use std::collections::{BTreeMap, BTreeSet};

use sync_core_proto::Cursor;

use super::FirstSyncMerger;
use crate::change_applier::tests::{Device, applier_setup, device, with};
use crate::local_index::{MergeKind, PairState};
use crate::pair_worker::Stop;
use crate::pair_worker::tests::server::{ROOT, hash_of};
use crate::pair_worker::tests::{LARGE, SMALL, fixture_on};

impl Device {
    /// The feed cannot say what changed; it goes on from now.
    fn owes(&mut self, kind: MergeKind) {
        self.is_up_to_date();
        let index = &self.fx.index;
        index.owe_merge(kind, Cursor::new(2, 0)).expect("owed");
    }

    async fn try_merge(&self) -> Result<bool, Stop> {
        let run = self.fx.link.start_run().expect("idle");
        FirstSyncMerger::new(applier_setup(&self.fx))
            .merge(run)
            .await
    }

    async fn merge(&self) {
        assert!(self.try_merge().await.expect("merge"), "the pair is merged");
    }

    /// Everything on disk and in the index is looked at, as after a start.
    async fn rescan(&self) {
        let entries = self.fx.index.entries(self.fx.pair_id).expect("entries");
        let mut paths: BTreeSet<String> = entries.into_iter().map(|e| e.rel_path).collect();
        paths.extend(self.paths());
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        let gone = self.fx.changes(&paths).await;
        let gone: Vec<&str> = gone.iter().map(String::as_str).collect();
        self.fx.deletes(&gone).await;
    }

    /// The merge and what follows it, until nothing is left to do.
    async fn settle(&mut self) {
        self.merge().await;
        let mut waiting = self.pull().await;
        for _ in 0..3 {
            self.rescan().await;
            waiting = self.pull().await;
        }
        assert_eq!(waiting, 0);
    }

    fn contents(&self) -> BTreeMap<String, Vec<u8>> {
        let files = self.paths().into_iter();
        files
            .filter_map(|path| Some((path.clone(), self.fx.fs.read(&path)?)))
            .collect()
    }
}

fn files(expected: &[(&str, &[u8])]) -> BTreeMap<String, Vec<u8>> {
    let owned = |(path, data): &(&str, &[u8])| ((*path).to_owned(), data.to_vec());
    expected.iter().map(owned).collect()
}
