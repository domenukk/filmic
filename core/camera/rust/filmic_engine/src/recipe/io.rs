//! `.filmic` JSON document serialization, filename normalization, and disk I/O helpers.

use std::{io::Read, path::Path};

use serde::{Deserialize, Serialize};

use super::FilmRecipe;
use crate::presets::FilmStockId;

/// Canonical file extension for saved/exported Filmic recipes (`.filmic`).
pub const FILMIC_FILE_EXTENSION: &str = ".filmic";

/// Canonical format identifier embedded in `.filmic` recipe documents.
pub const FILMIC_FORMAT_VERSION: &str = "filmic-recipe-v1";

const FILMIC_EXTENSION_NAME: &str = "filmic";
const LEGACY_JSON_EXTENSION: &str = ".json";
const MAX_RECIPE_FILE_BYTES: u64 = 16 * 1024 * 1024;

fn read_bounded_recipe_file(path: impl AsRef<Path>) -> std::io::Result<String> {
    let path = path.as_ref();
    let file = std::fs::File::open(path)?;
    let file_len = file.metadata()?.len();
    if file_len > MAX_RECIPE_FILE_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "recipe file '{}' exceeds limit of {MAX_RECIPE_FILE_BYTES} bytes ({file_len} bytes)",
                path.display()
            ),
        ));
    }
    let mut content = String::new();
    file.take(MAX_RECIPE_FILE_BYTES.saturating_add(1))
        .read_to_string(&mut content)?;
    if content.len() as u64 > MAX_RECIPE_FILE_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "recipe file '{}' exceeds limit of {MAX_RECIPE_FILE_BYTES} bytes",
                path.display()
            ),
        ));
    }
    Ok(content)
}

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
        let content = match read_bounded_recipe_file(path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                let with_ext = Self::ensure_filmic_extension(path);
                read_bounded_recipe_file(with_ext)?
            }
            Err(err) => return Err(err),
        };
        Self::from_json(&content)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_from_file_rejects_oversized_recipe() {
        let path = std::env::temp_dir().join(format!(
            "filmic_oversized_recipe_{}.filmic",
            std::process::id()
        ));
        let file = std::fs::File::create(&path).expect("create oversized recipe");
        file.set_len(MAX_RECIPE_FILE_BYTES + 1).expect("set_len");
        drop(file);
        let path_str = path.to_str().expect("utf8 path");
        let err = FilmRecipe::load_from_file(path_str).expect_err("must reject oversized recipe");
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
        drop(std::fs::remove_file(&path));
    }
}
