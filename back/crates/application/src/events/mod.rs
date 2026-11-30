pub mod assignment;
pub mod drafts;
pub mod evidence;
pub mod listing;

use std::future::Future;

use anyhow::Result;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::model_settings::{ModelError, ModelSelection, ModelSettingsStore};

pub enum PreparedEvent {
    Evidence(evidence::CheckedEvidence),
    Draft(Box<drafts::DraftVersion>),
}

pub struct EventMaterial {
    pub id: i64,
    pub title: Option<String>,
    pub body: Option<String>,
    pub published_at: Option<Timestamp>,
}

pub trait EventMaterialReader {
    fn event_materials(&self, channel_id: i32, ids: &[i64]) -> impl Future<Output = Result<Vec<EventMaterial>>> + Send;
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EventGrouping {
    pub groups: Vec<Vec<i64>>,
}

/// A batch of disjoint, nonempty groups accepted for storage.
#[derive(Debug)]
pub struct ReviewedGroups(Vec<Vec<i64>>);

impl ReviewedGroups {
    pub fn new(groups: Vec<Vec<i64>>) -> Option<Self> {
        let mut ids: Vec<_> = groups.iter().flatten().copied().collect();
        if groups.iter().any(Vec::is_empty) {
            return None;
        }
        validate_selection(&mut ids, 1).ok()?;
        Some(Self(EventGrouping { groups }.ordered().groups))
    }

    pub fn groups(&self) -> &[Vec<i64>] {
        &self.0
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct SavedEvent {
    pub id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merged_into: Option<i64>,
    pub material_ids: Vec<i64>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum MergeEvents {
    Merged(i64),
    Conflict,
    Missing,
}

#[derive(Debug)]
pub enum SaveEvents {
    Saved { events: Vec<SavedEvent>, created: bool },
    MissingMaterial,
    MembershipConflict,
}

pub trait EventStore {
    fn save_events(&self, channel_id: i32, groups: &ReviewedGroups) -> impl Future<Output = Result<SaveEvents>> + Send;
    fn find_event(&self, channel_id: i32, event_id: i64) -> impl Future<Output = Result<Option<SavedEvent>>> + Send;
}

pub trait EventGrouper {
    fn group(
        &self,
        selection: &ModelSelection,
        materials: Vec<EventMaterial>,
    ) -> impl Future<Output = Result<EventGrouping, ModelError>> + Send;
}

#[derive(Debug)]
pub enum GroupingError {
    InvalidSelection,
    MissingMaterial,
    MissingModel,
    Storage(anyhow::Error),
    Model(ModelError),
}

const MAX_BATCH_SIZE: usize = 8;

fn validate_selection(ids: &mut [i64], minimum: usize) -> Result<(), GroupingError> {
    if !(minimum..=MAX_BATCH_SIZE).contains(&ids.len()) {
        return Err(GroupingError::InvalidSelection);
    }
    ids.sort_unstable();
    if ids[0] <= 0 || ids.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(GroupingError::InvalidSelection);
    }
    Ok(())
}

impl EventGrouping {
    fn validate(self, selected: &[i64]) -> Result<Self, ModelError> {
        let mut members: Vec<_> = self.groups.iter().flatten().copied().collect();
        members.sort_unstable();
        if members != selected || self.groups.iter().any(Vec::is_empty) {
            return Err(ModelError::Provider);
        }
        Ok(self.ordered())
    }

    fn ordered(mut self) -> Self {
        for group in &mut self.groups {
            group.sort_unstable();
        }
        self.groups.sort_unstable_by_key(|group| group[0]);
        self
    }
}

pub async fn preview(
    store: &(impl EventMaterialReader + ModelSettingsStore),
    grouper: &impl EventGrouper,
    channel_id: i32,
    mut ids: Vec<i64>,
) -> Result<EventGrouping, GroupingError> {
    validate_selection(&mut ids, 2)?;
    let materials = store
        .event_materials(channel_id, &ids)
        .await
        .map_err(GroupingError::Storage)?;
    if materials.len() != ids.len() {
        return Err(GroupingError::MissingMaterial);
    }
    let selection = store
        .model_selection()
        .await
        .map_err(GroupingError::Storage)?
        .ok_or(GroupingError::MissingModel)?;
    grouper
        .group(&selection, materials)
        .await
        .map_err(GroupingError::Model)?
        .validate(&ids)
        .map_err(GroupingError::Model)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_requires_two_to_eight_distinct_positive_ids() {
        for mut ids in [vec![], vec![1], vec![1, 1], vec![-1, 2], vec![1, 0], (1..=9).collect()] {
            assert!(validate_selection(&mut ids, 2).is_err());
        }
        let mut ids: Vec<_> = (1..=8).rev().collect();
        validate_selection(&mut ids, 2).unwrap();
        assert_eq!(ids, (1..=8).collect::<Vec<_>>());
    }

    #[test]
    fn reviewed_groups_accept_singletons_and_reject_invalid_membership() {
        let batch = ReviewedGroups::new(vec![vec![5, 4], vec![2]]).unwrap();
        assert_eq!(batch.groups(), [vec![2], vec![4, 5]]);
        assert!(ReviewedGroups::new(vec![vec![1]]).is_some());
        for groups in [
            vec![],
            vec![vec![], vec![1]],
            vec![vec![1], vec![1]],
            vec![vec![0]],
            vec![(1..=9).collect()],
        ] {
            assert!(ReviewedGroups::new(groups).is_none());
        }
    }

    #[test]
    fn requires_an_exact_partition_and_orders_it_by_material_id() {
        let selected = [1, 5, 7];
        let grouping = EventGrouping {
            groups: vec![vec![7], vec![5, 1]],
        };
        assert_eq!(grouping.validate(&selected).unwrap().groups, [vec![1, 5], vec![7]]);
        for groups in [
            vec![vec![1], vec![7]],
            vec![vec![1, 5], vec![1, 7]],
            vec![vec![1, 5, 8]],
            vec![vec![], vec![1, 5, 7]],
        ] {
            assert!(EventGrouping { groups }.validate(&selected).is_err());
        }
    }
}
