//! The alignment-group registry (`fullLayout._alignmentOpts`): a port of
//! src/traces/scatter/grouping_defaults.js, shared by every trace module
//! that groups positions (bar now; box, violin, histogram and funnel run
//! the same function).
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.

use std::collections::HashMap;

use crate::native::model::Orientation;

/// One `alignmentGroups[alignmentgroup]` entry. Only `offsetGroups` is
/// kept: no ported module reads the group's `traces` or `alignmentIndex`
/// (box offsets come from crossTraceCalc's own grouping).
#[derive(Debug, Default)]
struct AlignmentGroup {
    /// `offsetGroups`: offsetgroup → `offsetIndex`.
    offset_groups: HashMap<String, usize>,
}

/// `fullLayout._alignmentOpts` for the one subplot: keyed by
/// `getAxisGroup(fullLayout, posAxId) + orientation` (one x and one y axis,
/// so the orientation alone) and `alignmentgroup`.
#[derive(Debug, Default)]
pub(crate) struct AlignmentGroups {
    groups: HashMap<(Orientation, String), AlignmentGroup>,
}

impl AlignmentGroups {
    /// Port of grouping_defaults.js `handleGroupingDefaults` once the
    /// trace's `alignmentgroup` and `offsetgroup` are coerced: registers
    /// a trace and returns its `_offsetIndex`. In barmode `'group'`
    /// (`group_mode`) a trace without `offsetgroup` gets its own slot,
    /// index 0; otherwise such traces share the `''` offset group.
    pub(crate) fn handle(
        &mut self,
        orientation: Orientation,
        alignmentgroup: &str,
        offsetgroup: &str,
        group_mode: bool,
    ) -> usize {
        let group = self
            .groups
            .entry((orientation, alignmentgroup.to_string()))
            .or_default();
        if !group_mode || !offsetgroup.is_empty() {
            let n = group.offset_groups.len();
            *group
                .offset_groups
                .entry(offsetgroup.to_string())
                .or_insert(n)
        } else {
            0
        }
    }

    /// `Object.keys(offsetGroups).length` of a trace's alignment group,
    /// which crossTraceCalc reads after every module's defaults; 0 for a
    /// group no trace was registered in.
    pub(crate) fn n_offset_groups(&self, orientation: Orientation, alignmentgroup: &str) -> usize {
        self.groups
            .get(&(orientation, alignmentgroup.to_string()))
            .map_or(0, |g| g.offset_groups.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_indices_follow_grouping_defaults() {
        let mut g = AlignmentGroups::default();
        // barmode group: no offsetgroup → index 0, no slot.
        assert_eq!(g.handle(Orientation::V, "", "", true), 0);
        assert_eq!(g.handle(Orientation::V, "", "a", true), 0);
        assert_eq!(g.handle(Orientation::V, "", "b", true), 1);
        assert_eq!(g.handle(Orientation::V, "", "a", true), 0);
        assert_eq!(g.n_offset_groups(Orientation::V, ""), 2);
        // other modes: traces without offsetgroup share ''.
        assert_eq!(g.handle(Orientation::H, "", "", false), 0);
        assert_eq!(g.handle(Orientation::H, "", "x", false), 1);
        assert_eq!(g.n_offset_groups(Orientation::H, ""), 2);
        assert_eq!(g.handle(Orientation::H, "k", "", false), 0);
        assert_eq!(g.n_offset_groups(Orientation::H, "k"), 1);
        assert_eq!(g.n_offset_groups(Orientation::V, "zz"), 0);
    }
}
