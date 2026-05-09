import os
import re
import sys

def get_all_files(root_dir, extension):
    files = []
    for dirpath, dirnames, filenames in os.walk(root_dir):
        # Modify dirnames in-place to skip build and hidden directories
        dirnames[:] = [d for d in dirnames if d != 'build' and not d.startswith('.')]
        for f in filenames:
            if f.endswith(extension):
                files.append(os.path.join(dirpath, f))
    return files

def check_rust_references(root_dir):
    rs_files = get_all_files(root_dir, ".rs")
    unreferenced = []
    
    for f in rs_files:
        basename = os.path.basename(f)
        if basename in ["lib.rs", "main.rs"]:
            continue
            
        dirname = os.path.dirname(f)
        if os.path.basename(dirname) == "bin":
            continue
            
        dirname = os.path.dirname(f)
        mod_name = os.path.splitext(basename)[0]
        
        if basename == "mod.rs":
            # It's a directory module. Check parent.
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
                # Try to find a corresponding .rs file in the parent dir for Rust 2018 style
                parent_dir = os.path.dirname(dirname)
                parent_mod_name = os.path.basename(dirname)
                parent_mod_file = os.path.join(dirname, f"{parent_mod_name}.rs")
                
            if not os.path.exists(parent_mod_file):
                parent_mod_file = os.path.join(root_dir, "lib.rs") # Fallback to root lib.rs
                
            target_mod_name = mod_name
            
        if not os.path.exists(parent_mod_file):
            print(f"Warning: Parent mod file not found for {f}")
            unreferenced.append(f)
            continue
            
        with open(parent_mod_file, 'r') as pmf:
            content = pmf.read()
            pattern = rf"mod\s+{target_mod_name}\s*;"
            if not re.search(pattern, content):
                unreferenced.append(f)
                
    return unreferenced

def check_file_references(root_dir, files, search_extensions):
    unreferenced = []
    search_files = []
    for ext in search_extensions:
        search_files.extend(get_all_files(root_dir, ext))
        
    for f in files:
        basename = os.path.basename(f)
        search_term = basename
        if f.endswith(".kt"):
            search_term = os.path.splitext(basename)[0] # Search for class name
            
        found = False
        for sf in search_files:
            if f == sf:
                continue
            try:
                with open(sf, 'r', encoding='utf-8') as sff:
                    if search_term in sff.read():
                        found = True
                        break
            except (UnicodeDecodeError, FileNotFoundError):
                # Skip binary files or files that disappeared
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
