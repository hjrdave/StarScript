//! Save as Template: the open Map's look written to a templates folder, for New Map to list.

use std::path::Path;

use starscript_core::{DefaultGroups, Map, MapTemplate, TemplateError};

/// Writes `map`'s look (background, shore and lake styles, Label styles and Groups, without
/// their Objects) as a template called `name` into `dir`, the user templates folder, never
/// replacing a template already there. `default_groups` are the Groups new Objects go into in
/// Maps made from it. Returns the template as saved. With no `dir` (the platform has no user
/// data folder) it fails with [`TemplateError::NoUserFolder`].
pub fn save_as_template(
    map: &Map,
    default_groups: DefaultGroups,
    name: &str,
    dir: Option<&Path>,
) -> Result<MapTemplate, TemplateError> {
    let dir = dir.ok_or(TemplateError::NoUserFolder)?;
    MapTemplate::from_map(name, map, default_groups).save_to(dir)
}
