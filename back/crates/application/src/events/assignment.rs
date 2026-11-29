use std::future::Future;

use anyhow::Result;

use super::{EventGrouper, EventGrouping, EventMaterialReader, GroupingError, MAX_BATCH_SIZE};
use crate::model_settings::ModelSettingsStore;

pub const MAX_CANDIDATES: usize = MAX_BATCH_SIZE - 1;

#[derive(Debug, PartialEq, Eq)]
pub struct Candidate {
    pub event_id: i64,
    pub material_id: i64,
}

pub enum MaterialEvent {
    Missing,
    Assigned(i64),
    Unassigned,
}

pub enum Decision<'a> {
    Reviewed(i64),
    Matched {
        event_id: Option<i64>,
        candidates: &'a [Candidate],
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Assignment {
    Assigned(i64),
    Missing,
    Conflict,
}

pub trait AssignmentStore {
    fn material_event(&self, channel_id: i32, material_id: i64) -> impl Future<Output = Result<MaterialEvent>> + Send;
    fn candidates(&self, channel_id: i32) -> impl Future<Output = Result<Vec<Candidate>>> + Send;
    fn assign(
        &self,
        channel_id: i32,
        material_id: i64,
        decision: Decision<'_>,
    ) -> impl Future<Output = Result<Assignment>> + Send;
}

enum Match {
    New,
    Existing(i64),
    Ambiguous,
}

fn matching_event(grouping: &EventGrouping, material_id: i64, candidates: &[Candidate]) -> Match {
    // preview has already verified that each submitted material occurs exactly once.
    let group = grouping
        .groups
        .iter()
        .find(|group| group.contains(&material_id))
        .unwrap();
    let mut matches = candidates
        .iter()
        .filter(|candidate| group.contains(&candidate.material_id));
    match (matches.next(), matches.next()) {
        (None, _) => Match::New,
        (Some(candidate), None) => Match::Existing(candidate.event_id),
        _ => Match::Ambiguous,
    }
}

pub async fn classify(
    store: &(impl AssignmentStore + EventMaterialReader + ModelSettingsStore),
    grouper: &impl EventGrouper,
    channel_id: i32,
    material_id: i64,
) -> Result<Assignment, GroupingError> {
    match store
        .material_event(channel_id, material_id)
        .await
        .map_err(GroupingError::Storage)?
    {
        MaterialEvent::Missing => return Ok(Assignment::Missing),
        MaterialEvent::Assigned(id) => return Ok(Assignment::Assigned(id)),
        MaterialEvent::Unassigned => {}
    }
    let candidates = store.candidates(channel_id).await.map_err(GroupingError::Storage)?;
    let event_id = if candidates.is_empty() {
        None
    } else {
        // A concurrent assignment can make this material a representative between the two reads.
        if let Some(candidate) = candidates.iter().find(|candidate| candidate.material_id == material_id) {
            return Ok(Assignment::Assigned(candidate.event_id));
        }
        let mut ids: Vec<_> = candidates.iter().map(|candidate| candidate.material_id).collect();
        ids.push(material_id);
        let grouping = super::preview(store, grouper, channel_id, ids).await?;
        match matching_event(&grouping, material_id, &candidates) {
            Match::New => None,
            Match::Existing(id) => Some(id),
            Match::Ambiguous => return Ok(Assignment::Conflict),
        }
    };
    store
        .assign(
            channel_id,
            material_id,
            Decision::Matched {
                event_id,
                candidates: &candidates,
            },
        )
        .await
        .map_err(GroupingError::Storage)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_incoming_articles_group_determines_its_event() {
        let candidates = [
            Candidate {
                event_id: 20,
                material_id: 2,
            },
            Candidate {
                event_id: 30,
                material_id: 3,
            },
        ];
        let classify = |groups| matching_event(&EventGrouping { groups }, 1, &candidates);
        assert!(matches!(classify(vec![vec![1], vec![2, 3]]), Match::New));
        assert!(matches!(classify(vec![vec![1, 3], vec![2]]), Match::Existing(30)));
        assert!(matches!(classify(vec![vec![1, 2, 3]]), Match::Ambiguous));
    }
}
