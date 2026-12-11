//! Every widget in every state, for the gallery test.

use super::*;

/// Every widget in every state, to compare with `Components.html`. The gallery test renders it.
pub struct Gallery {
    values: [f64; 4],
    color: Option<Color>,
    segment: usize,
    check: bool,
}

impl Default for Gallery {
    fn default() -> Self {
        Gallery {
            values: [2716.0, 50.0, 12.0, 30.0],
            color: Some(Color::rgb(200, 160, 60)),
            segment: 0,
            check: false,
        }
    }
}

impl Gallery {
    pub fn show(&mut self, ui: &mut egui::Ui) {
        let header = SectionHeader {
            kind: "gallery",
            title: "Gallery section",
            badge: Some("1 override"),
            action: Some((Icon::Add, "Add gallery item")),
        };
        section(ui, header, |ui| {
            let values = &mut self.values;
            scrub_field(
                ui,
                &mut values[0],
                &ScrubSpec::new("Width").unit("px").range(0.0, 10000.0),
            );
            scrub_field(
                ui,
                &mut values[1],
                &ScrubSpec::new("Tall field")
                    .unit("%")
                    .range(0.0, 100.0)
                    .tall(),
            );
            scrub_field(
                ui,
                &mut values[2],
                &ScrubSpec::new("Inherited angle")
                    .unit("°")
                    .provenance(Provenance::Inherited),
            );
            scrub_field(
                ui,
                &mut values[3],
                &ScrubSpec::new("Overridden size")
                    .unit("pt")
                    .provenance(Provenance::Overridden),
            );
            ui.add_enabled_ui(false, |ui| {
                let mut v = 5.0;
                scrub_field(ui, &mut v, &ScrubSpec::new("Disabled field").unit("px"));
                let mut s = 40.0;
                let spec = ScrubSpec::new("Disabled slider")
                    .unit("%")
                    .range(0.0, 100.0);
                slider(ui, &mut s, &spec);
            });
            let mut opacity = values[1];
            let spec = ScrubSpec::new("Opacity").unit("%").range(0.0, 100.0);
            slider(ui, &mut opacity, &spec);
            swatch(ui, "Fill", &mut self.color, true, Provenance::Plain);
            segmented(ui, &["Paint", "Erase"], &mut self.segment);
            checkbox_row(ui, "Snap to grid", &mut self.check);
            let (x, scale) = values.split_at_mut(1);
            pair(
                ui,
                |ui| {
                    scrub_field(
                        ui,
                        &mut x[0],
                        &ScrubSpec::new("X").handle(Handle::Text("X")),
                    )
                },
                |ui| {
                    let spec = ScrubSpec::new("Scale")
                        .unit("%")
                        .handle(Handle::Text("S"))
                        .mixed(true);
                    scrub_field(ui, &mut scale[0], &spec)
                },
            );
            ui.horizontal(|ui| {
                icon_toggle(ui, Icon::FlipHorizontal, "Flip horizontal", self.check);
                icon_action(ui, Icon::FlipVertical, "Flip vertical");
                chip_toggle(ui, "Variant", &mut self.check);
            });
        });
    }
}
