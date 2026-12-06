//! Schema-declared planar image pyramids (ADR-0068). No source resolution or decoding.
use crate::block::{
    array::{resolve_level_geometry, ArraySpec},
    BlockKind,
};
use crate::{Error, Manifest, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Allowed logical samples for one explicitly named sample model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SampleModel {
    /// Allowed logical dtypes; storage widening does not change these.
    pub dtypes: Vec<String>,
    /// Fixed channel count, or any positive count when absent.
    pub channels: Option<u64>,
    /// Fixed ordered identities, or producer-declared distinct non-empty identities when empty.
    pub names: Vec<String>,
}

/// Declarative contract for a numbered planar pyramid, pinned source and inline recipe.
/// Unknown contract keys are refused. Absent contracts leave generic arrays permissive.
/// Source edges are checked structurally, without resolving or verifying parents. Ingest owns
/// parent verification and conversion facts (#1078, ADR-0068 step 7). Recipe entries must be
/// non-empty objects, arrays or strings; booleans and numbers are refused.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PyramidContract {
    /// Block prefix; levels are exactly `prefix/0` through `prefix/(N-1)`.
    pub prefix: String,
    /// Storage axes, including the final channel axis. Array payloads use C order.
    pub axes: Vec<String>,
    /// Explicit planar affine binding.
    pub spatial_axes: Vec<String>,
    /// Required physical unit, convention and space, in that order.
    pub frame: [String; 3],
    /// Metadata key selecting an explicit sample model.
    pub model_field: String,
    /// Metadata key carrying ordered channel identities.
    pub names_field: String,
    /// Supported logical sample models.
    pub models: BTreeMap<String, SampleModel>,
    /// At least one edge must have this role, a non-empty reference and a blake3 seal pin.
    pub source_role: String,
    /// Required non-empty inline config objects, arrays or strings; booleans/numbers are refused.
    pub config_keys: Vec<String>,
}
impl PyramidContract {
    pub(crate) fn check(&self, m: &Manifest) -> Result<()> {
        let bad = |reason: &str| Error::PyramidContract {
            reason: reason.into(),
        };
        let model = m
            .metadata
            .get(&self.model_field)
            .and_then(|v| v.as_str())
            .and_then(|name| self.models.get(name))
            .ok_or_else(|| bad("unsupported or missing sample model"))?;
        let names = m
            .metadata
            .get(&self.names_field)
            .and_then(|v| v.as_array())
            .ok_or_else(|| bad("ordered channel names are required"))?;
        let mut identities = BTreeSet::new();
        if names.is_empty()
            || names.iter().any(|n| {
                n.as_str()
                    .is_none_or(|s| s.trim().is_empty() || !identities.insert(s))
            })
            || (!model.names.is_empty() && names != &model.names)
        {
            return Err(bad("invalid channel identities"));
        }
        let mut levels = BTreeMap::new();
        for b in &m.blocks {
            if b.kind == BlockKind::ChunkIndex {
                continue;
            }
            let index = b
                .name
                .as_str()
                .strip_prefix(&format!("{}/", self.prefix))
                .and_then(|s| s.parse::<usize>().ok().filter(|i| i.to_string() == s))
                .ok_or_else(|| bad("only canonical numbered image blocks are allowed"))?;
            if b.kind != BlockKind::Array || levels.contains_key(&index) {
                return Err(bad("image levels must be unique arrays"));
            }
            let spec: ArraySpec =
                serde_json::from_value(b.spec.clone()).map_err(|_| bad("invalid array spec"))?;
            let wf = spec
                .world_frame
                .as_ref()
                .ok_or_else(|| bad("world_frame is required"))?;
            if spec.axes != self.axes
                || spec.shape.len() != 3
                || spec.shape.contains(&0)
                || spec.spatial_axes.as_ref() != Some(&self.spatial_axes)
                || [&wf.unit, &wf.convention, &wf.space]
                    != [&self.frame[0], &self.frame[1], &self.frame[2]]
                || !model.dtypes.contains(&spec.dtype)
                || spec.shape[2] != names.len() as u64
                || model.channels.is_some_and(|c| c != spec.shape[2])
            {
                return Err(bad(
                    "image layout, geometry or samples violate the declared contract",
                ));
            }
            levels.insert(index, spec);
        }
        if levels.is_empty() || levels.keys().copied().ne(0..levels.len()) {
            return Err(bad(
                "a non-empty contiguous pyramid starting at level 0 is required",
            ));
        }
        let levels: Vec<_> = levels.into_values().collect();
        if levels.iter().any(|s| s.dtype != levels[0].dtype) {
            return Err(bad("level dtypes must agree"));
        }
        resolve_level_geometry(&levels)?;
        let is_hex =
            |h: &str| h.len() == 64 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        let edges: Vec<_> = m
            .sources
            .iter()
            .filter(|s| s.role == self.source_role)
            .collect();
        if edges.is_empty()
            || edges.iter().any(|s| {
                s.reference.trim().is_empty()
                    || s.content_hash
                        .as_deref()
                        .and_then(|h| h.strip_prefix("blake3:"))
                        .is_none_or(|h| !is_hex(h))
            })
        {
            return Err(bad(
                "a source edge with a lineage reference and canonical blake3 seal pin is required",
            ));
        }
        let config = m
            .generation
            .as_ref()
            .ok_or_else(|| bad("inline generation config is required"))?;
        for key in &self.config_keys {
            let empty = match config.config.get(key) {
                None | Some(serde_json::Value::Null) => true,
                Some(serde_json::Value::String(s)) => s.trim().is_empty(),
                Some(serde_json::Value::Array(a)) => a.is_empty(),
                Some(serde_json::Value::Object(o)) => o.is_empty(),
                Some(serde_json::Value::Bool(_) | serde_json::Value::Number(_)) => {
                    return Err(bad(&format!(
                        "recipe entry '{key}' must be an object, array or string"
                    )));
                }
            };
            if empty {
                return Err(bad(&format!("non-empty recipe entry '{key}' is required")));
            }
        }
        Ok(())
    }
}
