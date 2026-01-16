const { invoke } = window.__TAURI__.core;

// State
let targets = ["pacman", "yay", "flatpak", "cache"];
let cacheData = {};
let allApps = [];
let currentFilter = "all";
let currentSearch = "";

// UI Elements Container
const els = {};

// Log Logic
function appendLog(message, level = 'info') {
  const entry = document.createElement('div');
  entry.className = 'log-entry';
  const now = new Date().toLocaleTimeString();
  let levelClass = '';
  if (['info', 'success', 'error', 'cmd'].includes(level)) {
    levelClass = `log-${level}`;
  }
  entry.innerHTML = `<span style="color: #666">[${now}]</span> <span class="${levelClass}">${message}</span>`;
  if (els.logContent) {
    els.logContent.appendChild(entry);
    els.logContent.scrollTop = els.logContent.scrollHeight;
  }
}

// MD3 Dialog System
function showDialog(title, message, type = 'confirm') {
  return new Promise((resolve) => {
    const overlay = document.getElementById('dialog-overlay');
    const titleEl = document.getElementById('dialog-title');
    const messageEl = document.getElementById('dialog-message');
    const cancelBtn = document.getElementById('dialog-cancel');
    const confirmBtn = document.getElementById('dialog-confirm');

    titleEl.textContent = title;
    messageEl.textContent = message;

    // Show/hide cancel button based on type
    if (type === 'alert') {
      cancelBtn.style.display = 'none';
      confirmBtn.textContent = 'OK';
    } else {
      cancelBtn.style.display = 'block';
      confirmBtn.textContent = 'Confirm';
    }

    // Show dialog
    overlay.classList.remove('hidden');

    // Handle button clicks
    const handleConfirm = () => {
      overlay.classList.add('hidden');
      cleanup();
      resolve(true);
    };

    const handleCancel = () => {
      overlay.classList.add('hidden');
      cleanup();
      resolve(false);
    };

    const cleanup = () => {
      confirmBtn.removeEventListener('click', handleConfirm);
      cancelBtn.removeEventListener('click', handleCancel);
    };

    confirmBtn.addEventListener('click', handleConfirm);
    cancelBtn.addEventListener('click', handleCancel);
  });
}

async function setupLogListener() {
  try {
    const { listen } = window.__TAURI__.event;
    await listen('log-output', (event) => {
      const { message, level } = event.payload;
      appendLog(message, level);
    });
    appendLog("Log console connected.", "success");
  } catch (e) {
    console.error("Failed to setup log listener", e);
  }
}

function setupConsoleUi() {
  const consoleEl = document.getElementById('log-console');
  const resizeHandle = document.getElementById('log-resize');
  const toggleBtn = document.getElementById('btn-toggle-log');
  const clearBtn = document.getElementById('btn-clear-log');

  if (!consoleEl || !resizeHandle || !toggleBtn || !clearBtn) {
    console.warn("Log Console elements missing, skipping UI setup.");
    return;
  }

  // Toggle
  toggleBtn.addEventListener('click', () => {
    consoleEl.classList.toggle('minimized');
    toggleBtn.textContent = consoleEl.classList.contains('minimized') ? '⬆️' : '⬇️';
    toggleBtn.title = consoleEl.classList.contains('minimized') ? 'Restore' : 'Minimize';
  });

  // Clear
  clearBtn.addEventListener('click', () => {
    if (els.logContent) els.logContent.innerHTML = "";
  });

  // Resize Logic
  let isResizing = false;

  resizeHandle.addEventListener('mousedown', (e) => {
    isResizing = true;
    document.body.style.cursor = 'ns-resize';
    e.preventDefault(); // Prevent text selection
  });

  document.addEventListener('mousemove', (e) => {
    if (!isResizing) return;

    // Calculate new height: Window Height - Mouse Y
    // We are resizing from bottom
    const newHeight = window.innerHeight - e.clientY;

    // Limits
    if (newHeight >= 35 && newHeight < (window.innerHeight - 100)) {
      consoleEl.style.height = `${newHeight}px`;
    }
  });

  document.addEventListener('mouseup', () => {
    if (isResizing) {
      isResizing = false;
      document.body.style.cursor = '';
    }
  });
}

async function formatSize(bytes) {
  if (bytes === 0) return "0 B";
  const k = 1024;
  const sizes = ['B', 'KB', 'MB', 'GB', 'TB'];
  const i = Math.floor(Math.log(bytes) / Math.log(k));
  return parseFloat((bytes / Math.pow(k, i)).toFixed(2)) + ' ' + sizes[i];
}

async function scanAll() {
  if (els.totalVal) els.totalVal.textContent = "Scanning...";
  let totalSize = 0;
  let itemCount = 0;

  // Render loading state for all
  targets.forEach(t => {
    const sizeEl = document.getElementById(`size-${t}`);
    if (sizeEl) sizeEl.textContent = "...";
  });

  // Run scans in parallel
  const scanPromises = targets.map(async (t) => {
    try {
      const res = await invoke("scan_target", { target: t });
      cacheData[t] = res;

      // Update individual UI immediately
      const sizeEl = document.getElementById(`size-${t}`);
      if (sizeEl) sizeEl.textContent = res.size_pretty;

      return res;
    } catch (e) {
      console.error(`Failed to scan ${t}`, e);
      const sizeEl = document.getElementById(`size-${t}`);
      if (sizeEl) sizeEl.textContent = "Error";
      return null;
    }
  });

  // Wait for all to finish to calc totals
  const results = await Promise.all(scanPromises);

  results.forEach(res => {
    if (res) {
      totalSize += res.size;
      if (res.size > 0) itemCount++;
    }
  });

  if (els.totalVal) els.totalVal.textContent = await formatSize(totalSize);
  if (els.itemsVal) els.itemsVal.textContent = itemCount;

  // Disk stats (parallel to the above really, but let's just trigger it)
  try {
    const disk = await invoke("get_system_status");
    if (els.diskVal) {
      els.diskVal.textContent = `${disk.use_percentage} (${disk.used} / ${disk.total})`;
    }
  } catch (e) {
    console.error("Failed to get disk stats", e);
  }
}

async function cleanItem(target) {
  const btn = document.querySelector(`#item-${target} button`);
  if (!btn) return;
  const originalText = btn.textContent;
  btn.textContent = "Cleaning...";
  btn.disabled = true;

  try {
    const msg = await invoke("clean_target", { target });
    console.log(msg);
    btn.textContent = "Done";
    btn.style.backgroundColor = "#00b894";
    await scanAll();
  } catch (e) {
    console.error(e);
    btn.textContent = "Failed";
    btn.style.backgroundColor = "#d63031";
    setTimeout(() => {
      btn.textContent = originalText;
      btn.disabled = false;
      btn.style.backgroundColor = "";
    }, 3000);
  }
}

/* --- Apps Logic --- */
async function loadApps() {
  if (!els.appList) return;
  els.appList.innerHTML = '<div class="loading-spinner">Loading apps...</div>';
  try {
    allApps = await invoke("get_installed_apps");
    renderApps(allApps);
  } catch (e) {
    els.appList.innerHTML = `<div class="error-msg">Failed to load apps: ${e}</div>`;
  }
}

function renderApps(apps) {
  if (!els.appList) return;
  els.appList.innerHTML = "";
  if (apps.length === 0) {
    els.appList.innerHTML = "<div>No apps found.</div>";
    return;
  }
  const fragment = document.createDocumentFragment();
  apps.forEach(app => {
    const div = document.createElement('div');
    div.className = 'app-item';
    div.innerHTML = `
            <div class="app-info">
                <div class="app-name">
                    <span class="badge badge-${app.source}">${app.source}</span>
                    ${app.name}
                </div>
                <div class="app-meta">${app.version} ${app.description ? '- ' + app.description : ''}</div>
            </div>
            <button class="btn-uninstall" onclick="uninstallApp('${app.name}', '${app.source}')">Uninstall</button>
        `;
    fragment.appendChild(div);
  });
  els.appList.appendChild(fragment);
}

window.uninstallApp = async (name, source) => {
  if (!await showDialog('Confirm Uninstall', `Are you sure you want to uninstall ${name} (${source})?`)) return;
  try {
    await invoke("uninstall_app", { name, source });
    await showDialog('Success', `${name} uninstalled successfully.`, 'alert');
    loadApps();
  } catch (e) {
    await showDialog('Error', `Failed to uninstall ${name}: ${e}`, 'alert');
  }
};

function setupNavigation() {
  if (!els.navItems) return;
  els.navItems.forEach(item => {
    item.addEventListener('click', () => {
      els.navItems.forEach(n => n.classList.remove('active'));
      item.classList.add('active');
      const viewId = item.dataset.view;
      els.sections.forEach(s => {
        if (s.id === `view-${viewId}`) {
          s.classList.remove('hidden');
          if (viewId === 'apps' && allApps.length === 0) loadApps();
          if (viewId === 'analyzer' && !currentAnalyzerPath) scanDirectory("");
        } else {
          s.classList.add('hidden');
        }
      });
    });
  });
}

function setupFilters() {
  if (!els.filterBtns) return;
  els.filterBtns.forEach(btn => {
    btn.addEventListener('click', () => {
      els.filterBtns.forEach(b => b.classList.remove('active'));
      btn.classList.add('active');
      currentFilter = btn.dataset.filter;
      applyFilters();
    });
  });

  if (els.appSearch) {
    els.appSearch.addEventListener('input', (e) => {
      currentSearch = e.target.value.toLowerCase();
      applyFilters();
    });
  }
}

function applyFilters() {
  const filtered = allApps.filter(app => {
    const matchesSearch = app.name.toLowerCase().includes(currentSearch) ||
      (app.description && app.description.toLowerCase().includes(currentSearch));
    const matchesFilter = currentFilter === 'all' || app.source === currentFilter;
    return matchesSearch && matchesFilter;
  });
  renderApps(filtered);
}

function setupTheme() {
  const toggleBtn = document.getElementById('theme-toggle');
  const body = document.documentElement; // Apply to html tag

  // Load Saved
  const savedTheme = localStorage.getItem('theme') || 'dark';
  body.setAttribute('data-theme', savedTheme);
  updateToggleText(savedTheme);

  if (toggleBtn) {
    toggleBtn.addEventListener('click', () => {
      const current = body.getAttribute('data-theme');
      const newTheme = current === 'dark' ? 'light' : 'dark';

      body.setAttribute('data-theme', newTheme);
      localStorage.setItem('theme', newTheme);
      updateToggleText(newTheme);
    });
  }

  function updateToggleText(theme) {
    if (!toggleBtn) return;
    if (theme === 'dark') {
      toggleBtn.innerHTML = '<span class="icon">☀️</span> Light Mode';
    } else {
      toggleBtn.innerHTML = '<span class="icon">🌙</span> Dark Mode';
    }
  }
}

// Init
window.addEventListener("DOMContentLoaded", () => {
  // Populate elements
  els.totalVal = document.getElementById('total-val');
  els.itemsVal = document.getElementById('items-val');
  els.diskVal = document.getElementById('disk-val');
  els.navItems = document.querySelectorAll('.nav-item');
  els.sections = document.querySelectorAll('.view-section');
  els.btnScanAll = document.getElementById('btn-scan-all');
  els.appList = document.getElementById('app-list');
  els.appSearch = document.getElementById('app-search');
  els.filterBtns = document.querySelectorAll('.btn-filter');
  els.logContent = document.getElementById('log-content');
  els.btnClearLog = document.getElementById('btn-clear-log');

  setupLogListener();
  setupConsoleUi();
  setupNavigation();
  setupFilters();
  setupTheme();

  window.cleanItem = cleanItem; // Global for onclick

  // Dashboard Scan
  if (els.btnScanAll) {
    els.btnScanAll.addEventListener('click', scanAll);
    scanAll(); // Auto scan on load
  }

  // Log Clear
  if (els.btnClearLog) {
    els.btnClearLog.addEventListener('click', () => {
      if (els.logContent) els.logContent.innerHTML = '';
    });
  }

  // Huge Files
  const btnScanHuge = document.getElementById('btn-scan-huge');
  if (btnScanHuge) {
    btnScanHuge.addEventListener('click', scanHugeFiles);
  }

  // Dev Tools
  const btnScanDevTools = document.getElementById('btn-scan-devtools');
  if (btnScanDevTools) {
    btnScanDevTools.addEventListener('click', scanDevTools);
  }

  // Analyzer - auto scan on view?
  // We handle nav click in setupNavigation, but we might want to auto-scan home when opening analyzer first time?
});

/* --- Huge Files Logic --- */
async function scanHugeFiles() {
  const listEl = document.getElementById('huge-list');
  listEl.innerHTML = '<div class="loading-spinner">Scanning...</div>';

  try {
    const files = await invoke("scan_large_files");
    renderHugeFiles(files);
  } catch (e) {
    listEl.innerHTML = `<div class="error-msg">Scan failed: ${e}</div>`;
  }
}

function renderHugeFiles(files) {
  const listEl = document.getElementById('huge-list');
  listEl.innerHTML = "";

  if (files.length === 0) {
    listEl.innerHTML = '<div class="placeholder-text">No huge files found.</div>';
    return;
  }

  files.forEach(file => {
    const div = document.createElement('div');
    div.className = 'file-item';
    div.innerHTML = `
            <div class="file-info">
                <div class="file-path">${file.path}</div>
                <div class="file-size">${file.size_pretty}</div>
            </div>
            <button class="btn-delete" onclick="deleteFile('${file.path.replace(/'/g, "\\'")}')">Delete</button>
        `;
    listEl.appendChild(div);
  });
}

window.deleteFile = async (path) => {
  if (!await showDialog('Confirm Delete', `Permanently delete this file?\n${path}`)) return;

  try {
    await invoke("delete_file", { path });
    // alert handled by log mostly, but let's refresh
    scanHugeFiles();
  } catch (e) {
    await showDialog('Error', `Failed to delete: ${e}`, 'alert');
  }
};

/* --- Dev Tools Logic --- */
async function scanDevTools() {
  const listEl = document.getElementById('devtools-list');
  listEl.innerHTML = '<div class="loading-spinner">Scanning...</div>';

  try {
    const tools = await invoke("scan_dev_tools");
    renderDevTools(tools);
  } catch (e) {
    listEl.innerHTML = `<div class="error-msg">Scan failed: ${e}</div>`;
  }
}

function renderDevTools(tools) {
  const listEl = document.getElementById('devtools-list');
  listEl.innerHTML = "";

  if (tools.length === 0) {
    listEl.innerHTML = '<div class="placeholder-text">No dev tools caches found.</div>';
    return;
  }

  tools.forEach(tool => {
    const div = document.createElement('div');
    div.className = 'app-item'; // Reuse app item style
    div.innerHTML = `
            <div class="app-info">
                <div class="app-name">
                    <span style="font-size: 1.2em; margin-right: 5px;">${tool.icon}</span>
                    ${tool.name}
                </div>
                <div class="app-meta">${tool.path}</div>
                <div style="font-weight: bold; color: var(--accent-primary); margin-top: 4px;">${tool.size_pretty}</div>
            </div>
            <button class="btn-uninstall" onclick="cleanDevTool('${tool.id}', '${tool.path.replace(/'/g, "\\'")}')">Clean</button>
        `;
    listEl.appendChild(div);
  });
}

window.cleanDevTool = async (id, path) => {
  if (!await showDialog('Confirm Clean', `Are you sure you want to clean ${id} cache?\nThis will delete: ${path}`)) return;

  try {
    await invoke("clean_dev_tool", { id, path });
    // Refresh
    scanDevTools();
  } catch (e) {
    await showDialog('Error', `Failed to clean: ${e}`, 'alert');
  }
};



/* --- Analyzer Logic --- */
let currentAnalyzerPath = "";
let appHome = ""; // To store the base HOME path
let currentEntries = []; // Store entries for sorting
let sortCol = 'size';
let sortDesc = true;

async function scanDirectory(path) {
  const listEl = document.getElementById('analyzer-list');
  listEl.innerHTML = '<div class="loading-spinner">Analyzing...</div>';

  // Normalize path to empty if null/undefined
  if (!path) path = "";

  try {
    const res = await invoke("scan_directory", { path: path || null });
    currentAnalyzerPath = res.path;
    currentEntries = res.entries; // Store for sorting

    // Capture HOME if scanning root/empty or if not set
    if (!appHome && !path) {
      appHome = res.path;
    }
    // If we don't have appHome yet (e.g. user refreshed on subpath?), assume this *could* be related to home.
    // But safer to just scan("") once on init? We do that in DOMContentLoaded.

    renderBreadcrumbs(res.path);
    renderAnalyzer(currentEntries);
  } catch (e) {
    listEl.innerHTML = `<div class="error-msg">Analysis failed: ${e}</div>`;
  }
}

window.sortAnalyzer = (col) => {
  if (sortCol === col) {
    sortDesc = !sortDesc; // Toggle
  } else {
    sortCol = col;
    sortDesc = true; // Default desc
  }

  // Sort logic
  currentEntries.sort((a, b) => {
    let valA = a[col];
    let valB = b[col];

    // Handle strings case insensitive
    if (typeof valA === 'string') valA = valA.toLowerCase();
    if (typeof valB === 'string') valB = valB.toLowerCase();

    if (valA < valB) return sortDesc ? 1 : -1;
    if (valA > valB) return sortDesc ? -1 : 1;
    return 0;
  });

  renderAnalyzer(currentEntries);
}

function renderBreadcrumbs(fullPath) {
  const crumbEl = document.getElementById('analyzer-breadcrumbs');

  // Determine relative path from appHome
  let displayParts = [];

  // If we know appHome and fullPath starts with it
  if (appHome && fullPath.startsWith(appHome)) {
    displayParts.push({ name: "~", path: appHome });

    const rel = fullPath.substring(appHome.length);
    // rel is like "/Downloads/subdir" or empty
    const parts = rel.split('/').filter(p => p.length > 0);

    let currentAccum = appHome;
    parts.forEach(p => {
      currentAccum += `/${p}`;
      displayParts.push({ name: p, path: currentAccum });
    });
  } else {
    // Fallback if weird path or appHome not set
    displayParts.push({ name: fullPath, path: fullPath });
  }

  // Up Button Logic
  const upPath = fullPath.split('/').slice(0, -1).join('/');

  // Render
  let html = `
        <button class="crumb-btn" onclick="scanDirectory('${upPath}')" title="Go Up" style="margin-right: 10px;">
           <span style="font-size: 1.2em;">⬆️</span>
        </button>
    `;

  html += displayParts.map((item, index) => {
    const isLast = index === displayParts.length - 1;
    // Last item usually not clickable or just bold
    return `
            <span class="crumb ${isLast ? 'active' : ''}" onclick="scanDirectory('${item.path.replace(/'/g, "\\'")}')">
                ${item.name}
            </span>
        `;
  }).join(''); // CSS handles separator

  crumbEl.innerHTML = html;
}

function renderAnalyzer(entries) {
  const listEl = document.getElementById('analyzer-list');
  listEl.innerHTML = "";

  if (entries.length === 0) {
    listEl.innerHTML = '<div class="placeholder-text">Empty directory.</div>';
    return;
  }

  const fragment = document.createDocumentFragment();

  entries.forEach(entry => {
    const div = document.createElement('div');
    div.className = 'dir-item';

    // Navigation click
    if (entry.is_dir) {
      div.onclick = (e) => {
        if (e.target.closest('button')) return;
        scanDirectory(entry.path);
      };
    }

    const icon = entry.is_dir ? '📁' : '📄';
    const percent = entry.percent;
    const percentStr = percent < 0.1 && percent > 0 ? "< 0.1%" : `${percent.toFixed(1)}%`;

    div.innerHTML = `
            <div class="dir-icon">${icon}</div>
            
            <div class="dir-name-col" title="${entry.name}">
                ${entry.name}
            </div>
            
            <div class="dir-usage-col">
                <div class="usage-track">
                    <div class="usage-fill" style="width: ${percent}%;"></div>
                </div>
            </div>
            
            <div class="dir-size">
                ${entry.size_pretty}
                <small>${percentStr}</small>
            </div>
            
            <div class="dir-action">
                <button class="btn-delete-icon" onclick="deleteItem('${entry.path.replace(/'/g, "\\'")}')" title="Delete">🗑️</button>
            </div>
        `;
    fragment.appendChild(div);
  });

  listEl.appendChild(fragment);
}

window.deleteItem = async (path) => {
  if (!await showDialog('Confirm Delete', `Permanently delete?\n${path}`)) return;

  try {
    await invoke("delete_item", { path });
    // Refresh current dir
    scanDirectory(currentAnalyzerPath);
  } catch (e) {
    await showDialog('Error', `Failed to delete: ${e}`, 'alert');
  }
};

window.scanDirectory = scanDirectory; // Global


