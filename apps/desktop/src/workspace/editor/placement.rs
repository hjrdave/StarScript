use starscript_core::{Counted, PlacedStamp, counted_name};

use super::*;

impl Editor {
    /// The Objects directly in the active Group, or at the top level when no Group is active.
    pub fn active_group_objects(&self) -> Vec<Id> {
        let group = self
            .session
            .active_group()
            .filter(|&id| self.session.map().contains(id));
        self.session
            .map()
            .children(group)
            .iter()
            .copied()
            .filter(|&id| matches!(self.session.map().node(id), Some(Node::Object(_))))
            .collect()
    }

    /// The Label with id `id`, if it is one.
    pub fn label(&self, id: Id) -> Option<&Label> {
        match self.session.map().node(id) {
            Some(Node::Object(object)) => match &object.kind {
                ObjectKind::Label(label) => Some(label),
                _ => None,
            },
            _ => None,
        }
    }

    /// A Label with its style applied, and its shaped text.
    pub fn label_layout(&mut self, id: Id) -> Option<(ResolvedLabel, Arc<LabelLayout>)> {
        let label = self.session.map().resolved_label(id)?;
        let layout = self.scene.label_layout(id, &label);
        Some((label, layout))
    }

    /// The topmost Object under a Canvas point that can be selected there: visible, and
    /// neither locked nor in a locked Group.
    pub fn pick(&mut self, point: [f64; 2]) -> Option<Id> {
        // The index finds the topmost Landmass or Lake whose roughened fill is under the
        // point; Labels are weighed against it in draw order, so what shows on top is
        // what's picked.
        let outline = self.pick_outline(point);
        let stamp = self.pick_stamp(point);
        for id in self.session.map().draw_order().into_iter().rev() {
            if Some(id) == outline || Some(id) == stamp {
                return Some(id);
            }
            if !self.session.map().is_locked(id)
                && let Some((label, layout)) = self.label_layout(id)
                && layout.contains(&label, point)
            {
                return Some(id);
            }
        }
        None
    }

    /// Opens an "Add Label" gesture and places a Label at `position` where new Objects go
    /// ([`Self::placement_parent`]). The gesture stays open for typing the text.
    pub fn place_label(&mut self, position: [f64; 2]) -> Option<(Id, GestureId)> {
        self.end_open_gesture();
        let gesture = self.begin_gesture("Add Label");
        let parent = self.placement_parent(Placing::Label);
        let id = Id::new();
        let label = Label {
            text: "Label".into(),
            position,
            ..Label::default()
        };
        if !self.gesture(
            &gesture,
            Command::CreateLabel {
                id,
                parent,
                index: None,
                label: Box::new(label),
            },
        ) {
            self.cancel_gesture(gesture);
            return None;
        }
        self.select(vec![id]);
        Some((id, gesture))
    }

    /// The credit lines for the attribution-required Assets the Map uses; empty when none, or
    /// when no packs are loaded.
    pub fn credit_lines(&self) -> Vec<String> {
        let Some(sprites) = self.caches.sprites() else {
            return Vec::new();
        };
        let assets = sprites
            .library()
            .attribution_required_assets(self.session.map());
        credit_lines(&assets)
    }

    /// How many attribution-required Assets the Map uses: the Assets [`Self::credit_lines`]
    /// credits. A pack's own credit line, which can follow them, is not one.
    pub fn credit_required_asset_count(&self) -> usize {
        self.caches.sprites().map_or(0, |sprites| {
            sprites
                .library()
                .attribution_required_assets(self.session.map())
                .len()
        })
    }

    /// Adds the credit lines to the Map as one left-aligned Label near the bottom-left corner
    /// of the Canvas, as one Undo step ("Add Credits Label"), and selects it. Returns `None`
    /// when the Map has nothing to credit.
    pub fn add_credits_label(&mut self) -> Option<Id> {
        let lines = self.credit_lines();
        if lines.is_empty() {
            return None;
        }
        let (width, height) = (
            f64::from(self.session.map().canvas().width),
            f64::from(self.session.map().canvas().height),
        );
        let size = (width.min(height) / 80.0).max(8.0);
        let line_height = 1.3;
        let margin = size * 2.0;
        let block = size * line_height * lines.len() as f64;
        let label = Label {
            text: lines.join("\n"),
            position: [margin, (height - margin - block / 2.0).max(block / 2.0)],
            align: Align::Left,
            size: Some(size),
            line_height: Some(line_height),
            ..Label::default()
        };
        let id = Id::new();
        self.end_open_gesture();
        self.in_gesture("Add Credits Label", |g| {
            let parent = g.editor.placement_parent(Placing::Label);
            let created = g.run(Command::CreateLabel {
                id,
                parent,
                index: None,
                label: Box::new(label),
            });
            if !created {
                return Err(());
            }
            g.editor.select(vec![id]);
            Ok(())
        })?
        .ok()?;
        Some(id)
    }

    /// Places the selected Asset (or a random member of its Variant group) as a Stamp at
    /// `position`, at the Stamp tool's scale ([`Self::stamp_scale`]), where new Objects go
    /// ([`Self::placement_parent`]), as one Undo step, and selects it. Does nothing when no
    /// Asset is selected. The Stamp is named after the selected Asset ([`Self::stamp_names`]).
    pub fn place_stamp(&mut self, position: [f64; 2]) -> Option<Id> {
        let asset = self.placement_asset()?;
        let name = self.placement_name()?;
        let scale = self.stamp_scale;
        let id = Id::new();
        self.end_open_gesture();
        self.in_gesture("Add Stamp", |g| {
            let parent = g.editor.placement_parent(Placing::Stamp);
            let mut stamp = Stamp {
                scale,
                ..Stamp::new(asset, position)
            };
            g.editor.scatter.direction.apply(&mut stamp, 0.0);
            let mut stamps = vec![PlacedStamp {
                id,
                name: None,
                stamp,
            }];
            g.editor.stamp_names(&name, &mut stamps);
            let created = g.run(Command::PlaceStamps { parent, stamps });
            if !created {
                return Err(());
            }
            g.editor.select(vec![id]);
            g.editor.last_stamp_layer = Some(parent.unwrap_or(id));
            Ok(())
        })?
        .ok()?;
        Some(id)
    }

    /// The Layer the Stamp tool's layer row shows (#1007): the Group new Stamps go into
    /// ([`Self::placement_parent`]), or with none, what the tool last placed into (the Group
    /// a scatter stroke made, or a Stamp at the top level). `None` before anything is placed.
    pub fn stamp_layer(&self) -> Option<Id> {
        self.placement_parent(Placing::Stamp).or(self
            .last_stamp_layer
            .filter(|&id| self.session.map().contains(id)))
    }

    /// Finishes a scatter brush stroke: scatters Stamps of the selected Asset, at the Stamp tool's
    /// scale varied by Size jitter, along `points` into
    /// a new Group, made where new Objects go ([`Self::placement_parent`]), as one Undo step
    /// ([`scatter::scatter_command`], ADR 0022). The Group and each Stamp are named after the
    /// selected Asset, `<Asset name>-<count>`, the Group counted with Groups and the Stamps with
    /// Objects ([`Map::next_count`]).
    /// Does nothing, with a message, when no Asset is chosen, and leaves no Undo step (and no
    /// Group) when nothing could be placed.
    pub fn scatter_stamps(&mut self, points: &[Point]) -> bool {
        let Some(selected) = self.selected_asset.clone() else {
            self.error("Choose an Asset in the Asset browser first");
            return false;
        };
        let variants = match self.scatter.variant {
            VariantMode::Random | VariantMode::Cycle => self.variant_group(&selected),
            VariantMode::Fixed => Vec::new(),
        };
        let terrain = Terrain::of(self.session.map(), self.caches.roughness());
        let name = self.asset_card(&selected).0;
        self.end_open_gesture();
        let brush = self.scatter.clone();
        let radius = self.brush_size / 2.0;
        let scale = self.stamp_scale;
        let placed = self.in_gesture("Scatter Stamps", |g| {
            let group = Id::new();
            let count = g.editor.session.map().next_count(&name, Counted::Groups);
            let created = g.run(Command::CreateEmptyGroup {
                id: group,
                parent: g.editor.placement_parent(Placing::Stamp),
                index: None,
                name: counted_name(&name, count),
            });
            if !created {
                return Err(());
            }
            let parent = Some(group);
            let base = Stamp {
                scale,
                ..Stamp::new(selected, [0.0, 0.0])
            };
            let command = scatter::scatter_command(
                &brush,
                ScatterStroke {
                    points,
                    radius,
                    parent,
                    base: &base,
                    variants: &variants,
                },
                &terrain,
                random_seed(),
                Id::new,
            );
            let mut command = command.ok_or(())?;
            if let Command::PlaceStamps { stamps, .. } = &mut command {
                g.editor.stamp_names(&name, stamps);
            }
            if !g.run(command) {
                return Err(());
            }
            g.editor.last_stamp_layer = Some(group);
            Ok(())
        });
        matches!(placed, Some(Ok(())))
    }

    /// Finishes a Stamp eraser stroke: removes the Stamps in the active Group and the Groups in it (at the
    /// top level when no Group is active) whose Anchor is inside the brush, as one Undo step.
    /// Stamps in other Groups are never touched.
    pub fn erase_stamps(&mut self, points: &[Point]) -> bool {
        let group = self
            .session
            .active_group()
            .filter(|&id| self.session.map().contains(id));
        match scatter::erase_command(self.session.map(), group, points, self.brush_size / 2.0) {
            Some(command) => self.run(command).is_ok(),
            None => false,
        }
    }

    /// Whether the Selection holds a Stamp, so Shuffle variant has something to work on.
    pub fn can_shuffle(&self) -> bool {
        self.session
            .selection()
            .iter()
            .any(|&id| self.stamp(id).is_some())
    }

    /// Whether the Selection holds a Stamp, so Select Same Asset has something to match.
    pub fn can_select_same_asset(&self) -> bool {
        self.session
            .selection()
            .iter()
            .any(|&id| self.stamp(id).is_some())
    }

    /// Select Same Asset: selects every Stamp on the Map whose Asset is one of the selected
    /// Stamps' Assets or in the same Variant group. Stamps that are hidden or locked, or in a
    /// hidden or locked Group, are left out, as a click on the Canvas would. Other selected
    /// Objects are dropped. Not a Map edit, so no Undo step.
    pub fn select_same_asset(&mut self) -> bool {
        let library = self.caches.sprites().map(SpriteStore::library);
        let mut wanted = std::collections::HashSet::new();
        for &id in self.session.selection() {
            let Some(stamp) = self.stamp(id) else {
                continue;
            };
            if let Some(library) = &library {
                wanted.extend(group_of(library, &stamp.asset));
            }
            wanted.insert(stamp.asset.clone());
        }
        if wanted.is_empty() {
            return false;
        }
        let matching: Vec<Id> = self
            .session
            .map()
            .draw_order()
            .into_iter()
            .filter(|&id| !self.session.map().is_hidden(id) && !self.session.map().is_locked(id))
            .filter(|&id| {
                self.stamp(id)
                    .is_some_and(|stamp| wanted.contains(&stamp.asset))
            })
            .collect();
        self.select(matching);
        true
    }

    /// Shuffle variant: each selected Stamp takes a random Asset from its own Variant group,
    /// all as one Undo step.
    pub fn shuffle_variants(&mut self) -> bool {
        let Some(library) = self.caches.sprites().map(SpriteStore::library) else {
            return false;
        };
        let commands = scatter::shuffle_commands(
            self.session.map(),
            self.session.selection(),
            |asset| group_of(&library, asset),
            random_seed(),
        );
        if commands.is_empty() {
            self.info("No selected Stamp has another variant to take");
            return false;
        }
        self.end_open_gesture();
        let shuffled = self.in_gesture("Shuffle Variant", |g| {
            for command in commands {
                if !g.run(command) {
                    return Err(());
                }
            }
            Ok(())
        });
        matches!(shuffled, Some(Ok(())))
    }

    /// The Asset's name and what to say under it: "Variant 2 of 3" when it belongs to a
    /// Variant group of two or more, else its pack's name. Its reference when the pack is
    /// missing.
    pub fn asset_card(&self, asset: &AssetRef) -> (String, String) {
        let library = self.caches.sprites().map(SpriteStore::library);
        let Some((pack, found)) = library.as_ref().and_then(|library| library.asset(asset)) else {
            return (asset.to_string(), "Pack missing".to_owned());
        };
        let group = self.variant_group(asset);
        let subtitle = match group.iter().position(|member| member == asset) {
            Some(index) if group.len() > 1 => format!("Variant {} of {}", index + 1, group.len()),
            _ => pack.name.clone(),
        };
        (found.name.clone(), subtitle)
    }

    /// The name the Stamp tool gives what it places: the selected Asset's name as the Asset
    /// browser shows it, never that of the Variant placed. `None` when no Asset is selected.
    pub(super) fn placement_name(&self) -> Option<String> {
        let selected = self.selected_asset.as_ref()?;
        Some(self.asset_card(selected).0)
    }

    /// Names `stamps` `<name>-<count>`, counting on from the highest count `name` has among
    /// the Map's Objects, in order.
    pub(super) fn stamp_names(&self, name: &str, stamps: &mut [PlacedStamp]) {
        let first = self.session.map().next_count(name, Counted::Objects);
        for (placed, count) in stamps.iter_mut().zip(first..) {
            placed.name = Some(counted_name(name, count));
        }
    }

    /// The Assets in the Variant group `asset` belongs to; empty when it has none.
    pub(super) fn variant_group(&self, asset: &AssetRef) -> Vec<AssetRef> {
        self.caches
            .sprites()
            .map(|sprites| group_of(&sprites.library(), asset))
            .unwrap_or_default()
    }

    /// The concrete Asset the next Stamp gets: with the Variant mode at Random, a random
    /// member of the selected Asset's Variant group; otherwise (Cycle or Fixed) the selected
    /// Asset itself.
    pub(super) fn placement_asset(&self) -> Option<AssetRef> {
        let selected = self.selected_asset.as_ref()?;
        if self.scatter.variant != VariantMode::Random {
            return Some(selected.clone());
        }
        let library = self.caches.sprites()?.library();
        let (pack, asset) = library.asset(selected)?;
        let Some(group) = &asset.variant_group else {
            return Some(selected.clone());
        };
        let members: Vec<&str> = pack
            .variant_group(group)
            .map(|member| member.id.as_str())
            .collect();
        let pick = members[random_below(members.len())];
        AssetRef::new(pack.id.clone(), pick).ok()
    }

    /// The template's Group for what is being placed, if the Map still has it.
    pub(super) fn default_group(&self, placing: Placing) -> Option<Id> {
        let groups = &self.session.default_groups;
        let group = match placing {
            Placing::Land => groups.land,
            Placing::Stamp => groups.assets,
            Placing::Label => groups.labels,
        };
        group.filter(|&id| matches!(self.session.map().node(id), Some(Node::Group(_))))
    }

    /// The Group new Objects go into: the active Group, else the template's Group for
    /// `placing`. `None` puts them at the top level; tools never create a Group (#640), except a scatter stroke (ADR 0022). Groups
    /// are not categorised (ADR 0014), so what is being placed does not pick the Group.
    pub(super) fn placement_parent(&self, placing: Placing) -> Option<Id> {
        self.session
            .active_group()
            .filter(|&id| self.session.map().contains(id))
            .or_else(|| self.default_group(placing))
    }
}
