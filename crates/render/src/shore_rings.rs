//! The rings ripples and shading follow, offset from roughened outlines. Offsetting a rough
//! outline is slow, so rings are kept between builds, and the editor can have them computed
//! on a thread of its own while it draws the rings it had (see [`RingWorker`]).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use starscript_core::{Affine, Id, MultiPolygon, ShoreStyle, land};

/// How many stretches the inward glow fades in, one between each ring and the next.
pub(crate) const SHADING_BANDS: u32 = 6;

/// How many stretches `shore`'s shading fades in: its own band count when it is banded (each
/// stretch then one flat strength), else [`SHADING_BANDS`].
pub(crate) fn shading_bands(shore: &ShoreStyle) -> u32 {
    match shore.shading.bands {
        0 => SHADING_BANDS,
        bands => bands.min(starscript_core::MAX_SHADING_BANDS),
    }
}

/// How many stretches the outward glow fades in, one between each ring and the next.
pub(crate) const GLOW_BANDS: u32 = 10;

/// A ring a Shore effect follows: the outline offset by `distance` (outward when positive),
/// then offset by `back` the other way. Coming back fills what is narrower than `back` twice
/// over: offset out then in, the inlets of the water (a closing); in then out, the points and
/// spits of the land (an opening). The Inner shade and Outer glow fade from such a ring, whose
/// smooth line the rough coast's detail can't crowd (ADR 0023). A plain ring has a `back` of 0.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct RingKey {
    pub(crate) distance: f64,
    pub(crate) back: f64,
}

impl RingKey {
    pub(crate) fn plain(distance: f64) -> Self {
        Self {
            distance,
            back: 0.0,
        }
    }

    fn same(self, other: Self) -> bool {
        same(self.distance, other.distance) && same(self.back, other.back)
    }
}

/// The ring each ripple line runs along, nearest first. Empty when ripples draw nothing.
pub(crate) fn ripple_rings(shore: &ShoreStyle) -> Vec<RingKey> {
    let ripples = &shore.ripples;
    if ripples.count == 0 || ripples.width <= 0.0 {
        return Vec::new();
    }
    (1..=ripples.count)
        .map(|k| RingKey::plain(ripples.spacing * f64::from(k)))
        .collect()
}

/// The rings of the glow: first the coast closed by a gap, from which it fades, then a ring
/// every gap out to its reach. Empty when the glow draws nothing.
pub(crate) fn glow_rings(shore: &ShoreStyle) -> Vec<RingKey> {
    let glow = &shore.glow;
    if glow.width <= 0.0 || glow.color.a == 0 {
        return Vec::new();
    }
    let gap = glow.width / f64::from(GLOW_BANDS);
    std::iter::once(RingKey {
        distance: gap,
        back: -gap,
    })
    .chain((1..=GLOW_BANDS).map(|k| RingKey::plain(gap * f64::from(k))))
    .collect()
}

/// The rings of the shading. With `rounded`, as the glow's: first the coast opened by a gap,
/// then a ring every gap in to its reach. Else, for a River, whose narrow course would vanish
/// when opened and whose mouth stays open, the plain ring along the middle of each band its
/// shading is drawn in. Empty when shading draws nothing.
pub(crate) fn shading_rings(shore: &ShoreStyle, rounded: bool) -> Vec<RingKey> {
    let shading = &shore.shading;
    if shading.width <= 0.0 || shading.color.a == 0 {
        return Vec::new();
    }
    let bands = shading_bands(shore);
    let gap = shading.width / f64::from(bands);
    if !rounded {
        return (0..bands)
            .map(|k| RingKey::plain(-gap * (f64::from(k) + 0.5)))
            .collect();
    }
    std::iter::once(RingKey {
        distance: -gap,
        back: gap,
    })
    .chain((1..=bands).map(|k| RingKey::plain(-gap * f64::from(k))))
    .collect()
}

/// Every ring `shore` draws, its shading's rounded unless it is a River's (see
/// [`shading_rings`]).
pub(crate) fn ring_keys(shore: &ShoreStyle, rounded: bool) -> Vec<RingKey> {
    let mut keys = ripple_rings(shore);
    keys.extend(shading_rings(shore, rounded));
    keys.extend(glow_rings(shore));
    keys
}

/// `outline` offset by `distance`, grown from the furthest plain ring of `kept` on the same side
/// that falls short of it: kept rings are smoother, so far quicker to offset, and growing by `a`
/// then `b` is growing by `a + b`.
fn grow(outline: &MultiPolygon, kept: &[OffsetRing], distance: f64) -> MultiPolygon {
    let (base, base_distance) = kept
        .iter()
        .filter(|kept| {
            kept.key.back == 0.0
                && kept.key.distance.signum() == distance.signum()
                && kept.key.distance.abs() < distance.abs()
        })
        .max_by(|a, b| a.key.distance.abs().total_cmp(&b.key.distance.abs()))
        .map_or((outline, 0.0), |kept| (&*kept.ring, kept.key.distance));
    land::offset(base, distance - base_distance)
}

/// Every ring of `keys` around `outline` that `kept` lacks, nearest first on each side so each
/// grows from the one before. The plain rings a rounded ring comes back from are grown along the
/// way and returned only if asked for.
fn grow_all(outline: &MultiPolygon, kept: &[OffsetRing], keys: &[RingKey]) -> Vec<OffsetRing> {
    let mut order = keys.to_vec();
    order.sort_by(|a, b| a.distance.abs().total_cmp(&b.distance.abs()));
    let mut plain: Vec<OffsetRing> = kept
        .iter()
        .filter(|kept| kept.key.back == 0.0)
        .cloned()
        .collect();
    let mut rings: Vec<OffsetRing> = Vec::with_capacity(order.len());
    for key in order {
        if rings.iter().chain(kept).any(|ring| ring.key.same(key)) {
            continue;
        }
        let base = match plain
            .iter()
            .find(|ring| same(ring.key.distance, key.distance))
        {
            Some(ring) => ring.ring.clone(),
            None => {
                let ring = Arc::new(grow(outline, &plain, key.distance));
                plain.push(OffsetRing {
                    key: RingKey::plain(key.distance),
                    ring: ring.clone(),
                    used: false,
                });
                ring
            }
        };
        let ring = if key.back == 0.0 {
            base
        } else {
            Arc::new(land::offset(&base, key.back))
        };
        rings.push(OffsetRing {
            key,
            ring,
            used: false,
        });
    }
    rings
}

fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits()
}

/// The offset rings of one Object's roughened outline, kept between builds.
struct ShoreRings {
    /// The outline `rings` were made from.
    outline: Arc<MultiPolygon>,
    rings: Vec<OffsetRing>,
    /// Rings of an earlier outline, drawn in place of rings still being computed.
    stale: Vec<OffsetRing>,
    /// Whether the build in progress has drawn the Object.
    drawn: bool,
    /// Counts the changes to what [`ShoreRings::ring`] returns.
    serial: u64,
}

#[derive(Clone)]
struct OffsetRing {
    key: RingKey,
    ring: Arc<MultiPolygon>,
    /// Whether the build in progress has drawn it.
    used: bool,
}

impl ShoreRings {
    fn new(outline: &Arc<MultiPolygon>) -> Self {
        Self {
            outline: outline.clone(),
            rings: Vec::new(),
            stale: Vec::new(),
            drawn: false,
            serial: 0,
        }
    }

    /// Makes the rings fit `outline`: moved along with it if it is the old outline moved,
    /// otherwise set aside as stale.
    fn follow(&mut self, outline: &Arc<MultiPolygon>) {
        if Arc::ptr_eq(&self.outline, outline) {
            return;
        }
        match self.outline.translation_to(outline) {
            Some([0.0, 0.0]) => {}
            Some(offset) => {
                let shift = Affine::translate(offset);
                for kept in self.rings.iter_mut().chain(&mut self.stale) {
                    kept.ring = Arc::new(kept.ring.transformed(&shift));
                }
            }
            None => {
                // Rings still being computed keep showing the last complete set.
                if !self.rings.is_empty() {
                    self.stale = std::mem::take(&mut self.rings);
                }
            }
        }
        self.outline = outline.clone();
        self.serial += 1;
    }

    fn has_all(&self, keys: &[RingKey]) -> bool {
        keys.iter()
            .all(|&key| self.rings.iter().any(|kept| kept.key.same(key)))
    }

    fn install(&mut self, rings: Vec<OffsetRing>) {
        self.serial += 1;
        for ring in rings {
            if !self.rings.iter().any(|kept| kept.key.same(ring.key)) {
                self.rings.push(ring);
            }
        }
    }

    /// The ring at `key`: the current one, or while that is being computed the stale ring
    /// nearest it on the same side, rounded alike. `None` when there is neither.
    fn ring(&mut self, key: RingKey) -> Option<Arc<MultiPolygon>> {
        if let Some(kept) = self.rings.iter_mut().find(|kept| kept.key.same(key)) {
            kept.used = true;
            return Some(kept.ring.clone());
        }
        self.stale
            .iter()
            .filter(|kept| {
                kept.key.distance.signum() == key.distance.signum()
                    && (kept.key.back == 0.0) == (key.back == 0.0)
            })
            .min_by(|a, b| {
                (a.key.distance - key.distance)
                    .abs()
                    .total_cmp(&(b.key.distance - key.distance).abs())
            })
            .map(|kept| kept.ring.clone())
    }

    /// Forgets the rings the finished build did not draw, and says whether the Object is still
    /// drawn at all.
    fn end_build(&mut self) -> bool {
        self.rings.retain(|kept| kept.used);
        for kept in &mut self.rings {
            kept.used = false;
        }
        std::mem::take(&mut self.drawn)
    }
}

/// Every Object's kept rings, and the worker computing new ones, if there is one.
#[derive(Default)]
pub(crate) struct RingStore {
    objects: HashMap<Id, ShoreRings>,
    worker: Option<RingWorker>,
}

impl RingStore {
    /// Computes rings on a thread of its own from now on. `repaint` is called from it as each
    /// Object's rings land.
    pub(crate) fn compute_in_background(&mut self, repaint: impl Fn() + Send + Sync + 'static) {
        self.worker = Some(RingWorker::spawn(Box::new(repaint)));
    }

    /// Changes whenever background rings land, which is when what was drawn is out of date.
    pub(crate) fn generation(&self) -> u64 {
        self.worker.as_ref().map_or(0, RingWorker::generation)
    }

    /// Whether background rings are still to be drawn: some are queued or being computed, or
    /// have landed but no build has picked them up yet. Always `false` without a worker.
    pub(crate) fn is_busy(&self) -> bool {
        self.worker.as_ref().is_some_and(RingWorker::is_busy)
    }

    /// Makes sure `id` has every ring `shore` draws around `outline`, its shading's `rounded`
    /// (see [`ring_keys`]). Without a worker, or when
    /// `complete`, missing rings are computed now; otherwise they are queued, and until they
    /// land the Object draws the rings it had.
    pub(crate) fn prepare(
        &mut self,
        id: Id,
        outline: &Arc<MultiPolygon>,
        shore: &ShoreStyle,
        rounded: bool,
        complete: bool,
    ) {
        let entry = self
            .objects
            .entry(id)
            .or_insert_with(|| ShoreRings::new(outline));
        entry.follow(outline);
        entry.drawn = true;
        let keys = ring_keys(shore, rounded);
        if entry.has_all(&keys) {
            return;
        }
        if let Some(worker) = &self.worker {
            match worker.take(id, outline) {
                Some(Landed::Current(rings)) => {
                    entry.install(rings);
                    if entry.has_all(&keys) {
                        entry.stale.clear();
                        return;
                    }
                }
                // Rings of an outline since replaced are still nearer than older ones.
                Some(Landed::Earlier(rings)) => entry.stale = rings,
                None => {}
            }
            if !complete {
                worker.request(id, outline, keys);
                return;
            }
        }
        entry.serial += 1;
        let grown = grow_all(outline, &entry.rings, &keys);
        entry.rings.extend(grown);
        entry.stale.clear();
    }

    /// The ring at `key` around `id`'s outline, after [`RingStore::prepare`]. `None` while it
    /// is being computed and no earlier ring can stand in.
    pub(crate) fn ring(&mut self, id: Id, key: RingKey) -> Option<Arc<MultiPolygon>> {
        self.objects.get_mut(&id)?.ring(key)
    }

    /// Changes whenever the rings [`RingStore::ring`] returns for `id` do. Rings that landed in
    /// the background count only once [`RingStore::prepare`] has picked them up.
    pub(crate) fn serial(&self, id: Id) -> u64 {
        self.objects.get(&id).map_or(0, |entry| entry.serial)
    }

    /// Whether `id` has every ring `shore` draws, its shading's `rounded`, around the outline
    /// last prepared, none of them stood in for by an earlier outline's.
    pub(crate) fn has_all(&self, id: Id, shore: &ShoreStyle, rounded: bool) -> bool {
        self.objects
            .get(&id)
            .is_some_and(|entry| entry.has_all(&ring_keys(shore, rounded)))
    }

    /// Keeps every ring of `id` through the build in progress, which draws none of them: it
    /// draws the Object's groups from an earlier build, moved.
    pub(crate) fn keep(&mut self, id: Id) {
        if let Some(entry) = self.objects.get_mut(&id) {
            entry.drawn = true;
            for kept in &mut entry.rings {
                kept.used = true;
            }
        }
    }

    /// Ends a build: forgets the rings of Objects and distances it did not draw.
    pub(crate) fn end_build(&mut self) {
        self.objects.retain(|_, entry| entry.end_build());
        if let Some(worker) = &self.worker {
            worker.retain(|id| self.objects.contains_key(&id));
        }
    }

    pub(crate) fn clear(&mut self) {
        self.objects.clear();
        if let Some(worker) = &self.worker {
            worker.retain(|_| false);
        }
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.objects.len()
    }
}

struct Job {
    outline: Arc<MultiPolygon>,
    keys: Vec<RingKey>,
}

/// Rings the worker finished, for the outline now drawn or an earlier one.
enum Landed {
    Current(Vec<OffsetRing>),
    Earlier(Vec<OffsetRing>),
}

struct Done {
    outline: Arc<MultiPolygon>,
    rings: Vec<OffsetRing>,
}

#[derive(Default)]
struct Queue {
    /// The newest request for each Object; an older one still waiting is replaced.
    waiting: HashMap<Id, Job>,
    /// The request being computed.
    running: Option<(Id, Arc<MultiPolygon>)>,
    done: HashMap<Id, Done>,
    stop: bool,
}

struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
    generation: AtomicU64,
    repaint: Box<dyn Fn() + Send + Sync>,
}

impl Shared {
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A thread computing offset rings, newest request per Object first served. Dropping it stops
/// the thread once its current job is done.
struct RingWorker {
    shared: Arc<Shared>,
}

impl RingWorker {
    #[allow(clippy::expect_used, reason = "the shore ring thread starts")]
    fn spawn(repaint: Box<dyn Fn() + Send + Sync>) -> Self {
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue::default()),
            wake: Condvar::new(),
            generation: AtomicU64::new(0),
            repaint,
        });
        let worker = shared.clone();
        std::thread::Builder::new()
            .name("shore rings".into())
            .spawn(move || run(&worker))
            .expect("the shore ring thread starts");
        Self { shared }
    }

    fn generation(&self) -> u64 {
        self.shared.generation.load(Ordering::SeqCst)
    }

    fn is_busy(&self) -> bool {
        let queue = self.shared.queue();
        !queue.waiting.is_empty() || queue.running.is_some() || !queue.done.is_empty()
    }

    /// Asks for the rings at `keys` around `outline`, unless they are already asked for.
    fn request(&self, id: Id, outline: &Arc<MultiPolygon>, keys: Vec<RingKey>) {
        let mut queue = self.shared.queue();
        let asked = |job_outline: &Arc<MultiPolygon>, job_keys: &[RingKey]| {
            Arc::ptr_eq(job_outline, outline)
                && keys
                    .iter()
                    .all(|&key| job_keys.iter().any(|&j| j.same(key)))
        };
        if queue
            .waiting
            .get(&id)
            .is_some_and(|job| asked(&job.outline, &job.keys))
        {
            return;
        }
        if queue
            .running
            .as_ref()
            .is_some_and(|(running, job_outline)| {
                *running == id && Arc::ptr_eq(job_outline, outline)
            })
            && !queue.waiting.contains_key(&id)
        {
            return;
        }
        queue.waiting.insert(
            id,
            Job {
                outline: outline.clone(),
                keys,
            },
        );
        self.shared.wake.notify_one();
    }

    /// The finished rings of `id`, moved along if `outline` is theirs moved.
    fn take(&self, id: Id, outline: &Arc<MultiPolygon>) -> Option<Landed> {
        let done = self.shared.queue().done.remove(&id)?;
        if Arc::ptr_eq(&done.outline, outline) {
            return Some(Landed::Current(done.rings));
        }
        let Some(offset) = done.outline.translation_to(outline) else {
            return Some(Landed::Earlier(done.rings));
        };
        let shift = Affine::translate(offset);
        let rings = done
            .rings
            .into_iter()
            .map(|kept| OffsetRing {
                ring: Arc::new(kept.ring.transformed(&shift)),
                ..kept
            })
            .collect();
        Some(Landed::Current(rings))
    }

    /// Drops requests and results for Objects `keep` turns down.
    fn retain(&self, keep: impl Fn(Id) -> bool) {
        let mut queue = self.shared.queue();
        queue.waiting.retain(|&id, _| keep(id));
        queue.done.retain(|&id, _| keep(id));
    }
}

impl Drop for RingWorker {
    fn drop(&mut self) {
        self.shared.queue().stop = true;
        self.shared.wake.notify_all();
    }
}

fn run(shared: &Shared) {
    loop {
        let (id, job) = {
            let mut queue = shared.queue();
            loop {
                if queue.stop {
                    return;
                }
                if let Some(&id) = queue.waiting.keys().next()
                    && let Some(job) = queue.waiting.remove(&id)
                {
                    queue.running = Some((id, job.outline.clone()));
                    break (id, job);
                }
                queue = shared
                    .wake
                    .wait(queue)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        let rings = grow_all(&job.outline, &[], &job.keys);
        {
            let mut queue = shared.queue();
            queue.running = None;
            // Delivered even when a newer outline is waiting: the editor draws them in place of
            // older rings until the newer ones land.
            queue.done.insert(
                id,
                Done {
                    outline: job.outline,
                    rings,
                },
            );
        }
        shared.generation.fetch_add(1, Ordering::SeqCst);
        (shared.repaint)();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use starscript_core::{Polygon, Roughness, roughen};

    use super::*;

    fn rough_island(seed: u32) -> Arc<MultiPolygon> {
        let square = MultiPolygon(vec![Polygon {
            exterior: vec![[0.0, 0.0], [400.0, 0.0], [400.0, 400.0], [0.0, 400.0]],
            holes: Vec::new(),
        }]);
        Arc::new(roughen(&square, &Roughness::new(8.0, 16.0, seed)))
    }

    /// The Waves look: its ripples and narrow shade give the ring keys below.
    fn shore() -> ShoreStyle {
        ShoreStyle::landmass_waves()
    }

    fn keys() -> Vec<RingKey> {
        ring_keys(&shore(), true)
    }

    /// The first ripple's ring.
    const RIPPLE: RingKey = RingKey {
        distance: 12.0,
        back: 0.0,
    };

    /// The Classic shading opened by its gap.
    const SHADE: RingKey = RingKey {
        distance: -3.0,
        back: 3.0,
    };

    /// A store computing in the background, and what it sends as rings land.
    fn background() -> (RingStore, mpsc::Receiver<()>) {
        let (sender, landed) = mpsc::channel();
        let sender = Mutex::new(sender);
        let mut store = RingStore::default();
        store.compute_in_background(move || {
            let _ = sender.lock().unwrap().send(());
        });
        (store, landed)
    }

    fn wait(landed: &mpsc::Receiver<()>) {
        landed
            .recv_timeout(Duration::from_secs(30))
            .expect("the rings land");
    }

    #[test]
    fn rings_are_kept_until_the_outline_changes() {
        let mut store = RingStore::default();
        let id = Id::new();
        let outline = rough_island(3);
        store.prepare(id, &outline, &shore(), true, false);
        let ring = store.ring(id, RIPPLE).expect("computed at once");
        store.prepare(id, &outline, &shore(), true, false);
        assert!(Arc::ptr_eq(&ring, &store.ring(id, RIPPLE).unwrap()));

        let mut reshaped = (*outline).clone();
        reshaped.0[0].exterior[5][1] -= 40.0;
        let reshaped = Arc::new(reshaped);
        store.prepare(id, &reshaped, &shore(), true, false);
        let fresh = store.ring(id, RIPPLE).unwrap();
        assert!(!Arc::ptr_eq(&ring, &fresh));
        assert_eq!(*fresh, land::offset(&reshaped, 12.0));
    }

    #[test]
    fn a_moved_outline_moves_its_kept_rings() {
        let mut store = RingStore::default();
        let id = Id::new();
        let outline = rough_island(3);
        store.prepare(id, &outline, &shore(), true, false);
        let ring = store.ring(id, SHADE).unwrap();
        let shift = Affine::translate([30.0, -12.5]);
        let moved = Arc::new(outline.transformed(&shift));
        store.prepare(id, &moved, &shore(), true, false);
        assert_eq!(*store.ring(id, SHADE).unwrap(), ring.transformed(&shift));
    }

    #[test]
    fn a_ring_grown_from_a_kept_ring_matches_one_grown_at_once() {
        let outline = rough_island(3);
        let chained = grow_all(&outline, &[], &[RingKey::plain(12.0), RingKey::plain(24.0)]);
        let direct = land::offset(&outline, 24.0);
        let (a, b) = (chained[1].ring.bounds().unwrap(), direct.bounds().unwrap());
        for (p, q) in [(a.min, b.min), (a.max, b.max)] {
            assert!((p[0] - q[0]).abs() < 1.0 && (p[1] - q[1]).abs() < 1.0);
        }
    }

    #[test]
    fn a_rounded_ring_comes_back_from_its_plain_ring_which_is_not_kept() {
        let outline = rough_island(3);
        let key = RingKey {
            distance: 30.0,
            back: -10.0,
        };
        let grown = grow_all(&outline, &[], &[key]);
        assert_eq!(
            grown.len(),
            1,
            "the plain ring it came back from is not returned"
        );
        assert!(grown[0].key.same(key));
        assert_eq!(
            *grown[0].ring,
            land::offset(&land::offset(&outline, 30.0), -10.0)
        );
        // Asked for as well, the plain ring is grown once and returned.
        let both = grow_all(&outline, &[], &[key, RingKey::plain(30.0)]);
        assert_eq!(both.len(), 2);
        assert_eq!(*both[1].ring, land::offset(&outline, 30.0));
        // A kept ring is not grown again.
        assert!(grow_all(&outline, &both, &[key]).is_empty());
    }

    #[test]
    fn the_glow_and_shading_fade_from_a_rounded_coast_through_a_ring_every_gap() {
        let style = ShoreStyle::inked();
        let gap = style.glow.width / f64::from(GLOW_BANDS);
        let glow = glow_rings(&style);
        assert_eq!(glow.len(), GLOW_BANDS as usize + 1);
        assert!(glow[0].same(RingKey {
            distance: gap,
            back: -gap
        }));
        for (k, key) in glow[1..].iter().enumerate() {
            assert!((key.distance - gap * (k + 1) as f64).abs() < 1e-9);
            assert_eq!(key.back, 0.0);
        }
        let shading = shading_rings(&style, true);
        assert_eq!(shading.len(), SHADING_BANDS as usize + 1);
        assert!(shading[0].distance < 0.0 && shading[0].back == -shading[0].distance);
        assert!(
            shading[1..]
                .iter()
                .all(|key| key.distance < 0.0 && key.back == 0.0)
        );
        // A River keeps its bands' middles, as before.
        let river = shading_rings(&style, false);
        assert_eq!(river.len(), SHADING_BANDS as usize);
        assert!(river.iter().all(|key| key.back == 0.0));
        assert!(glow_rings(&ShoreStyle::landmass_waves()).is_empty());
    }

    #[test]
    fn objects_a_build_does_not_draw_are_dropped() {
        let mut store = RingStore::default();
        let id = Id::new();
        store.prepare(id, &rough_island(3), &shore(), true, false);
        store.ring(id, RIPPLE);
        store.end_build();
        assert_eq!(store.len(), 1);
        assert_eq!(store.objects[&id].rings.len(), 1, "undrawn distances go");
        store.end_build();
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn a_store_is_busy_until_a_build_picks_up_what_landed() {
        assert!(
            !RingStore::default().is_busy(),
            "no worker, nothing to wait for"
        );
        let (mut store, landed) = background();
        assert!(!store.is_busy());
        let id = Id::new();
        let outline = rough_island(3);
        store.prepare(id, &outline, &shore(), true, false);
        assert!(store.is_busy(), "queued");
        wait(&landed);
        assert!(store.is_busy(), "landed, not drawn yet");
        store.prepare(id, &outline, &shore(), true, false);
        assert!(!store.is_busy());
    }

    #[test]
    fn background_rings_land_and_stale_ones_stand_in_meanwhile() {
        let (mut store, landed) = background();
        let id = Id::new();
        let first = rough_island(3);
        store.prepare(id, &first, &shore(), true, false);
        assert!(store.ring(id, RIPPLE).is_none(), "nothing to draw yet");
        wait(&landed);
        assert_eq!(store.generation(), 1);
        store.prepare(id, &first, &shore(), true, false);
        let old = store.ring(id, RIPPLE).expect("landed");
        assert!(store.objects[&id].has_all(&keys()));

        // A new outline draws the old rings until its own land.
        let second = rough_island(4);
        store.prepare(id, &second, &shore(), true, false);
        assert!(Arc::ptr_eq(&store.ring(id, RIPPLE).unwrap(), &old));
        wait(&landed);
        store.prepare(id, &second, &shore(), true, false);
        let new = store.ring(id, RIPPLE).unwrap();
        assert_eq!(*new, *grow_all(&second, &[], &[RIPPLE])[0].ring);
        assert!(store.objects[&id].stale.is_empty());
    }

    #[test]
    fn a_complete_build_never_waits_on_the_worker() {
        let (mut store, _landed) = background();
        let id = Id::new();
        let outline = rough_island(3);
        store.prepare(id, &outline, &shore(), true, true);
        assert!(store.objects[&id].has_all(&keys()));
        assert_eq!(
            *store.ring(id, RIPPLE).unwrap(),
            land::offset(&outline, 12.0)
        );
    }
}
