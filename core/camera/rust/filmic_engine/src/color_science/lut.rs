use std::io::Cursor;

use lut_cube::Lut;

#[derive(Debug)]
pub struct FilmPreset {
    pub name: String,
    pub size: u16,
    pub raw_floats: Vec<f32>,
}

impl FilmPreset {
    /// Loads an Iridas .cube file and prepares its memory for Vulkan 3D Image binding.
    ///
    /// # Errors
    ///
    /// Returns an error if the `.cube` file cannot be parsed.
    pub fn from_cube(cube_content: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let mut reader = Cursor::new(cube_content);
        let parsed_lut = Lut::parse(&mut reader)?;
        let cube = parsed_lut.cube();

        let title = parsed_lut
            .comments()
            .lines()
            .next()
            .map_or_else(
                || "Untitled".to_string(),
                |l| l.trim_start_matches('#').trim().to_string(),
            );

        // Vulkan Images strictly prefer RGBA32 format (4-channels) instead of RGB32 for alignment!
        // We unpack the flat RGB f32 array and interpolate Alpha chunks mapping to 1.0.
        let raw_rgb = cube.raw();
        let mut aligned_buffer: Vec<f32> = Vec::with_capacity((raw_rgb.len() / 3) * 4);

        for chunk in raw_rgb.chunks_exact(3) {
            aligned_buffer.push(chunk[0]); // R
            aligned_buffer.push(chunk[1]); // G
            aligned_buffer.push(chunk[2]); // B
            aligned_buffer.push(1.0); // A (padding for GPU byte boundary alignment)
        }

        Ok(Self {
            name: title,
            size: cube.size(),
            raw_floats: aligned_buffer,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_from_cube_parsing() {
        let sample_cube = "# Custom_Film\nTITLE \"Test LUT\"\nLUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";
        let preset = FilmPreset::from_cube(sample_cube).unwrap();

        assert_eq!(preset.name, "Custom_Film");
        assert_eq!(preset.size, 2);
        assert_eq!(preset.raw_floats.len(), 2 * 2 * 2 * 4);

        // Check first pixel: 0 0 0 -> 0 0 0 1
        assert_eq!(preset.raw_floats[0..4], [0.0, 0.0, 0.0, 1.0]);
        // Check last pixel: 1 1 1 -> 1 1 1 1
        assert_eq!(preset.raw_floats[28..32], [1.0, 1.0, 1.0, 1.0]);
    }

    #[test]
    fn test_from_cube_bytes() {
        let sample_cube = "# My Custom LUT\nLUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";
        let bytes = sample_cube.as_bytes().to_vec();
        let content = std::str::from_utf8(&bytes).unwrap();
        let preset = FilmPreset::from_cube(content).unwrap();

        assert_eq!(preset.name, "My Custom LUT");
        assert_eq!(preset.size, 2);
    }

    #[test]
    fn test_from_cube_invalid() {
        let invalid_cube = "INVALID CUBE FILE";
        let result = FilmPreset::from_cube(invalid_cube);
        {
            let err = result.as_ref().unwrap_err();
            log::debug!("Expected error: {:?}", err);
        }
    }
}
