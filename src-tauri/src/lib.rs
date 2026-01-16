use std::process::Command;
use std::path::Path;
use serde::{Serialize, Deserialize};
use tauri::{Emitter, Window}; // Import Emitter and Window

#[derive(Serialize, Deserialize, Debug)]
pub struct CacheStats {
    target: String,
    path: String,
    size: u64, // in bytes
    size_pretty: String,
}

#[derive(Serialize, Deserialize, Clone)]
struct LogPayload {
    message: String,
    level: String, // "info", "success", "error", "cmd"
}

fn emit_log(window: &Window, message: &str, level: &str) {
    let _ = window.emit("log-output", LogPayload {
        message: message.to_string(),
        level: level.to_string(),
    });
}

fn get_dir_size(path: &str) -> u64 {
    if !Path::new(path).exists() {
        return 0;
    }
    let output = Command::new("du")
        .arg("-sb")
        .arg(path)
        .output();
    
    match output {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout);
            let parts: Vec<&str> = stdout.split_whitespace().collect();
            if let Some(size_str) = parts.get(0) {
                size_str.parse::<u64>().unwrap_or(0)
            } else {
                0
            }
        },
        Err(_) => 0,
    }
}

fn format_size(size: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;

    if size >= GB {
        format!("{:.2} GB", size as f64 / GB as f64)
    } else if size >= MB {
        format!("{:.2} MB", size as f64 / MB as f64)
    } else if size >= KB {
        format!("{:.2} KB", size as f64 / KB as f64)
    } else {
        format!("{} B", size)
    }
}

#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[tauri::command]
async fn scan_target(window: Window, target: String) -> CacheStats {
    emit_log(&window, &format!("Scanning target: {}", target), "info");
    
    let (path, size) = match target.as_str() {
        "pacman" => {
            let p = "/var/cache/pacman/pkg";
            (p.to_string(), get_dir_size(p))
        },
        "yay" => {
            // Expand home dir
            let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
            let p = format!("{}/.cache/yay", home);
            (p.clone(), get_dir_size(&p))
        },
        "flatpak" => {
            // Flatpak scan isn't just one folder, but for now let's size the cache
            let _p = "/var/lib/flatpak/repo/tmp"; // simplified
            // Better: run `flatpak uninstall --unused` in check mode?
            // For now, let's just return 0 or implement a command check later
            // We'll trust the user wants to run the prune command.
            // Let's check size of /var/lib/flatpak
            ("/var/lib/flatpak".to_string(), 0) // TODO: Specific logic
        },
        "cache" => {
             let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
             let p = format!("{}/.cache", home);
             (p.clone(), get_dir_size(&p))
        }
        _ => ("".to_string(), 0),
    };

    emit_log(&window, &format!("Scanned {}: {}", target, format_size(size)), "success");

    CacheStats {
        target,
        path,
        size,
        size_pretty: format_size(size),
    }
}

#[tauri::command]
async fn clean_target(window: Window, target: String) -> Result<String, String> {
    emit_log(&window, &format!("Starting cleanup for: {}", target), "info");
    
    match target.as_str() {
        "pacman" => {
            // Requires root. wrapper or pkexec
            emit_log(&window, "Running: pkexec paccache -rk1", "cmd");
            let output = Command::new("pkexec")
                .arg("paccache")
                .arg("-rk1")
                .output()
                .map_err(|e| e.to_string())?;

            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);

            if !stdout.is_empty() {
                 emit_log(&window, &format!("Output: {}", stdout.trim()), "info");
            }
            if !stderr.is_empty() {
                 emit_log(&window, &format!("Stderr: {}", stderr.trim()), "error");
            }

            if output.status.success() {
                emit_log(&window, "Pacman cache cleaned successfully", "success");
                Ok("Pacman cache cleaned".into())
            } else {
                // Handle "no candidate packages found" (usually status 1)
                if stdout.contains("no candidate packages found") || stderr.contains("no candidate packages found") {
                     emit_log(&window, "No candidates to prune (cache already clean)", "success");
                     Ok("Cache already clean".into())
                } else {
                    emit_log(&window, "Failed to clean pacman path", "error");
                    Err("Failed to clean pacman path".into())
                }
            }
        },
        "yay" => {
            emit_log(&window, "Running: yay -Sc --noconfirm", "cmd");
            let status = Command::new("yay")
                .arg("-Sc")
                .arg("--noconfirm")
                .status()
                .map_err(|e| e.to_string())?;
             if status.success() {
                emit_log(&window, "Yay cache cleaned successfully", "success");
                Ok("Yay cache cleaned".into())
            } else {
                emit_log(&window, "Failed to clean yay", "error");
                Err("Failed to clean yay".into())
            }
        },
        "flatpak" => {
             emit_log(&window, "Running: flatpak uninstall --unused -y", "cmd");
             let status = Command::new("flatpak")
                .arg("uninstall")
                .arg("--unused")
                .arg("-y")
                .status()
                .map_err(|e| e.to_string())?;
             if status.success() {
                emit_log(&window, "Flatpak unused runtimes removed", "success");
                Ok("Flatpak unused removed".into())
            } else {
                emit_log(&window, "Failed to clean flatpak", "error");
                Err("Failed to clean flatpak".into())
            }
        }
        _ => Err("Unknown target".to_string())
    }
}

#[derive(Serialize, Deserialize, Debug)]
pub struct DiskStats {
    total: String,
    used: String,
    available: String,
    use_percentage: String,
}

#[tauri::command]
fn get_system_status() -> DiskStats {
    let output = Command::new("df")
        .arg("-h")
        .arg("/")
        .output();

    match output {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout);
            // Filesystem      Size  Used Avail Use% Mounted on
            // /dev/sda1       100G   50G   50G  50% /
            let lines: Vec<&str> = stdout.lines().collect();
            if lines.len() >= 2 {
                let parts: Vec<&str> = lines[1].split_whitespace().collect();
                if parts.len() >= 5 {
                     return DiskStats {
                        total: parts[1].to_string(),
                        used: parts[2].to_string(),
                        available: parts[3].to_string(),
                        use_percentage: parts[4].to_string(),
                    };
                }
            }
        },
        Err(_) => {},
    }
    
    DiskStats {
        total: "0".to_string(),
        used: "0".to_string(),
        available: "0".to_string(),
        use_percentage: "0%".to_string(),
    }
}

#[derive(Serialize, Deserialize, Debug)]
pub struct AppInfo {
    name: String,
    version: String,
    source: String, // "pacman", "flatpak", "snap"
    description: String,
}

#[tauri::command]
async fn get_installed_apps(window: Window) -> Vec<AppInfo> {
    emit_log(&window, "Fetching installed apps...", "info");
    let mut apps = Vec::new();

    // 1. Pacman (Explicitly installed)
    if let Ok(output) = Command::new("pacman").arg("-Qe").output() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            // format: name version
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 {
                apps.push(AppInfo {
                    name: parts[0].to_string(),
                    version: parts[1].to_string(),
                    source: "pacman".to_string(),
                    description: "".to_string(),
                });
            }
        }
    }

    // 2. Flatpak
    // flatpak list --app --columns=name,application,version,description
    if let Ok(output) = Command::new("flatpak")
        .args(&["list", "--app", "--columns=application,version,description"])
        .output() 
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        // Skip header? flatpak list usually doesn't have header with --columns unless specified? 
        // Actually it might. Let's assume tabs or spaces.
        for line in stdout.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() >= 1 {
                apps.push(AppInfo {
                    name: parts[0].to_string(),
                    version: if parts.len() > 1 { parts[1].to_string() } else { "".to_string() },
                    source: "flatpak".to_string(),
                    description: if parts.len() > 2 { parts[2].to_string() } else { "".to_string() },
                });
            }
        }
    }

    // 3. Snap
    // snap list
    if let Ok(output) = Command::new("snap").arg("list").output() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        // Name  Version  Rev  Tracking  Publisher  Notes
        for (i, line) in stdout.lines().enumerate() {
            if i == 0 { continue; } // Skip header
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 {
                apps.push(AppInfo {
                    name: parts[0].to_string(),
                    version: parts[1].to_string(),
                    source: "snap".to_string(),
                    description: "".to_string(),
                });
            }
        }
    }

    emit_log(&window, &format!("Found {} apps installed.", apps.len()), "success");
    apps
}

#[tauri::command]
async fn uninstall_app(window: Window, name: String, source: String) -> Result<String, String> {
    emit_log(&window, &format!("Uninstalling {} from {}...", name, source), "info");
    
    match source.as_str() {
        "pacman" => {
            // sudo pacman -Rns <name>
            // Using pkexec
            emit_log(&window, &format!("Running: pkexec pacman -Rns {} --noconfirm", name), "cmd");
            let status = Command::new("pkexec")
                .arg("pacman")
                .arg("-Rns")
                .arg(&name)
                .arg("--noconfirm")
                .status()
                .map_err(|e| e.to_string())?;
            if status.success() { 
                emit_log(&window, "Uninstall successful", "success");
                Ok("Uninstalled via Pacman".into()) 
            } else { 
                emit_log(&window, "Uninstall failed", "error");
                Err("Failed".into()) 
            }
        },
        "flatpak" => {
            emit_log(&window, &format!("Running: flatpak uninstall {} -y", name), "cmd");
            let status = Command::new("flatpak")
                .arg("uninstall")
                .arg(&name)
                .arg("-y")
                .status()
                .map_err(|e| e.to_string())?;
             if status.success() { 
                emit_log(&window, "Uninstall successful", "success");
                Ok("Uninstalled via Flatpak".into()) 
            } else { 
                emit_log(&window, "Uninstall failed", "error");
                Err("Failed".into()) 
            }
        },
        "snap" => {
             // Snap might need sudo/pkexec? Usually yes.
            emit_log(&window, &format!("Running: pkexec snap remove {}", name), "cmd");
            let status = Command::new("pkexec")
                .arg("snap")
                .arg("remove")
                .arg(&name)
                .status()
                .map_err(|e| e.to_string())?;
             if status.success() { 
                emit_log(&window, "Uninstall successful", "success");
                Ok("Uninstalled via Snap".into()) 
            } else { 
                emit_log(&window, "Uninstall failed", "error");
                Err("Failed".into()) 
            }
        },
        _ => Err("Unknown source".into())
    }
}

#[derive(Serialize, Deserialize, Debug)]
pub struct HugeFile {
    path: String,
    size: u64,
    size_pretty: String,
}

#[tauri::command]
async fn scan_large_files(window: Window) -> Vec<HugeFile> {
    emit_log(&window, "Scanning for files >100MB in HOME...", "info");
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
    
    // find $HOME -type f -size +100M -printf "%s\t%p\n" | sort -nr | head -n 50
    // Executing via sh to use pipes easily
    let script = format!("find {} -type f -size +100M -printf \"%s\\t%p\\n\" | sort -nr | head -n 50", home);
    
    let output = Command::new("sh")
        .arg("-c")
        .arg(&script)
        .output();

    let mut files = Vec::new();

    match output {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout);
            for line in stdout.lines() {
                // format: size path
                let parts: Vec<&str> = line.splitn(2, '\t').collect();
                if parts.len() == 2 {
                    let size = parts[0].parse::<u64>().unwrap_or(0);
                    let path = parts[1].to_string();
                    files.push(HugeFile {
                        path: path.clone(),
                        size,
                        size_pretty: format_size(size),
                    });
                }
            }
            emit_log(&window, &format!("Found {} large files.", files.len()), "success");
        },
        Err(e) => {
             emit_log(&window, &format!("Scan failed: {}", e), "error");
        }
    }
    
    files
}

#[tauri::command]
async fn delete_file(window: Window, path: String) -> Result<String, String> {
    emit_log(&window, &format!("Deleting file: {}", path), "info");
    
    // Safety check: must be in HOME
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
    if !path.starts_with(&home) {
         emit_log(&window, "Security: Cannot delete files outside HOME", "error");
         return Err("Cannot delete files outside HOME".into());
    }

    if std::fs::remove_file(&path).is_ok() {
         emit_log(&window, "File deleted successfully", "success");
         Ok("Deleted".into())
    } else {
         emit_log(&window, "Failed to delete file", "error");
         Err("Failed to delete".into())
    }
}

#[derive(Serialize, Deserialize, Debug)]
pub struct DevTool {
    id: String,
    name: String,
    path: String, // Description or primary path
    size: u64,
    size_pretty: String,
    icon: String, // Emoji or icon class
}

#[tauri::command]
async fn scan_dev_tools(window: Window) -> Vec<DevTool> {
    emit_log(&window, "Scanning Developer Tools caches...", "info");
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
    
    let tools = vec![
        ("cargo", "Rust (Cargo)", format!("{}/.cargo/registry", home), "🦀"),
        ("gradle", "Gradle", format!("{}/.gradle/caches", home), "🐘"), // Gradle logo is elephant-like or use generic
        ("npm", "NPM Cache", format!("{}/.npm", home), "📦"),
        ("maven", "Maven Repo", format!("{}/.m2/repository", home), "feather"), // feather for maven? or generic
        ("composer", "Composer", format!("{}/.cache/composer", home), "php"), // Check .composer/cache too
        ("go_build", "Go Build Cache", format!("{}/.cache/go-build", home), "golang"),
        ("go_mod", "Go Mod Cache", format!("{}/go/pkg/mod", home), "golang"),
    ];

    let mut results = Vec::new();

    for (id, name, path, icon) in tools {
        let size = get_dir_size(&path);
        // Only show if exists or size > 0? Maybe show 0 sized too.
        if Path::new(&path).exists() {
             results.push(DevTool {
                id: id.to_string(),
                name: name.to_string(),
                path: path.clone(),
                size,
                size_pretty: format_size(size),
                icon: icon.to_string(),
            });
        }
    }
    
    // Check composer alternative path if first one missing
    if !results.iter().any(|r| r.id == "composer") {
         let path = format!("{}/.composer/cache", home);
         if Path::new(&path).exists() {
             let size = get_dir_size(&path);
              results.push(DevTool {
                id: "composer".to_string(),
                name: "Composer".to_string(),
                path,
                size,
                size_pretty: format_size(size),
                icon: "php".to_string(),
            });
         }
    }

    emit_log(&window, &format!("Found {} dev tool caches.", results.len()), "success");
    results
}

#[tauri::command]
async fn clean_dev_tool(window: Window, id: String, path: String) -> Result<String, String> {
    emit_log(&window, &format!("Cleaning {}...", id), "info");
    
    // Security check: Must start with home
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
    if !path.starts_with(&home) {
        emit_log(&window, "Security Violation: Path outside HOME", "error");
        return Err("Security violation".into());
    }

    if !Path::new(&path).exists() {
         return Err("Path does not exist".into());
    }
    
    emit_log(&window, &format!("Removing directory: {}", path), "cmd");
    match std::fs::remove_dir_all(&path) {
        Ok(_) => {
            emit_log(&window, "Cleaned successfully", "success");
            Ok("Cleaned".into())
        },
        Err(e) => {
            emit_log(&window, &format!("Failed: {}", e), "error");
            Err(e.to_string())
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct DirEntry {
    path: String,
    name: String, // Display name
    is_dir: bool,
    size: u64,
    size_pretty: String,
    percent: f64, // Usage relative to parent dir total
}

#[derive(Serialize, Deserialize, Debug)]
pub struct AnalyzerResult {
    path: String,
    entries: Vec<DirEntry>,
}

#[tauri::command]
async fn scan_directory(window: Window, path: Option<String>) -> Result<AnalyzerResult, String> {
    emit_log(&window, "Analyzing directory...", "info");
    
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
    let target_path = path.unwrap_or_else(|| home.clone());

    // Security check
    if !target_path.starts_with(&home) {
        emit_log(&window, "Security Violation: Access denied outside HOME", "error");
        return Err("Access denied".into());
    }

    // Run du -b --max-depth=1 <path>
    // Note: -b is bytes. Linux du supports it.
    let output = Command::new("du")
        .arg("-b")
        .arg("--max-depth=1")
        .arg(&target_path)
        .output()
        .map_err(|e| e.to_string())?;

    if !output.status.success() {
        return Err("Failed to scan directory (permission denied?)".into());
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut entries = Vec::new();
    let mut total_size = 0;

    // First pass to find total (usually the line with path ending in . or matching target_path)
    // Actually typically the last line is the total if we sort? No, du order varies.
    // du output: size path
    // The entry equal to target_path is the total.
    
    // Let's parse all first
    struct RawEntry {
        size: u64,
        path: String,
    }
    let mut raw_entries = Vec::new();

    for line in stdout.lines() {
        let parts: Vec<&str> = line.splitn(2, '\t').collect();
        if parts.len() == 2 {
            let size = parts[0].parse::<u64>().unwrap_or(0);
            let p = parts[1].to_string();
            raw_entries.push(RawEntry { size, path: p });
        }
    }

    // Find total size of current dir (the entry matching target_path)
    // Note: du might output target_path or target_path/ (rarely)
    // Robust check: Look for the entry with the same path as target_path
    // Filter out the "total" entry from the list of children
    
    // Normalize target path (remove trailing slash for comparison)
    let norm_target = target_path.strip_suffix('/').unwrap_or(&target_path);

    if let Some(root_entry) = raw_entries.iter().find(|e| {
        let norm_p = e.path.strip_suffix('/').unwrap_or(&e.path);
        norm_p == norm_target
    }) {
        total_size = root_entry.size;
    }

    // Iterate again to build DirEntry list
    for entry in raw_entries {
        // Skip the root entry itself from the list
        let norm_p = entry.path.strip_suffix('/').unwrap_or(&entry.path);
        if norm_p == norm_target {
            continue;
        }

        let name = Path::new(&entry.path).file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| entry.path.clone());
        
        let is_dir = Path::new(&entry.path).is_dir();
        
        let percent = if total_size > 0 {
            (entry.size as f64 / total_size as f64) * 100.0
        } else {
            0.0
        };

        entries.push(DirEntry {
            path: entry.path,
            name,
            is_dir,
            size: entry.size,
            size_pretty: format_size(entry.size),
            percent,
        });
    }

    // Sort by size desc
    entries.sort_by(|a, b| b.size.cmp(&a.size));

    Ok(AnalyzerResult {
        path: target_path,
        entries,
    })
}

#[tauri::command]
async fn delete_item(window: Window, path: String) -> Result<String, String> {
    emit_log(&window, &format!("Deleting item: {}", path), "info");

    let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
    if !path.starts_with(&home) {
        emit_log(&window, "Security Violation: Path outside HOME", "error");
        return Err("Security violation".into());
    }

    let p = Path::new(&path);
    if !p.exists() {
        return Err("Path not found".into());
    }

    let res = if p.is_dir() {
        std::fs::remove_dir_all(p)
    } else {
        std::fs::remove_file(p)
    };

    match res {
        Ok(_) => {
            emit_log(&window, "Deleted successfully", "success");
            Ok("Deleted".into())
        },
        Err(e) => {
            emit_log(&window, &format!("Failed to delete: {}", e), "error");
            Err(e.to_string())
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // FIX: Hardware acceleration issues on some Linux distros/VMs
    std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            greet, 
            scan_target, 
            clean_target, 
            get_system_status, 
            get_installed_apps, 
            uninstall_app, 
            scan_large_files, 
            delete_file,
            scan_dev_tools,
            clean_dev_tool,
            scan_directory,
            delete_item
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
