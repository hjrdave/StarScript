//! What the Canvas and exports draw from the Editor's Map, and the roughened outlines and
//! shore rings computed in the background for it.

use super::*;

impl Editor {
    /// Computes every roughened outline on a thread of its own, so a Map that has just opened
    /// shows at once with its stored outlines. `repaint` is called as each outline completes.
    pub fn start_background_roughness(&mut self, repaint: impl Fn() + Send + 'static) {
        self.caches
            .start_background_roughness(self.session.map(), repaint);
    }

    /// Computes the rings shore ripples and shading follow on a thread of their own, so
    /// dragging a Roughness slider over a rough coastline never waits for them, and does the
    /// same for the outlines when the Map-wide Roughness changes. `repaint` is called as each
    /// Object's rings or outline land.
    pub fn compute_shore_rings_in_background(
        &mut self,
        repaint: impl Fn() + Send + Sync + 'static,
    ) {
        let repaint: Arc<dyn Fn() + Send + Sync> = Arc::new(repaint);
        let rings = repaint.clone();
        self.scene.compute_rings_in_background(move || rings());
        self.repaint = Some(repaint);
    }

    /// When the Map-wide defaults changed since last asked, computes the outlines that now need
    /// it on a thread of their own, so a Roughness slider never waits for them: until they land,
    /// Objects draw the outlines they had. Does nothing without a window to repaint.
    fn rebuild_outlines_for_defaults(&mut self) {
        let revision = self.session.map().revision();
        let seen = std::mem::replace(&mut self.outlines_checked, revision);
        if seen == revision {
            return;
        }
        let changed = self
            .session
            .map()
            .changes_since(seen)
            .is_some_and(|changes| changes.defaults);
        if let (true, Some(repaint)) = (changed, self.repaint.clone()) {
            self.caches
                .start_background_roughness(self.session.map(), move || repaint());
        }
    }

    /// Whether roughened outlines are still being computed in the background.
    pub fn outlines_rebuilding(&self) -> bool {
        self.caches.outlines_rebuilding()
    }

    /// What the Canvas draws for the Map, rebuilt only once it has changed. Drops roughened
    /// outlines of Objects that are gone. While the Landmass Wizard previews its land, the Map
    /// with that land in place of its own.
    pub fn scene_content(&mut self) -> Content {
        self.sync_outlines();
        if let Some(preview) = self.wizard_preview.as_mut() {
            // The Roughness cache is shared: the copy's unchanged Objects hit the Map's
            // outlines, and the Wizard's land is dropped once the preview ends.
            return preview.content(self.caches.roughness());
        }
        self.own_content()
    }

    /// What the Canvas draws for the Map itself, whatever the Landmass Wizard previews: for the
    /// picture saved in the Map file. It shows the whole Canvas, so the Grid's lines are built
    /// for all of it, as the editor builds them; the next [`Editor::scene_content_in`] narrows
    /// them again.
    pub fn map_content(&mut self) -> Content {
        self.sync_outlines();
        let canvas = self.session.map().canvas().rect();
        self.scene.set_view(Some(canvas));
        self.own_content()
    }

    /// [`Editor::scene_content`] for a Canvas showing `view`, in Canvas units, so the Grid
    /// builds its lines only near it (see [`MapScene::set_view`]).
    pub fn scene_content_in(&mut self, view: Rect) -> Content {
        self.scene.set_view(Some(view));
        if let Some(preview) = self.wizard_preview.as_mut() {
            preview.set_view(Some(view));
        }
        self.scene_content()
    }

    fn sync_outlines(&mut self) {
        self.sync_embedded();
        self.rebuild_outlines_for_defaults();
        self.sync_background_outlines();
    }

    fn own_content(&mut self) -> Content {
        self.caches.retain(self.session.map());
        // While a gesture is open, a moved Landmass or Lake draws its last meshes moved; the
        // first build after it ends redraws them in full.
        self.scene.set_live(self.gesture_open());
        self.scene
            .content(self.session.map(), self.caches.roughness())
    }

    /// Advances an export by one step, drawing from this Editor's Map and caches.
    pub fn step_export(
        &mut self,
        job: &mut ExportJob,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        renderer: &mut CanvasRenderer,
    ) -> Result<ExportStep, ExportError> {
        self.sync_embedded();
        self.sync_background_outlines();
        self.caches.retain(self.session.map());
        job.step(&mut ExportContext {
            device,
            queue,
            renderer,
            scene: &mut self.scene,
            map: self.session.map(),
            roughness: self.caches.roughness(),
        })
    }
}
