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
    Compared {
        matching_event_ids: &'a [i64],
        candidates: &'a [Candidate],
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Assignment {
    Assigned(i64),
    Ambiguous(Vec<i64>),
    Missing,
    Conflict,
}

pub trait AssignmentStore {
    fn material_event(&self, channel_id: i32, material_id: i64) -> impl Future<Output = Result<MaterialEvent>> + Send;
    fn candidates(&self, channel_id: i32, material_id: i64) -> impl Future<Output = Result<Vec<Candidate>>> + Send;
    fn assign(
        &self,
        channel_id: i32,
        material_id: i64,
        decision: Decision<'_>,
    ) -> impl Future<Output = Result<Assignment>> + Send;
}

fn matching_events(grouping: &EventGrouping, material_id: i64, candidates: &[Candidate]) -> Vec<i64> {
    // preview has already verified that each submitted material occurs exactly once.
    let group = grouping
        .groups
        .iter()
        .find(|group| group.contains(&material_id))
        .unwrap();
    candidates
        .iter()
        .filter(|candidate| group.contains(&candidate.material_id))
        .map(|candidate| candidate.event_id)
        .collect()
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
    let comparison = compare(store, grouper, channel_id, material_id).await?;
    store
        .assign(channel_id, material_id, comparison.decision())
        .await
        .map_err(GroupingError::Storage)
}

pub struct Comparison {
    matching_event_ids: Vec<i64>,
    candidates: Vec<Candidate>,
}

impl Comparison {
    pub fn decision(&self) -> Decision<'_> {
        Decision::Compared {
            matching_event_ids: &self.matching_event_ids,
            candidates: &self.candidates,
        }
    }
}

pub async fn compare(
    store: &(impl AssignmentStore + EventMaterialReader + ModelSettingsStore),
    grouper: &impl EventGrouper,
    channel_id: i32,
    material_id: i64,
) -> Result<Comparison, GroupingError> {
    let candidates = store
        .candidates(channel_id, material_id)
        .await
        .map_err(GroupingError::Storage)?;
    let matching_event_ids = if candidates.is_empty() {
        Vec::new()
    } else if let Some(candidate) = candidates.iter().find(|c| c.material_id == material_id) {
        // The material was assigned after the caller checked its membership.
        vec![candidate.event_id]
    } else {
        let mut ids: Vec<_> = candidates.iter().map(|candidate| candidate.material_id).collect();
        ids.push(material_id);
        let grouping = super::preview(store, grouper, channel_id, ids).await?;
        matching_events(&grouping, material_id, &candidates)
    };
    Ok(Comparison {
        candidates,
        matching_event_ids,
    })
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
        let classify = |groups| matching_events(&EventGrouping { groups }, 1, &candidates);
        assert!(classify(vec![vec![1], vec![2, 3]]).is_empty());
        assert_eq!(classify(vec![vec![1, 3], vec![2]]), [30]);
        assert_eq!(classify(vec![vec![1, 3, 2]]), [20, 30]);
    }
}
