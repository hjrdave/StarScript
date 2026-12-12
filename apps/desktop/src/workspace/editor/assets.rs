//! Stamp art and embedded Assets in the Editor: the sprite store, missing Stamps, and
//! embedding or updating Assets from installed packs.

use super::*;

impl Editor {
    /// Where Stamp art comes from: it sizes Stamps for picking and handles.
    pub fn set_sprites(&mut self, sprites: SpriteStore) {
        self.caches.set_sprites(sprites);
        self.sync_embedded();
        self.prefetch_sprites();
    }

    /// Starts rasterising the art of the Map's Stamps in the background, so a Map that has
    /// just opened shows them as they finish rather than waiting on each at first draw.
    fn prefetch_sprites(&self) {
        let Some(sprites) = self.caches.sprites() else {
            return;
        };
        let map = &self.session.map();
        let assets: Vec<AssetRef> = map
            .draw_order()
            .into_iter()
            .filter_map(|id| match map.node(id) {
                Some(Node::Object(object)) => match &object.kind {
                    ObjectKind::Stamp(stamp) => Some(stamp.asset.clone()),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        sprites.prefetch(&assets);
    }

    /// The Stamps whose Asset is neither embedded nor installed, with the Asset's name: the
    /// Canvas draws a box for each and the app writes the name on it.
    pub fn missing_stamps(&self) -> Vec<(Point, f64, String)> {
        let Some(sprites) = self.caches.sprites() else {
            return Vec::new();
        };
        let library = sprites.library();
        let map = &self.session.map();
        map.draw_order()
            .into_iter()
            .filter_map(|id| match map.node(id) {
                Some(Node::Object(object)) => match &object.kind {
                    ObjectKind::Stamp(stamp) => Some(stamp),
                    _ => None,
                },
                _ => None,
            })
            .filter(|stamp| matches!(sprites.poll(&stamp.asset), SpriteState::Missing))
            .map(|stamp| {
                let name = library
                    .asset(&stamp.asset)
                    .map_or_else(|| stamp.asset.to_string(), |(_, found)| found.name.clone());
                (stamp.position, stamp.scale, name)
            })
            .collect()
    }

    pub fn sprites(&self) -> Option<&SpriteStore> {
        self.caches.sprites()
    }

    /// The Stamp with id `id`, if it is one.
    pub fn stamp(&self, id: Id) -> Option<&Stamp> {
        match self.session.map().node(id) {
            Some(Node::Object(object)) => match &object.kind {
                ObjectKind::Stamp(stamp) => Some(stamp),
                _ => None,
            },
            _ => None,
        }
    }

    /// The box around a Stamp's placed art, if its Asset is installed.
    pub fn stamp_bounds(&self, id: Id) -> Option<Rect> {
        let stamp = self.stamp(id)?;
        Some(stamp.bounds(&self.caches.sprites()?.shape(&stamp.asset)?))
    }

    /// Embeds every Asset and bundled font the Map uses that it doesn't embed yet, as one Undo
    /// step (ADR 0005). Assets no installed pack provides are skipped, and an Asset already
    /// embedded keeps its embedded copy. Returns whether anything was embedded.
    pub fn embed_used_assets(&mut self) -> bool {
        let mut assets = Vec::new();
        if let Some(library) = self
            .caches
            .sprites()
            .map(|sprites| sprites.library().clone())
        {
            for reference in self.session.map().used_assets() {
                if self
                    .session
                    .map()
                    .embedded()
                    .assets
                    .contains_key(&reference)
                {
                    continue;
                }
                let Some((pack, asset)) = library.asset(&reference) else {
                    continue;
                };
                match EmbedAsset::read(pack, asset) {
                    Ok(embed) => assets.push(embed),
                    Err(err) => self.error(format!("Couldn’t embed {reference}: {err}")),
                }
            }
        }
        let mut families = self.session.map().used_font_families();
        if !families.is_empty() {
            families.insert(FALLBACK_FAMILY.to_owned());
        }
        let fonts: Vec<EmbedFont> = starscript_fonts::FONTS
            .iter()
            .filter(|font| families.contains(font.family))
            .filter(|font| !self.session.map().embedded().fonts.contains_key(font.file))
            .filter_map(|font| {
                let family = starscript_fonts::FAMILIES
                    .iter()
                    .find(|f| f.name == font.family)?;
                Some(EmbedFont {
                    family: font.family.to_owned(),
                    file: font.file.to_owned(),
                    license: family.license.to_owned(),
                    data: Blob::new(font.data),
                })
            })
            .collect();
        if assets.is_empty() && fonts.is_empty() {
            return false;
        }
        self.run(Command::EmbedAssets { assets, fonts }).is_ok()
    }

    /// Re-pulls the art of every embedded Asset that an installed pack now provides differently,
    /// as one Undo step ("Update from pack"). Returns whether anything changed.
    pub fn update_from_packs(&mut self) -> bool {
        self.update_from_pack(None)
    }

    /// Whether the Map keeps its own copy of any Asset of pack `id`.
    pub fn embeds_pack(&self, id: &str) -> bool {
        self.session
            .map()
            .embedded()
            .assets
            .keys()
            .any(|reference| reference.pack == id)
    }

    /// [`update_from_packs`](Self::update_from_packs), for the Assets of pack `only` when given.
    pub fn update_from_pack(&mut self, only: Option<&str>) -> bool {
        let Some(library) = self
            .caches
            .sprites()
            .map(|sprites| sprites.library().clone())
        else {
            return false;
        };
        let mut assets = Vec::new();
        let mut errors = Vec::new();
        for (reference, current) in &self.session.map().embedded().assets {
            if only.is_some_and(|id| reference.pack != id) {
                continue;
            }
            let Some((pack, asset)) = library.asset(reference) else {
                continue;
            };
            match EmbedAsset::read(pack, asset) {
                Ok(embed) if embed.record != *current => assets.push(embed),
                Ok(_) => {}
                Err(err) => errors.push(format!("Couldn’t update {reference}: {err}")),
            }
        }
        for message in errors {
            self.error(message);
        }
        if assets.is_empty() {
            return false;
        }
        self.run(Command::UpdateFromPack { assets }).is_ok()
    }
}
