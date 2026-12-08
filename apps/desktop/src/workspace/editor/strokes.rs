use super::*;

impl Editor {
    /// What a land brush stroke would be called in the undo history. The land brush only
    /// makes or changes Landmasses, so it is always land.
    pub fn brush_label(&self, erase: bool) -> &'static str {
        if erase { "Erase Land" } else { "Paint Land" }
    }

    /// The Landmass a land brush stroke adds to, whatever it covers: the last selected
    /// Landmass, as [`land::brush_command`] picks it. A stroke's new Landmass becomes the
    /// Selection, so after the first stroke this is the land being painted. `None` with no
    /// Landmass selected, when a stroke adds to the Landmass under its start or makes a new one.
    pub fn land_brush_target(&self) -> Option<Id> {
        self.selection.iter().rev().copied().find(|&id| {
            matches!(
                self.map.node(id),
                Some(Node::Object(o)) if matches!(o.kind, ObjectKind::Landmass(_))
            )
        })
    }

    /// Finishes the land brush stroke whose gesture `id` opened: runs the one Command the brush
    /// rules choose ([`land::brush_command`]) and commits it as the gesture's Undo step. A new
    /// Landmass becomes the Selection, so the next stroke merges into it. A stroke that changes
    /// nothing, or is refused, leaves no Undo step.
    pub fn finish_brush_stroke(&mut self, id: GestureId, stroke: BrushStroke) {
        let new_id = Id::new();
        let group = self.placement_parent(Placing::Land);
        let planned = land::brush_command(
            &self.map,
            self.caches.roughness(),
            &self.selection,
            group,
            stroke,
            new_id,
        );
        self.commit_stroke(id, planned, new_id);
    }

    /// Runs a brush stroke's planned Command as the gesture `id`'s Undo step, and selects the
    /// Object it creates, if any, so the next stroke extends it. Nothing planned, or a refused
    /// Command, leaves no Undo step. Whether the stroke made one.
    /// A new Landmass takes the session's "new Landmass" settings, in the same Undo step.
    fn commit_stroke(&mut self, id: GestureId, planned: Option<Command>, new_id: Id) -> bool {
        let Some(mut command) = planned else {
            self.cancel_gesture(id);
            return false;
        };
        let creates = matches!(
            command,
            Command::CreateLandmass { .. } | Command::CreateLake { .. }
        );
        let mut settings = Vec::new();
        if let Command::CreateLandmass { fill, .. } = &mut command {
            let draft = &self.new_landmass;
            if draft.fill.is_some() {
                *fill = draft.fill;
            }
            settings = draft_settings(draft, new_id);
        }
        if self.gesture(&id, command) && settings.into_iter().all(|c| self.gesture(&id, c)) {
            if creates {
                self.select(vec![new_id]);
            }
            self.end_gesture(id);
            true
        } else {
            self.cancel_gesture(id);
            false
        }
    }

    /// The area, with its rough shoreline, that finishing `stroke` now would add or cut away,
    /// for the live preview. It plans the same Command a release would run
    /// ([`land::brush_command`], or [`land::water_command`]), so the two can't disagree. `None`
    /// when the stroke changes nothing.
    pub fn brush_preview(&mut self, stroke: BrushStroke, water: bool) -> Option<MultiPolygon> {
        let new_id = Id::new();
        let group = self.placement_parent(Placing::Land);
        let planned = if water {
            land::water_command(
                &self.map,
                self.caches.roughness(),
                &self.selection,
                group,
                stroke,
                new_id,
            )
        } else {
            land::brush_command(
                &self.map,
                self.caches.roughness(),
                &self.selection,
                group,
                stroke,
                new_id,
            )
        }?;
        self.planned_preview(&planned)
    }

    /// The live preview of `planned`. A new Landmass is roughened with the "new Landmass"
    /// Roughness when one is set, as the finished stroke will be.
    fn planned_preview(&mut self, planned: &Command) -> Option<MultiPolygon> {
        if let (Command::CreateLandmass { geometry, .. }, Some(roughness)) =
            (planned, &self.new_landmass.roughness)
        {
            return Some(starscript_core::roughen(geometry, roughness));
        }
        land::preview_area(&self.map, self.caches.roughness(), planned)
    }

    /// What a Raise or Lower stroke would be called in the undo history.
    pub fn sculpt_label(lower: bool) -> &'static str {
        if lower { "Lower Land" } else { "Raise Land" }
    }

    /// A Raise (or with `lower`, Lower) stroke starting now, with that mode's settings, on the
    /// Landmasses the brush rules would edit (ADR 0024). Its noise is seeded by the Map's
    /// Roughness seed, so it is fixed in Canvas space and later passes deepen the same bays.
    pub fn begin_sculpt(&self, lower: bool, canvas_units_per_pixel: f64) -> land::Sculpt {
        let settings = *self.sculpt_settings(lower);
        let brush = land::SculptBrush {
            radius: settings.size / 2.0,
            strength: settings.strength,
            irregularity: settings.irregularity,
            lower,
            seed: self.map.defaults().roughness.seed,
        };
        let group = self.placement_parent(Placing::Land);
        land::Sculpt::new(
            &self.map,
            &self.selection,
            group,
            brush,
            canvas_units_per_pixel,
        )
    }

    /// The Command finishing `sculpt` now would run, by the Paint and Erase rules.
    fn plan_sculpt(&mut self, sculpt: &land::Sculpt, new_id: Id) -> Option<Command> {
        let group = self.placement_parent(Placing::Land);
        sculpt.command(
            &self.map,
            self.caches.roughness(),
            &self.selection,
            group,
            new_id,
        )
    }

    /// The area, with its rough shoreline, that finishing `sculpt` now would add or cut away,
    /// for the live preview, from the same Command a release would run. `None` when the stroke
    /// changes nothing yet.
    pub fn sculpt_preview(&mut self, sculpt: &land::Sculpt) -> Option<MultiPolygon> {
        let planned = self.plan_sculpt(sculpt, Id::new())?;
        self.planned_preview(&planned)
    }

    /// Finishes the Raise or Lower stroke whose gesture `id` opened, as one Undo step. A new
    /// Landmass becomes the Selection, so the next stroke builds on it. A stroke that changes
    /// nothing, or is refused, leaves no Undo step.
    pub fn finish_sculpt_stroke(&mut self, id: GestureId, sculpt: &land::Sculpt) {
        let new_id = Id::new();
        let planned = self.plan_sculpt(sculpt, new_id);
        self.commit_stroke(id, planned, new_id);
    }

    /// What a water brush stroke would be called in the undo history.
    pub fn water_label(erase: bool) -> &'static str {
        if erase { "Erase Water" } else { "Paint Water" }
    }

    /// Finishes the water brush stroke whose gesture `id` opened, as [`Self::finish_brush_stroke`]
    /// does for land: one Command ([`land::water_command`]) as the gesture's Undo step. With no
    /// Group active, a new Lake goes at the top level. A new Lake becomes the Selection, so the
    /// next stroke extends it. A committed paint stroke moves the Lake Brush on to its next
    /// seed, so the next Lake has a shape of its own; an erase, or a stroke that changes
    /// nothing, keeps it.
    pub fn finish_water_stroke(&mut self, id: GestureId, stroke: BrushStroke) {
        let erase = stroke.erase;
        let new_id = Id::new();
        let group = self.placement_parent(Placing::Land);
        let planned = land::water_command(
            &self.map,
            self.caches.roughness(),
            &self.selection,
            group,
            stroke,
            new_id,
        );
        if self.commit_stroke(id, planned, new_id) && !erase {
            self.brush_settings_mut().roll_lake_seed();
        }
    }
}

/// The Commands that give the new Landmass `id` the draft's Fill style, Roughness and Shore
/// style: one for each that is set.
fn draft_settings(draft: &NewLandmass, id: Id) -> Vec<Command> {
    let mut settings = Vec::new();
    if let Some(style) = &draft.fill_style {
        settings.push(Command::SetFillStyle {
            ids: vec![id],
            style: Some(style.clone()),
        });
    }
    if let Some(roughness) = &draft.roughness {
        settings.push(Command::SetRoughness {
            ids: vec![id],
            roughness: Some(roughness.clone()),
        });
    }
    if let Some(shore) = &draft.shore {
        settings.push(Command::SetShore {
            ids: vec![id],
            shore: Some(shore.clone()),
        });
    }
    settings
}
