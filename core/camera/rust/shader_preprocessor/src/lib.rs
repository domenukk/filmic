use std::collections::HashMap;
use std::path::Path;

/// Preprocesses a WGSL shader source string.
/// Handles `#include`, `#if`/`#endif`, and replaces `__BINDING_NAME__` with numeric IDs.
///
/// # Panics
///
/// Panics if an included file (via `// #include`) cannot be read from disk.
pub fn preprocess_shader<S: std::hash::BuildHasher>(
    source: &str,
    base_path: &Path,
    global_bindings: &mut HashMap<String, u32, S>,
    counter: &mut u32,
    active_flags: &[&str],
) -> String {
    let mut processed_source = String::new();
    let mut skipping = false;

    for line in source.lines() {
        if line.trim().starts_with("// #if") {
            let flag = line.trim()[6..].trim();
            skipping = !active_flags.contains(&flag);
            continue;
        }
        if line.trim().starts_with("// #endif") {
            skipping = false;
            continue;
        }
        if !skipping {
            if line.trim().starts_with("// #include") {
                let file_to_include = line.trim()[11..].trim().trim_matches('"');
                let include_path = base_path.join(file_to_include);
                let included_source = std::fs::read_to_string(&include_path).unwrap_or_else(|e| {
                    panic!("Failed to read include file {}: {:?}", include_path.display(), e)
                });
                let preprocessed_include = preprocess_shader(
                    &included_source,
                    base_path,
                    global_bindings,
                    counter,
                    active_flags,
                );
                processed_source.push_str(&preprocessed_include);
                continue;
            }
            processed_source.push_str(line);
            processed_source.push('\n');
        }
    }

    // Handle binding placeholders
    let mut placeholders = Vec::new();
    let mut pos = 0;
    while let Some(start) = processed_source[pos..].find("__BINDING_") {
        let start_idx = pos + start;
        if let Some(end) = processed_source[start_idx + 10..].find("__") {
            let end_idx = start_idx + 10 + end + 2;
            let placeholder = &processed_source[start_idx..end_idx];
            placeholders.push(placeholder.to_string());
            pos = end_idx;
        } else {
            break;
        }
    }

    for ph in &placeholders {
        if !global_bindings.contains_key(ph) {
            global_bindings.insert(ph.clone(), *counter);
            *counter += 1;
        }
    }

    for (ph, val) in global_bindings.iter() {
        processed_source = processed_source.replace(ph, &val.to_string());
    }
    processed_source
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::io::Write;
    use std::path::Path;

    #[test]
    fn test_include() {
        let dir = tempfile::tempdir().unwrap();
        let file_path = dir.path().join("common.wgsl");
        let mut file = std::fs::File::create(&file_path).unwrap();
        writeln!(file, "const PI = 3.14;").unwrap();

        let source = "// #include \"common.wgsl\"\nvoid main() {}";
        let mut global_bindings = HashMap::new();
        let mut counter = 0;

        let result = preprocess_shader(source, dir.path(), &mut global_bindings, &mut counter, &[]);

        assert!(result.contains("const PI = 3.14;"));
        assert!(result.contains("void main() {}"));
    }

    #[test]
    fn test_if_endif() {
        let source = "// #if FLAG\nvoid main() {}\n// #endif";
        let mut global_bindings = HashMap::new();
        let mut counter = 0;

        let result = preprocess_shader(
            source,
            Path::new("."),
            &mut global_bindings,
            &mut counter,
            &["FLAG"],
        );
        assert!(result.contains("void main() {}"));

        let result = preprocess_shader(
            source,
            Path::new("."),
            &mut global_bindings,
            &mut counter,
            &[],
        );
        assert!(!result.contains("void main() {}"));
    }

    #[test]
    fn test_binding_replacement() {
        let source = "@binding(__BINDING_INPUT__) var in;";
        let mut global_bindings = HashMap::new();
        let mut counter = 0;

        let result = preprocess_shader(
            source,
            Path::new("."),
            &mut global_bindings,
            &mut counter,
            &[],
        );
        assert!(result.contains("@binding(0) var in;"));
        assert_eq!(global_bindings.get("__BINDING_INPUT__"), Some(&0));
    }
}
