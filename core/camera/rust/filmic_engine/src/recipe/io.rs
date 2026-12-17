//! `.filmic` JSON document serialization, filename normalization, and disk I/O helpers.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::FilmRecipe;
use crate::presets::FilmStockId;

/// Canonical file extension for saved/exported Filmic recipes (`.filmic`).
pub const FILMIC_FILE_EXTENSION: &str = ".filmic";

/// Canonical format identifier embedded in `.filmic` recipe documents.
pub const FILMIC_FORMAT_VERSION: &str = "filmic-recipe-v1";

const FILMIC_EXTENSION_NAME: &str = "filmic";
const LEGACY_JSON_EXTENSION: &str = ".json";

/// Canonical `.filmic` document header + flattened [`FilmRecipe`] payload.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct FilmicRecipeDocument {
    /// Schema identifier (`"filmic-recipe-v1"`).
    pub format: String,
    /// Canonical file extension (`".filmic"`).
    pub file_extension: String,
    /// Complete [`FilmRecipe`] parameters.
    #[serde(flatten)]
    pub recipe: FilmRecipe,
}

#[derive(Deserialize)]
struct FilmicRecipeEnvelope {
    recipe: FilmRecipe,
}

impl FilmRecipe {
    /// Converts a recipe name into a canonical `<slug>.filmic` filename.
    #[must_use]
    pub fn slugify_filename(name: &str) -> String {
        let mut slug = String::with_capacity(name.len());
        let mut prev_dash = false;
        for ch in name.chars() {
            if ch.is_ascii_alphanumeric() {
                slug.push(ch.to_ascii_lowercase());
                prev_dash = false;
            } else if !prev_dash && !slug.is_empty() {
                slug.push('-');
                prev_dash = true;
            }
        }
        while slug.ends_with('-') {
            slug.pop();
        }
        if slug.is_empty() {
            slug.push_str("custom-recipe");
        }
        format!("{slug}{FILMIC_FILE_EXTENSION}")
    }

    /// Returns a clean `<slug>.filmic` filename derived from [`Self::name`].
    #[must_use]
    pub fn filmic_filename(&self) -> String {
        Self::slugify_filename(&self.name)
    }

    /// Ensures a file path or filename ends with the canonical `.filmic` extension.
    #[must_use]
    pub fn ensure_filmic_extension(path: &str) -> String {
        let trimmed = path.trim();
        if trimmed.is_empty()
            || trimmed == "."
            || trimmed.eq_ignore_ascii_case(FILMIC_FILE_EXTENSION)
        {
            return format!("recipe{FILMIC_FILE_EXTENSION}");
        }
        if Path::new(trimmed)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case(FILMIC_EXTENSION_NAME))
        {
            return trimmed.to_string();
        }
        let base = if trimmed.len() > LEGACY_JSON_EXTENSION.len()
            && trimmed[trimmed.len() - LEGACY_JSON_EXTENSION.len()..]
                .eq_ignore_ascii_case(LEGACY_JSON_EXTENSION)
        {
            &trimmed[..trimmed.len() - LEGACY_JSON_EXTENSION.len()]
        } else {
            trimmed
        };
        format!("{base}{FILMIC_FILE_EXTENSION}")
    }

    /// Serializes this recipe to a pretty-printed `.filmic` JSON document.
    ///
    /// # Errors
    ///
    /// Returns a [`serde_json::Error`] if serialization fails.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        let doc = FilmicRecipeDocument {
            format: FILMIC_FORMAT_VERSION.to_string(),
            file_extension: FILMIC_FILE_EXTENSION.to_string(),
            recipe: self.clone(),
        };
        serde_json::to_string_pretty(&doc)
    }

    /// Serializes this recipe to a compact single-line `.filmic` JSON document for XMP embedding.
    ///
    /// # Errors
    ///
    /// Returns a [`serde_json::Error`] if serialization fails.
    pub fn to_compact_json(&self) -> Result<String, serde_json::Error> {
        let doc = FilmicRecipeDocument {
            format: FILMIC_FORMAT_VERSION.to_string(),
            file_extension: FILMIC_FILE_EXTENSION.to_string(),
            recipe: self.clone(),
        };
        serde_json::to_string(&doc)
    }

    /// Deserializes a recipe from a `.filmic` or JSON string (supporting both flattened
    /// `.filmic` documents and nested `{"recipe": ...}` envelopes).
    ///
    /// # Errors
    ///
    /// Returns a [`serde_json::Error`] if the input is invalid or missing required fields.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        match serde_json::from_str::<Self>(json) {
            Ok(recipe) => Ok(recipe),
            Err(primary_err) => serde_json::from_str::<FilmicRecipeEnvelope>(json)
                .map(|env| env.recipe)
                .or_else(|_| {
                    serde_json::from_str::<super::SparseRecipeDelta>(json)
                        .map(super::SparseRecipeDelta::into_recipe)
                })
                .map_err(|_| primary_err),
        }
    }

    /// Deserializes a recipe from a `.filmic`, `{"recipe": ...}` envelope, or sparse override
    /// JSON string, inheriting omitted fields from `fallback_stock` when the JSON does not declare
    /// an explicit `film_stock`.
    ///
    /// # Errors
    ///
    /// Returns a [`serde_json::Error`] if the input is not a valid recipe JSON document.
    pub fn from_json_with_fallback_stock(
        json: &str,
        fallback_stock: Option<FilmStockId>,
    ) -> Result<Self, serde_json::Error> {
        if let Ok(env) = serde_json::from_str::<FilmicRecipeEnvelope>(json) {
            return Ok(env.recipe);
        }
        serde_json::from_str::<super::SparseRecipeDelta>(json)
            .map(|delta| delta.into_recipe_with_fallback_stock(fallback_stock))
    }

    /// Writes the recipe as a `.filmic` file at `path` (automatically enforcing `.filmic` extension).
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`](std::io::Error) if serialization or file I/O fails.
    pub fn save_to_file(&self, path: &str) -> std::io::Result<()> {
        let target_path = Self::ensure_filmic_extension(path);
        if let Some(parent) = Path::new(&target_path).parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let json = self
            .to_json()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(&target_path, json)
    }

    /// Reads and deserializes a recipe from a `.filmic` (or legacy `.json`) file at `path`.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`](std::io::Error) if the file cannot be read or contains invalid JSON.
    pub fn load_from_file(path: &str) -> std::io::Result<Self> {
        let content = if let Ok(text) = std::fs::read_to_string(path) {
            text
        } else {
            let with_ext = Self::ensure_filmic_extension(path);
            std::fs::read_to_string(with_ext)?
        };
        Self::from_json(&content)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }
}
