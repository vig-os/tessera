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
/// Loading refuses empty prefixes, model sets or dtype lists, and incompatible fixed channel names.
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
fn bad(reason: impl Into<String>) -> Error {
    Error::PyramidContract {
        reason: reason.into(),
    }
}
fn equal<T: PartialEq + std::fmt::Debug>(i: usize, rule: &str, got: T, want: T) -> Result<()> {
    if got != want {
        return Err(bad(format!(
            "level {i} {rule} is {got:?}, expected {want:?}"
        )));
    }
    Ok(())
}
impl PyramidContract {
    pub(crate) fn check_definition(&self) -> Result<()> {
        if self.prefix.trim().is_empty() {
            return Err(bad(format!(
                "pyramid prefix {:?} must be non-empty",
                self.prefix
            )));
        }
        if self.models.is_empty() {
            return Err(bad("pyramid models must be non-empty"));
        }
        for (name, model) in &self.models {
            if model.dtypes.is_empty() {
                return Err(bad(format!("model {name:?} dtypes must be non-empty")));
            }
            if model.channels.is_some_and(|c| {
                c == 0 || (!model.names.is_empty() && c != model.names.len() as u64)
            }) {
                return Err(bad(format!(
                    "model {name:?} channels {:?} conflict with fixed names {:?}",
                    model.channels, model.names
                )));
            }
        }
        Ok(())
    }
    pub(crate) fn check(&self, m: &Manifest) -> Result<()> {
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
        {
            return Err(bad(format!(
                "channel_names {names:?} must be distinct non-empty strings"
            )));
        }
        if !model.names.is_empty() && names != &model.names {
            return Err(bad(format!(
                "channel_names {names:?} must equal {:?}",
                model.names
            )));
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
            equal(index, "shape rank", spec.shape.len(), 3)?;
            if spec.shape.contains(&0) {
                return Err(bad(format!(
                    "level {index} shape {:?} must have positive extents",
                    spec.shape
                )));
            }
            equal(index, "axes", &spec.axes, &self.axes)?;
            let binding = Some(&self.spatial_axes);
            equal(index, "spatial_axes", spec.spatial_axes.as_ref(), binding)?;
            equal(index, "frame units", &wf.unit, &self.frame[0])?;
            equal(index, "frame convention", &wf.convention, &self.frame[1])?;
            equal(index, "frame space", &wf.space, &self.frame[2])?;
            let channels = spec.shape[2];
            equal(index, "channel_names count", names.len() as u64, channels)?;
            if let Some(c) = model.channels {
                equal(index, "model channels", channels, c)?;
            }
            if !model.dtypes.contains(&spec.dtype) {
                return Err(bad(format!(
                    "level {index} dtype {:?} is not allowed: {:?}",
                    spec.dtype, model.dtypes
                )));
            }
            levels.insert(index, spec);
        }
        if levels.is_empty() || levels.keys().copied().ne(0..levels.len()) {
            return Err(bad(
                "a non-empty contiguous pyramid starting at level 0 is required",
            ));
        }
        let levels: Vec<_> = levels.into_values().collect();
        for (index, spec) in levels.iter().enumerate().skip(1) {
            if spec.dtype != levels[0].dtype {
                return Err(bad(format!(
                    "level {index} dtype {:?} differs from level 0 {:?}",
                    spec.dtype, levels[0].dtype
                )));
            }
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
                    return Err(bad(format!(
                        "recipe entry '{key}' must be an object, array or string"
                    )));
                }
            };
            if empty {
                return Err(bad(format!("non-empty recipe entry '{key}' is required")));
            }
        }
        Ok(())
    }
}
