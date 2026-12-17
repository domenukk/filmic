//! Process-global active live [`FilmRecipe`] registry and monotonic generation counter.

use std::sync::{
    Mutex, MutexGuard, OnceLock,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use super::FilmRecipe;

static ACTIVE_RECIPE: OnceLock<Mutex<FilmRecipe>> = OnceLock::new();
static ACTIVE_RECIPE_REGISTERED: AtomicBool = AtomicBool::new(false);
static ACTIVE_RECIPE_GENERATION: AtomicU64 = AtomicU64::new(1);

/// Monotonic generation counter incremented on every [`set_film_recipe`] update so live Vulkan
/// preview pipelines can skip redundant recipe clones and UBO uploads on steady-state frames.
#[must_use]
pub fn active_recipe_generation() -> u64 {
    ACTIVE_RECIPE_GENERATION.load(Ordering::Acquire)
}

/// Returns a lock guard to the global active recipe, initializing it with defaults on first access.
///
/// If the mutex is poisoned (a thread panicked while holding it), the lock is recovered and a
/// warning is logged.
#[must_use = "dropping the guard immediately releases the lock"]
pub fn get_active_recipe() -> MutexGuard<'static, FilmRecipe> {
    ACTIVE_RECIPE
        .get_or_init(|| Mutex::new(FilmRecipe::default()))
        .lock()
        .unwrap_or_else(|poisoned| {
            log::warn!("Active recipe mutex was poisoned, recovering");
            poisoned.into_inner()
        })
}

/// Returns a copy of the active [`FilmRecipe`] when one has been explicitly registered by the
/// live camera/preview session via [`set_film_recipe`], or `None` before registration.
#[must_use]
pub fn try_get_registered_active_recipe() -> Option<FilmRecipe> {
    ACTIVE_RECIPE_REGISTERED
        .load(Ordering::Acquire)
        .then(|| get_active_recipe().clone())
}

/// Replaces the global active recipe with `recipe`.
///
/// This is the type-safe production entry point used by the camera pipeline to
/// push a user-edited recipe to the rendering engine: the live preview reads the
/// active recipe every frame, so the new values take effect immediately.
pub fn set_film_recipe(recipe: FilmRecipe) {
    *get_active_recipe() = recipe;
    ACTIVE_RECIPE_REGISTERED.store(true, Ordering::Release);
    ACTIVE_RECIPE_GENERATION.fetch_add(1, Ordering::AcqRel);
}
