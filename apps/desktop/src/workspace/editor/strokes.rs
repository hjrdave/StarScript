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
        self.session.selection().iter().rev().copied().find(|&id| {
            matches!(
                self.session.map().node(id),
                Some(Node::Object(o)) if matches!(o.kind, ObjectKind::Landmass(_))
            )
        })
    }

    /// The Layer the Water Brush's layer row shows and its Fill and Shore tabs edit (#1005): in
    /// Lake mode the last selected Lake, which strokes add to; in River mode the last selected
    /// River; in Erase whichever Lake or River was selected last. `None` when there is none.
    pub fn water_brush_target(&self) -> Option<Id> {
        let mode = self.water_mode();
        self.session.selection().iter().rev().copied().find(|&id| {
            let Some(Node::Object(o)) = self.session.map().node(id) else {
                return false;
            };
            match mode {
                WaterMode::Lake => matches!(o.kind, ObjectKind::Lake(_)),
                WaterMode::River => matches!(o.kind, ObjectKind::River(_)),
                WaterMode::Erase => o.kind.is_water(),
            }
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
            self.session.map(),
            self.caches.roughness(),
            self.session.selection(),
            group,
            stroke,
            new_id,
        );
        self.commit_stroke(id, planned.into_iter().collect(), new_id);
    }

    /// Runs a brush stroke's planned Commands as the gesture `id`'s Undo step, and selects the
    /// Object it creates, if any, so the next stroke extends it. Nothing planned, or a refused
    /// Command, leaves no Undo step. Whether the stroke made one.
    /// A new Landmass or Lake takes the session's settings for its kind, in the same Undo step.
    fn commit_stroke(&mut self, id: GestureId, planned: Vec<Command>, new_id: Id) -> bool {
        if planned.is_empty() {
            self.cancel_gesture(id);
            return false;
        }
        let mut creates = false;
        let mut commands = Vec::with_capacity(planned.len());
        for mut command in planned {
            let kind = match &command {
                Command::CreateLandmass { .. } => Some(DraftKind::Landmass),
                Command::CreateLake { .. } => Some(DraftKind::Lake),
                _ => None,
            };
            let Some(kind) = kind else {
                commands.push(command);
                continue;
            };
            creates = true;
            let draft = self.new_object(kind);
            if let Command::CreateLandmass { fill, .. } | Command::CreateLake { fill, .. } =
                &mut command
                && draft.fill.is_some()
            {
                *fill = draft.fill;
            }
            let settings = draft.settings_for(new_id);
            commands.push(command);
            commands.extend(settings);
        }
        if commands.into_iter().all(|c| self.gesture(&id, c)) {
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
        if water {
            let planned = land::water_command(
                self.session.map(),
                self.caches.roughness(),
                self.session.selection(),
                group,
                stroke,
                new_id,
            );
            if let [planned] = &planned[..] {
                return self.planned_preview(planned);
            }
            return land::water_preview(self.session.map(), self.caches.roughness(), &planned);
        }
        let planned = land::brush_command(
            self.session.map(),
            self.caches.roughness(),
            self.session.selection(),
            group,
            stroke,
            new_id,
        )?;
        self.planned_preview(&planned)
    }

    /// The live preview of `planned`. A new Landmass or Lake is roughened with its draft's
    /// Roughness when one is set, as the finished stroke will be.
    fn planned_preview(&mut self, planned: &Command) -> Option<MultiPolygon> {
        let draft = match planned {
            Command::CreateLandmass { geometry, .. } => Some((geometry, DraftKind::Landmass)),
            Command::CreateLake { geometry, .. } => Some((geometry, DraftKind::Lake)),
            _ => None,
        };
        if let Some((geometry, kind)) = draft
            && let Some(roughness) = &self.new_object(kind).roughness
        {
            return Some(starscript_core::roughen(geometry, roughness));
        }
        // The water preview covers every brush Command, River cuts included.
        land::water_preview(
            self.session.map(),
            self.caches.roughness(),
            std::slice::from_ref(planned),
        )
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
            seed: self.session.map().defaults().roughness.seed,
        };
        let group = self.placement_parent(Placing::Land);
        land::Sculpt::new(
            self.session.map(),
            self.session.selection(),
            group,
            brush,
            canvas_units_per_pixel,
        )
    }

    /// The Command finishing `sculpt` now would run, by the Paint and Erase rules.
    fn plan_sculpt(&mut self, sculpt: &land::Sculpt, new_id: Id) -> Option<Command> {
        let group = self.placement_parent(Placing::Land);
        sculpt.command(
            self.session.map(),
            self.caches.roughness(),
            self.session.selection(),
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
        self.commit_stroke(id, planned.into_iter().collect(), new_id);
    }

    /// What a water brush stroke would be called in the undo history.
    pub fn water_label(erase: bool) -> &'static str {
        if erase { "Erase Water" } else { "Paint Water" }
    }

    /// Finishes the water brush stroke whose gesture `id` opened, as [`Self::finish_brush_stroke`]
    /// does for land: the Commands [`land::water_command`] plans as the gesture's Undo step.
    /// With no Group active, a new Lake goes at the top level. A new Lake becomes the
    /// Selection, so the next stroke extends it, and takes the "new Lake" settings. A
    /// committed paint stroke moves the brush on to its next seed, so the next Lake has a
    /// shape of its own; an erase, or a stroke that changes nothing, keeps it.
    pub fn finish_water_stroke(&mut self, id: GestureId, stroke: BrushStroke) {
        let erase = stroke.erase;
        let new_id = Id::new();
        let group = self.placement_parent(Placing::Land);
        let planned = land::water_command(
            self.session.map(),
            self.caches.roughness(),
            self.session.selection(),
            group,
            stroke,
            new_id,
        );
        if self.commit_stroke(id, planned, new_id) && !erase {
            self.brush_settings_mut().roll_lake_seed();
        }
    }
}
