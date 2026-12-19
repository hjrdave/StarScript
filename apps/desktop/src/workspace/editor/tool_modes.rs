//! The Editor's tool modes and brush settings: which mode the Land Brush, Water Brush and
//! Stamp tool are in, and the per-mode brush sizes.

use super::*;

impl Editor {
    /// The Map's brush settings, which the tool settings write outside Commands (ADR 0020).
    /// A change marks the Tab unsaved; it makes no Undo step and no journal entry.
    pub fn brush_settings_mut(&mut self) -> &mut BrushSettings {
        self.session.brush_settings_mut()
    }

    /// The Land Brush's settings in the mode that paints (`erase` false) or erases.
    pub fn land_settings(&self, erase: bool) -> &LandSettings {
        let brushes = &self.session.map().brush_settings;
        if erase {
            &brushes.land_erase
        } else {
            &brushes.land_paint
        }
    }

    /// The Land Brush's settings in the mode that paints (`erase` false) or erases, to change.
    pub fn land_settings_mut(&mut self, erase: bool) -> &mut LandSettings {
        let brushes = self.brush_settings_mut();
        if erase {
            &mut brushes.land_erase
        } else {
            &mut brushes.land_paint
        }
    }

    /// Raise's settings, or with `lower`, Lower's.
    pub fn sculpt_settings(&self, lower: bool) -> &SculptSettings {
        let brushes = &self.session.map().brush_settings;
        if lower {
            &brushes.land_lower
        } else {
            &brushes.land_raise
        }
    }

    /// Raise's settings, or with `lower`, Lower's, to change.
    pub fn sculpt_settings_mut(&mut self, lower: bool) -> &mut SculptSettings {
        let brushes = self.brush_settings_mut();
        if lower {
            &mut brushes.land_lower
        } else {
            &mut brushes.land_raise
        }
    }

    /// Whether the Land Brush is in Raise or Lower, where `erase` means Lower.
    pub fn sculpting(&self) -> bool {
        self.draw_mode == DrawMode::Sculpt
    }

    /// Whether the active tool is the Land Brush in its Select mode.
    pub fn land_selecting(&self) -> bool {
        self.active_tool == ToolId::LandBrush && self.draw_mode == DrawMode::Select
    }

    /// Whether the active tool moves the Selection with a box and handles: the Select tool, or
    /// the Land Brush, Cartography tool or Path tool in Select mode.
    pub fn selects(&self) -> bool {
        self.active_tool == ToolId::Select
            || self.land_selecting()
            || self.cartography_selecting()
            || self.path_selecting()
    }

    /// Whether a right-click on the Canvas opens the menu of what is under it: with the Select
    /// tool, outside node editing, and not over the Landmass Wizard's preview.
    pub(crate) fn has_canvas_menu(&self) -> bool {
        self.active_tool == ToolId::Select
            && self.node_edit().is_none()
            && !self.wizard_previewing()
    }

    /// Narrows the Selection to the Landmass the Land Brush paints into, or to nothing when
    /// there is none. Called while the Land Brush is in Select mode, so only that Landmass has
    /// a box. Does nothing when the Selection is already that.
    pub(crate) fn scope_land_selection(&mut self) {
        let scoped: Vec<Id> = self.land_brush_target().into_iter().collect();
        if self.session.selection() != scoped {
            self.select(scoped);
        }
    }

    /// The brush diameter `tool` uses in the mode that paints (`erase` false) or erases. The
    /// Stamp tools have one size for both.
    pub fn brush_size_of(&self, tool: ToolId, erase: bool) -> f64 {
        match tool {
            ToolId::LandBrush if self.sculpting() => self.sculpt_settings(erase).size,
            ToolId::LandBrush => self.land_settings(erase).size,
            ToolId::WaterBrush if erase => self.session.map().brush_settings.water_erase_size,
            ToolId::WaterBrush => self.session.map().brush_settings.water_paint_size,
            _ => self.brush_size,
        }
    }

    /// The brush diameter `tool` uses in that mode, to change.
    pub fn brush_size_mut(&mut self, tool: ToolId, erase: bool) -> &mut f64 {
        match tool {
            ToolId::LandBrush if self.sculpting() => &mut self.sculpt_settings_mut(erase).size,
            ToolId::LandBrush => &mut self.land_settings_mut(erase).size,
            ToolId::WaterBrush if erase => &mut self.brush_settings_mut().water_erase_size,
            ToolId::WaterBrush => &mut self.brush_settings_mut().water_paint_size,
            _ => &mut self.brush_size,
        }
    }

    /// The Land Brush's mode: the draw mode and the erase default as one of six.
    pub fn land_mode(&self) -> LandMode {
        match (self.draw_mode, self.erase_default) {
            (DrawMode::Select, _) => LandMode::Select,
            (DrawMode::Lasso, _) => LandMode::PaintLasso,
            (DrawMode::Sculpt, true) => LandMode::Lower,
            (DrawMode::Sculpt, false) => LandMode::Raise,
            (DrawMode::Brush, true) => LandMode::Erase,
            (DrawMode::Brush, false) => LandMode::Paint,
        }
    }

    /// Sets the Land Brush's mode. Paint Lasso paints; holding the erase modifier erases with
    /// it. Paint and Erase are remembered for [`Editor::use_stroke_mode`]. In Raise, holding
    /// the erase modifier lowers, and in Lower it raises. Select narrows the Selection to the
    /// Landmass the brush paints into ([`Editor::land_brush_target`]), so its box shows at
    /// once; leaving Select keeps that Landmass selected, so the next stroke still adds to it.
    pub fn set_land_mode(&mut self, mode: LandMode) {
        match mode {
            LandMode::Select => {
                self.draw_mode = DrawMode::Select;
                self.erase_default = false;
                self.scope_land_selection();
            }
            LandMode::Paint | LandMode::Erase => {
                self.draw_mode = DrawMode::Brush;
                self.erase_default = mode == LandMode::Erase;
                self.stroke_erase = self.erase_default;
            }
            LandMode::PaintLasso => {
                self.draw_mode = DrawMode::Lasso;
                self.erase_default = false;
            }
            LandMode::Raise | LandMode::Lower => {
                self.draw_mode = DrawMode::Sculpt;
                self.erase_default = mode == LandMode::Lower;
            }
        }
    }

    /// The Water Brush's mode: River, or else Lake or Erase as the erase default says.
    pub fn water_mode(&self) -> WaterMode {
        match (self.water_river, self.erase_default) {
            (true, _) => WaterMode::River,
            (false, true) => WaterMode::Erase,
            (false, false) => WaterMode::Lake,
        }
    }

    /// Sets the Water Brush's mode. In Lake, holding the erase modifier erases, and in Erase
    /// it paints; in River it places a straight stretch instead.
    pub fn set_water_mode(&mut self, mode: WaterMode) {
        self.water_river = mode == WaterMode::River;
        if mode != WaterMode::River {
            self.erase_default = mode == WaterMode::Erase;
        }
    }

    /// The Stamp tool's mode, as chosen with its mode buttons (or E and S).
    pub fn stamp_mode(&self) -> StampMode {
        if self.stamp_erase {
            StampMode::Erase
        } else {
            StampMode::Stamp
        }
    }

    /// Sets the Stamp tool's mode.
    pub fn set_stamp_mode(&mut self, mode: StampMode) {
        self.stamp_erase = mode == StampMode::Erase;
    }

    /// Whether a Stamp tool stroke erases now: the mode, swapped while `alt` (the erase
    /// modifier) is held.
    pub fn stamp_erasing(&self, alt: bool) -> bool {
        alt != self.stamp_erase
    }

    /// Whether the active tool is the Water Brush in River mode, placing River points.
    pub fn drawing_river(&self) -> bool {
        self.active_tool == ToolId::WaterBrush && self.water_river
    }

    /// The Land Brush back in the stroke mode it was last used in (`B` after the lasso or
    /// Select).
    pub fn use_stroke_mode(&mut self) {
        if matches!(self.draw_mode, DrawMode::Lasso | DrawMode::Select) {
            self.draw_mode = DrawMode::Brush;
            self.erase_default = self.stroke_erase;
        }
    }
}
