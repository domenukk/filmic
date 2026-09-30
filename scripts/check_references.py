import os
import re
import sys

def get_all_files(root_dir, extension):
    files = []
    skip_dirs = {'build', 'target', 'node_modules', 'ephemeral'}
    for dirpath, dirnames, filenames in os.walk(root_dir):
        # Modify dirnames in-place to skip build and hidden directories
        dirnames[:] = [
            d for d in dirnames if d not in skip_dirs and not d.startswith('.')
        ]
        for f in filenames:
            if f.endswith(extension):
                files.append(os.path.join(dirpath, f))
    return files

def check_rust_references(root_dir):
    rs_files = get_all_files(root_dir, ".rs")
    unreferenced = []
    all_contents = {}
    for rf in rs_files:
        try:
            with open(rf, 'r', encoding='utf-8') as fh:
                all_contents[rf] = fh.read()
        except (UnicodeDecodeError, FileNotFoundError):
            continue
    
    for f in rs_files:
        basename = os.path.basename(f)
        if basename in ["lib.rs", "main.rs"]:
            continue
            
        dirname = os.path.dirname(f)
        if os.path.basename(dirname) == "bin":
            continue
            
        mod_name = os.path.splitext(basename)[0]
        
        if basename == "mod.rs":
            parent_dir = os.path.dirname(dirname)
            parent_mod_file = os.path.join(parent_dir, "mod.rs")
            if not os.path.exists(parent_mod_file):
                parent_mod_file = os.path.join(parent_dir, "lib.rs")
            if not os.path.exists(parent_mod_file):
                parent_mod_file = os.path.join(parent_dir, "main.rs")
            target_mod_name = os.path.basename(dirname)
        else:
            parent_mod_file = os.path.join(dirname, "mod.rs")
            if not os.path.exists(parent_mod_file):
                parent_dir = os.path.dirname(dirname)
                parent_mod_name = os.path.basename(dirname)
                parent_mod_file = os.path.join(dirname, f"{parent_mod_name}.rs")
            if not os.path.exists(parent_mod_file):
                parent_mod_file = os.path.join(root_dir, "lib.rs")
            target_mod_name = mod_name
            
        referenced = False
        if os.path.exists(parent_mod_file) and parent_mod_file in all_contents:
            pattern = rf"mod\s+{target_mod_name}\s*;"
            if re.search(pattern, all_contents[parent_mod_file]):
                referenced = True
        if not referenced:
            for other_file, content in all_contents.items():
                if other_file == f:
                    continue
                if basename in content or re.search(rf"mod\s+{target_mod_name}\s*;", content):
                    referenced = True
                    break
        if not referenced:
            unreferenced.append(f)
                
    return unreferenced

def check_file_references(root_dir, files, search_extensions):
    unreferenced = []
    search_files = []
    for ext in search_extensions:
        search_files.extend(get_all_files(root_dir, ext))
        
    for f in files:
        basename = os.path.basename(f)
        search_terms = [basename]
        if f.endswith(".kt"):
            search_terms = [os.path.splitext(basename)[0]]
        elif f.endswith(".tmpl.wgsl"):
            search_terms.append(basename[:-len(".tmpl.wgsl")])
        elif f.endswith(".wgsl"):
            search_terms.append(os.path.splitext(basename)[0])
            
        found = False
        for sf in search_files:
            if f == sf:
                continue
            try:
                with open(sf, 'r', encoding='utf-8') as sff:
                    text = sff.read()
                    if any(term in text for term in search_terms):
                        found = True
                        break
            except (UnicodeDecodeError, FileNotFoundError):
                continue
                
        if not found:
            unreferenced.append(f)
            
    return unreferenced

def main():
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    rust_root = os.path.join(root, "core/camera/rust/filmic_engine/src")
    
    print("Checking Rust references...")
    unref_rs = check_rust_references(rust_root)
    print(f"Unreferenced Rust files ({len(unref_rs)}):")
    for f in unref_rs:
        print(f"  {f}")
        
    print("\nChecking WGSL references...")
    wgsl_files = get_all_files(root, ".wgsl")
    unref_wgsl = check_file_references(root, wgsl_files, [".rs", ".wgsl"])
    print(f"Unreferenced WGSL files ({len(unref_wgsl)}):")
    for f in unref_wgsl:
        print(f"  {f}")
        
    print("\nChecking Kotlin references...")
    kt_files = get_all_files(root, ".kt")
    unref_kt = check_file_references(root, kt_files, [".kt", ".xml"])
    print(f"Unreferenced Kotlin files ({len(unref_kt)}):")
    for f in unref_kt:
        print(f"  {f}")

if __name__ == "__main__":
    main()
