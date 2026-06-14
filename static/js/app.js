const STATE = {
  token: null,
  initialized: false,
  authenticated: false,
  currentView: 'entries',
  entries: [],
  currentEntry: null,
  moods: {},
  milestones: [],
  currentPage: 1,
  searchQuery: '',
  editorContent: '',
  editorFullscreen: false,
  previewEnabled: true,
  calendarDate: new Date(),
  theme: 'light',
};

const uploadState = {
  items: [],
  processing: false,
  panelOpen: false,
};

function expireSession() {
  if (!STATE.token) return;
  STATE.token = null;
  STATE.authenticated = false;
  STATE.flashMessage = 'Session expired - logged in from another window';
  localStorage.removeItem('freate_auth_token');
  render();
}

const API = {
  headers() {
    const h = { 'Content-Type': 'application/json' };
    if (STATE.token) h['Authorization'] = `Bearer ${STATE.token}`;
    return h;
  },
  async handleResponse(res) {
    if (res.status === 401 && STATE.token) {
      expireSession();
      const err = new Error('Session expired');
      err.code = 401;
      throw err;
    }
    return res.json();
  },
  async get(path) {
    const res = await fetch(path, { headers: this.headers() });
    return this.handleResponse(res);
  },
  async post(path, body) {
    const res = await fetch(path, {
      method: 'POST',
      headers: this.headers(),
      body: body ? JSON.stringify(body) : undefined,
    });
    return this.handleResponse(res);
  },
  async put(path, body) {
    const res = await fetch(path, {
      method: 'PUT',
      headers: this.headers(),
      body: JSON.stringify(body),
    });
    return this.handleResponse(res);
  },
  async del(path) {
    const res = await fetch(path, {
      method: 'DELETE',
      headers: this.headers(),
    });
    return this.handleResponse(res);
  },
  async upload(path, file) {
    const formData = new FormData();
    formData.append('file', file);
    const res = await fetch(path, {
      method: 'POST',
      headers: { 'Authorization': `Bearer ${STATE.token}` },
      body: formData,
    });
    return this.handleResponse(res);
  }
};

function fileUrl(id) {
  return `/files/${id}`;
}

async function init() {
  try {
    serverDown = false;
    connectionErrorCount = 0;
    const savedToken = localStorage.getItem('freate_auth_token');

    if (savedToken) {
      const res = await fetch('/api/refresh', {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
          'Authorization': `Bearer ${savedToken}`,
        },
      });
      if (res.ok) {
        const data = await res.json();
        STATE.token = data.token;
        STATE.authenticated = true;
        STATE.initialized = data.initialized;
        localStorage.setItem('freate_auth_token', data.token);
      } else {
        STATE.token = null;
        STATE.authenticated = false;
        localStorage.removeItem('freate_auth_token');
      }
    }

    if (!STATE.token) {
      const status = await API.get('/api/status');
      STATE.initialized = status.initialized;
      STATE.authenticated = status.authenticated;
    }

    changeTheme(STATE.theme);
    render();
    setupLiveReload();
  } catch (e) {
    showServerDownScreen();
  }
}

let liveReloadSource = null;
let serverDown = false;
let connectionErrorCount = 0;
let liveReloadInitialConnect = true;
const MAX_CONNECTION_ERRORS = 3;

function showServerDownScreen() {
  serverDown = true;
  const app = document.getElementById('app');
  app.innerHTML = `
    <div class="shutdown-overlay">
      <div class="shutdown-card">
        <div class="shutdown-icon">
          <svg width="64" height="64" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="12" cy="12" r="10"/>
            <line x1="12" y1="8" x2="12" y2="12"/>
            <line x1="12" y1="16" x2="12.01" y2="16"/>
          </svg>
        </div>
        <h1 class="text-2xl font-bold mt-4 font-serif">Connection Lost</h1>
        <p class="text-stone-500 mt-2">Unable to connect to the diary server.</p>
        <p class="text-sm text-stone-400 mt-1">The server may be down or restarting.</p>
        <button onclick="retryConnection()" class="btn btn-primary mt-4">Retry Connection</button>
      </div>
    </div>
  `;
}

function hideServerDownScreen() {
  serverDown = false;
  connectionErrorCount = 0;
  STATE.flashMessage = 'Connection restored';
  render();
}

function retryConnection() {
  if (liveReloadSource) {
    liveReloadSource.close();
    liveReloadSource = null;
  }
  connectionErrorCount = 0;
  init();
}

async function checkSession() {
  if (serverDown) return;
  if (!STATE.token) return;
  const currentToken = STATE.token;
  try {
    const status = await API.get('/api/status');
    if (STATE.token !== currentToken) return;
    if (!status.authenticated) expireSession();
  } catch (e) {
    if (e.message === 'Session expired') return;
    if (!serverDown) {
      connectionErrorCount++;
      if (connectionErrorCount >= MAX_CONNECTION_ERRORS * 2) showServerDownScreen();
    }
  }
}

function setupLiveReload() {
  if (liveReloadSource) {
    liveReloadSource.close();
    liveReloadSource = null;
  }
  const evtSource = new EventSource('/api/events');
  liveReloadSource = evtSource;
  liveReloadInitialConnect = true;
  const refreshViews = ['entries', 'calendar', 'mood', 'milestones', 'stats', 'files'];
  evtSource.addEventListener('entry_created', () => refreshOnView('entries'));
  evtSource.addEventListener('entry_updated', () => refreshOnView('entries'));
  evtSource.addEventListener('entry_deleted', () => refreshOnView('entries'));
  evtSource.addEventListener('mood_set', () => refreshOnView(['mood', 'stats', 'calendar', 'entries']));
  evtSource.addEventListener('milestone_created', () => refreshOnView(['milestones', 'calendar']));
  evtSource.addEventListener('milestone_deleted', () => refreshOnView(['milestones', 'calendar']));
  evtSource.addEventListener('file_uploaded', () => refreshOnView('files'));
  evtSource.addEventListener('file_deleted', () => refreshOnView('files'));
  evtSource.addEventListener('shutdown', () => showShutdownScreen());
  evtSource.addEventListener('session_invalidated', checkSession);
  evtSource.onopen = () => {
    connectionErrorCount = 0;
    if (serverDown) hideServerDownScreen();
    else if (!liveReloadInitialConnect) render();
    liveReloadInitialConnect = false;
  };
  evtSource.onerror = () => {
    connectionErrorCount++;
    if (connectionErrorCount >= MAX_CONNECTION_ERRORS && !serverDown) showServerDownScreen();
  };
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') checkSession();
  });
  window.addEventListener('focus', checkSession);
  setInterval(checkSession, 60000);
}

function refreshOnView(views) {
  const current = STATE.currentView;
  const list = Array.isArray(views) ? views : [views];
  if (list.includes(current)) {
    render();
  }
}

function render() {
  const app = document.getElementById('app');
  if (!STATE.initialized) {
    app.innerHTML = setupScreen();
    document.getElementById('setup-form')?.addEventListener('submit', handleSetup);
    return;
  }
  if (!STATE.authenticated || !STATE.token) {
    app.innerHTML = loginScreen();
    document.getElementById('login-form')?.addEventListener('submit', handleLogin);
    return;
  }
  app.innerHTML = mainLayout();
  renderSidebar();
  renderView();
  attachEventListeners();
}

function setupScreen() {
  return `
    <div class="auth-container">
      <div class="auth-logo">
        <svg viewBox="0 0 24 24"><path d="M4 6h16v2H4zm0 5h12v2H4zm0 5h14v2H4z"/></svg>
      </div>
      <h1 class="text-3xl font-bold">Freate Diary</h1>
      <p class="subtitle">Welcome! Create your master password to get started.</p>
      <form id="setup-form">
        <div class="mb-4">
          <label class="block text-sm text-stone-500 mb-1">Master Password</label>
          <input type="password" id="password" class="input-field" required minlength="8" placeholder="At least 8 characters">
        </div>
        <div class="mb-4">
          <label class="block text-sm text-stone-500 mb-1">Confirm Password</label>
          <input type="password" id="confirm-password" class="input-field" required placeholder="Confirm your password">
        </div>
        <div id="setup-error" class="text-rose-400 text-sm mb-3 hidden"></div>
        <button type="submit" class="btn btn-primary w-full">Create Vault</button>
      </form>
      <p class="text-xs text-stone-400 mt-4 text-center italic">This password cannot be recovered. Store it safely.</p>
    </div>
  `;
}

function loginScreen() {
  const flash = STATE.flashMessage;
  STATE.flashMessage = null;
  return `
    <div class="auth-container">
      <div class="auth-logo">
        <svg viewBox="0 0 24 24"><path d="M4 6h16v2H4zm0 5h12v2H4zm0 5h14v2H4z"/></svg>
      </div>
      <h1 class="text-3xl font-bold">Freate Diary</h1>
      <p class="subtitle">Enter your master password to unlock the diary.</p>
      ${flash ? `<div class="text-amber-500 text-sm mb-3 text-center font-semibold">${flash}</div>` : ''}
      <form id="login-form">
        <div class="mb-4">
          <label class="block text-sm text-stone-500 mb-1">Master Password</label>
          <input type="password" id="password" class="input-field" required placeholder="Enter master password">
        </div>
        <div id="login-error" class="text-rose-400 text-sm mb-3 hidden"></div>
        <button type="submit" class="btn btn-primary w-full">Unlock</button>
      </form>
    </div>
  `;
}

const NAV_ICONS = {
  entries: '<svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 00-2 2v16a2 2 0 002 2h12a2 2 0 002-2V8z"/><polyline points="14 2 14 8 20 8"/><line x1="16" y1="13" x2="8" y2="13"/><line x1="16" y1="17" x2="8" y2="17"/><polyline points="10 9 9 9 8 9"/></svg>',
  calendar: '<svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="18" rx="2" ry="2"/><line x1="16" y1="2" x2="16" y2="6"/><line x1="8" y1="2" x2="8" y2="6"/><line x1="3" y1="10" x2="21" y2="10"/></svg>',
  mood: '<svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><path d="M8 14s1.5 2 4 2 4-2 4-2"/><line x1="9" y1="9" x2="9.01" y2="9"/><line x1="15" y1="9" x2="15.01" y2="9"/></svg>',
  milestones: '<svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/></svg>',
  stats: '<svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="20" x2="18" y2="10"/><line x1="12" y1="20" x2="12" y2="4"/><line x1="6" y1="20" x2="6" y2="14"/></svg>',
  search: '<svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg>',
  files: '<svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M13 2H6a2 2 0 00-2 2v16a2 2 0 002 2h12a2 2 0 002-2V9z"/><polyline points="13 2 13 9 20 9"/><path d="M9 13h6M9 17h6"/></svg>',
  settings: '<svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 00.33 1.82l.06.06a2 2 0 010 2.83 2 2 0 01-2.83 0l-.06-.06a1.65 1.65 0 00-1.82-.33 1.65 1.65 0 00-1 1.51V21a2 2 0 01-4 0v-.09A1.65 1.65 0 009 19.4a1.65 1.65 0 00-1.82.33l-.06.06a2 2 0 01-2.83-2.83l.06-.06A1.65 1.65 0 004.68 15a1.65 1.65 0 00-1.51-1H3a2 2 0 010-4h.09A1.65 1.65 0 004.6 9a1.65 1.65 0 00-.33-1.82l-.06-.06a2 2 0 012.83-2.83l.06.06A1.65 1.65 0 009 4.68a1.65 1.65 0 001-1.51V3a2 2 0 014 0v.09a1.65 1.65 0 001 1.51 1.65 1.65 0 001.82-.33l.06-.06a2 2 0 012.83 2.83l-.06.06A1.65 1.65 0 0019.4 9a1.65 1.65 0 001.51 1H21a2 2 0 010 4h-.09a1.65 1.65 0 00-1.51 1z"/></svg>',
};

function mainLayout() {
  return `
    <div class="header-bar">
      <h1 class="font-serif">Freate Diary</h1>
      <div class="header-actions">
        <span id="current-mood-display" class="flex items-center gap-1"></span>
        <button onclick="setView('entries')" class="btn btn-ghost btn-sm">Entries</button>
        <button onclick="setView('new-entry')" class="btn btn-primary btn-sm">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>
          New Entry
        </button>
        <button onclick="handleLogout()" class="btn btn-ghost btn-sm">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 21H5a2 2 0 01-2-2V5a2 2 0 012-2h4"/><polyline points="16 17 21 12 16 7"/><line x1="21" y1="12" x2="9" y2="12"/></svg>
          Lock
        </button>
        <button onclick="handleShutdown()" class="btn btn-danger-outline btn-sm">Shutdown</button>
      </div>
    </div>
    <div class="main-layout">
      <div class="sidebar">
        <div class="sidebar-brand">
          <div class="sidebar-brand-icon">
            <svg viewBox="0 0 24 24"><path d="M4 6h16v2H4zm0 5h12v2H4zm0 5h14v2H4z"/></svg>
          </div>
          <div>
            <div class="sidebar-brand-text">Freate Diary</div>
            <div class="sidebar-brand-sub">Private Journal</div>
          </div>
        </div>
        <nav>
          <a class="${STATE.currentView === 'entries' ? 'active' : ''}" onclick="setView('entries')">${NAV_ICONS.entries} Diary Entries</a>
          <a class="${STATE.currentView === 'calendar' ? 'active' : ''}" onclick="setView('calendar')">${NAV_ICONS.calendar} Calendar</a>
          <a class="${STATE.currentView === 'mood' ? 'active' : ''}" onclick="setView('mood')">${NAV_ICONS.mood} Mood Tracker</a>
          <a class="${STATE.currentView === 'milestones' ? 'active' : ''}" onclick="setView('milestones')">${NAV_ICONS.milestones} Milestones</a>
          <a class="${STATE.currentView === 'stats' ? 'active' : ''}" onclick="setView('stats')">${NAV_ICONS.stats} Statistics</a>
          <a class="${STATE.currentView === 'search' ? 'active' : ''}" onclick="setView('search')">${NAV_ICONS.search} Search</a>
          <a class="${STATE.currentView === 'files' ? 'active' : ''}" onclick="setView('files')">${NAV_ICONS.files} Files</a>
          <a class="${STATE.currentView === 'settings' ? 'active' : ''}" onclick="setView('settings')">${NAV_ICONS.settings} Settings</a>
        </nav>
        <div class="mt-6">
          <h2>Quick Mood</h2>
          <div class="mood-selector">${moodButtons(-1)}</div>
        </div>
      </div>
      <div class="content-area" id="view-content"></div>
    </div>
    <button class="fab" onclick="toggleUploadPanel()" title="Upload file">
      <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>
    </button>
    <div id="upload-panel" class="upload-panel hidden">
      <div class="upload-panel-header">
        <span class="font-semibold">Upload Files</span>
        <button onclick="closeUploadPanel()" class="btn btn-ghost btn-xs">✕</button>
      </div>
      <div class="upload-panel-body">
        <div id="upload-panel-list" class="upload-panel-list"></div>
        <div class="upload-panel-footer">
          <label class="upload-add-btn cursor-pointer">
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>
            Add Files
            <input type="file" multiple class="hidden" onchange="addFilesToUpload(event)">
          </label>
        </div>
      </div>
    </div>
  `;
}

function renderSidebar() {
  const nav = document.querySelector('.sidebar nav');
  if (!nav) return;
  nav.querySelectorAll('a').forEach(a => {
    const m = a.getAttribute('onclick')?.match(/setView\('(\w+)'\)/);
    a.classList.toggle('active', m ? m[1] === STATE.currentView : false);
  });
}

async function renderView() {
  const container = document.getElementById('view-content');
  if (!container) return;

  switch (STATE.currentView) {
    case 'entries':
      await renderEntries(container);
      break;
    case 'new-entry':
      renderEditor(container, null);
      break;
    case 'edit-entry':
      renderEditor(container, STATE.currentEntry);
      break;
    case 'view-entry':
      renderEntryView(container, STATE.currentEntry);
      break;
    case 'calendar':
      await renderCalendar(container);
      break;
    case 'mood':
      await renderMoodTracker(container);
      break;
    case 'milestones':
      await renderMilestones(container);
      break;
    case 'stats':
      await renderStats(container);
      break;
    case 'search':
      renderSearch(container);
      break;
    case 'files':
      await renderFileManager(container);
      break;
    case 'settings':
      renderSettings(container);
      break;
    default:
      container.innerHTML = '<p>View not found</p>';
  }
}

async function renderEntries(container) {
  const query = STATE.searchQuery ? `?search=${encodeURIComponent(STATE.searchQuery)}&page=${STATE.currentPage}` : `?page=${STATE.currentPage}`;
  const data = await API.get(`/api/entries${query}`);

  container.innerHTML = `
    <div class="flex justify-between items-center mb-4">
      <h2 class="text-xl font-bold">Diary Entries</h2>
      <button onclick="setView('new-entry')" class="btn btn-primary">+ New Entry</button>
    </div>
    <div class="mb-4">
      <input type="text" class="input-field" placeholder="Search entries..." value="${STATE.searchQuery}" onkeyup="handleSearch(event)">
    </div>
    <div class="entry-list">
      ${data.items.length === 0 ? '<p class="text-stone-400 text-center py-8 italic">No entries yet. Start writing!</p>' : ''}
      ${data.items.map(entry => `
        <div class="entry-card" onclick="viewEntry('${entry.id}')">
          <div class="flex justify-between items-start">
            <div>
              <h3 class="font-semibold">${escapeHtml(entry.title || 'Untitled')}</h3>
              <div class="text-sm text-stone-400 mt-1">${formatDate(entry.created_at)}</div>
            </div>
            <div class="flex gap-2 items-center">
              ${entry.mood_level ? `<span class="text-lg">${moodEmoji(entry.mood_level)}</span>` : ''}
              ${entry.is_milestone ? '<span class="text-amber-500 text-xs">★</span>' : ''}
            </div>
          </div>
          <p class="text-sm text-stone-400 mt-2 line-clamp-2">${escapeHtml(stripHtml(entry.content).substring(0, 150))}</p>
        </div>
      `).join('')}
    </div>
    ${renderPagination(data.total, data.page, data.page_size)}
  `;
}

function renderPagination(total, page, pageSize) {
  const pages = Math.ceil(total / pageSize);
  if (pages <= 1) return '';
  let html = '<div class="flex justify-center gap-2 mt-4">';
  for (let i = 1; i <= pages; i++) {
    html += `<button class="btn ${i === page ? 'btn-primary' : 'btn-secondary'} btn-sm" onclick="goToPage(${i})">${i}</button>`;
  }
  html += '</div>';
  return html;
}

function renderEditor(container, entry) {
  const title = entry ? entry.title : '';
  const content = entry ? entry.content : '';
  STATE.editorContent = content;
  const isEdit = !!entry;

  container.innerHTML = `
    <div class="flex justify-between items-center mb-4">
      <h2 class="text-xl font-bold">${isEdit ? 'Edit Entry' : 'New Entry'}</h2>
      <div class="flex gap-2">
        <button onclick="togglePreview()" class="btn btn-secondary text-sm">${STATE.previewEnabled ? 'Editor Only' : 'Preview'}</button>
        <button onclick="toggleFullscreen()" class="btn btn-secondary text-sm">${STATE.editorFullscreen ? 'Exit Fullscreen' : 'Fullscreen'}</button>
        <button onclick="saveEntry('${isEdit ? entry.id : ''}')" class="btn btn-primary text-sm">Save</button>
      </div>
    </div>
    <div class="mb-3">
      <input type="text" id="entry-title" class="input-field text-lg font-bold" placeholder="Entry title..." value="${escapeHtml(title)}">
    </div>
    <div class="mb-3">
      <label class="block text-sm text-stone-500 mb-1">Mood</label>
      <div class="mood-selector">${moodButtons(entry ? entry.mood_level : null)}</div>
    </div>
    <div class="mb-3 flex items-center gap-3">
      <label class="flex items-center gap-2">
        <input type="checkbox" id="entry-milestone" ${entry && entry.is_milestone ? 'checked' : ''}>
        <span class="text-sm">Mark as Milestone</span>
      </label>
      <input type="text" id="milestone-label" class="input-field text-sm flex-1" placeholder="Milestone label (e.g., Birthday)" value="${entry && entry.milestone_label ? escapeHtml(entry.milestone_label) : ''}">
    </div>
    <div class="toolbar">
      <button onclick="insertMarkdown('**', '**')" title="Bold"><b>B</b></button>
      <button onclick="insertMarkdown('*', '*')" title="Italic"><i>I</i></button>
      <button onclick="insertMarkdown('### ', '')" title="Heading">H3</button>
      <button onclick="insertMarkdown('- ', '')" title="List">List</button>
      <button onclick="insertMarkdown('1. ', '')" title="Numbered List">1.</button>
      <button onclick="insertMarkdown('[', '](url)')" title="Link">Link</button>
      <button onclick="insertMarkdown('![', '](url)')" title="Image">Img</button>
      <button onclick="insertCodeBlock()" title="Code Block">&lt;/&gt;</button>
      <button onclick="insertTable()" title="Table">Tbl</button>
      <span class="separator"></span>
      <button onclick="document.getElementById('file-input').click()" title="Attach File">File</button>
      <button onclick="insertMarkdown('$', '$')" title="Math">∑</button>
      <input type="file" id="file-input" class="hidden" multiple onchange="handleFileUpload(event)">
    </div>
    <div class="editor-container ${STATE.editorFullscreen ? 'fullscreen' : ''}">
      <textarea id="editor" class="editor-textarea" oninput="updatePreview(this.value)" placeholder="Write your diary entry in Markdown...">${escapeHtml(content)}</textarea>
      ${STATE.previewEnabled ? `<div id="preview" class="preview-pane"></div>` : ''}
    </div>
  `;

  updatePreview(content);
}

function renderEntryView(container, entry) {
  if (!entry) {
    container.innerHTML = '<p>Entry not found</p>';
    return;
  }
  container.innerHTML = `
    <div class="flex justify-between items-start mb-4">
      <div>
        <h2 class="text-2xl font-bold">${escapeHtml(entry.title)}</h2>
        <div class="text-sm text-stone-400 mt-1">${formatDate(entry.created_at)}${entry.created_at !== entry.updated_at ? ' (edited)' : ''}</div>
      </div>
      <div class="flex gap-2">
        <button onclick="editEntry('${entry.id}')" class="btn btn-secondary text-sm">Edit</button>
        <button onclick="deleteEntry('${entry.id}')" class="btn btn-danger text-sm">Delete</button>
      </div>
    </div>
    ${entry.mood_level ? `<div class="mb-3 flex items-center gap-2"><span class="text-2xl">${moodEmoji(entry.mood_level)}</span><span>${moodLabel(entry.mood_level)}</span></div>` : ''}
    ${entry.is_milestone ? `<div class="mb-3 inline-block bg-amber-50 text-amber-600 px-3 py-1 rounded-full text-sm">★ ${escapeHtml(entry.milestone_label || 'Milestone')}</div>` : ''}
    <div id="view-preview" class="preview-pane border-0 p-0"></div>
  `;
  renderMarkdownTo(document.getElementById('view-preview'), entry.content);
}

async function renderCalendar(container) {
  const year = STATE.calendarDate.getFullYear();
  const month = STATE.calendarDate.getMonth();
  const today = new Date();
  const firstDay = new Date(year, month, 1);
  const lastDay = new Date(year, month + 1, 0);
  const startPad = firstDay.getDay();
  const daysInMonth = lastDay.getDate();

  const startDate = `${year}-${String(month+1).padStart(2,'0')}-01`;
  const endDate = `${year}-${String(month+1).padStart(2,'0')}-${String(daysInMonth).padStart(2,'0')}`;

  const [moods, milestones] = await Promise.all([
    API.get(`/api/moods/range?start=${startDate}&end=${endDate}`),
    API.get(`/api/milestones?${startDate ? `date=${startDate}` : ''}`)
  ]);

  const moodMap = {};
  if (Array.isArray(moods)) moods.forEach(m => { moodMap[m.date] = m.mood_level; });

  const milestoneMap = {};
  if (Array.isArray(milestones)) milestones.forEach(m => {
    if (m.date >= startDate && m.date <= endDate) milestoneMap[m.date] = { title: m.title, mood_level: m.mood_level };
  });

  const monthNames = ['January','February','March','April','May','June','July','August','September','October','November','December'];

  let html = `
    <div>
      <div class="calendar-header">
        <button onclick="changeMonth(-1)" class="btn btn-secondary text-sm">←</button>
        <h2 class="text-xl font-bold">${monthNames[month]} ${year}</h2>
        <div class="flex gap-2">
          <button onclick="changeMonth(1)" class="btn btn-secondary text-sm">→</button>
          <button onclick="goToToday()" class="btn btn-secondary text-sm">Today</button>
        </div>
      </div>
      <div class="calendar-grid">
        <div class="calendar-weekday">Sun</div>
        <div class="calendar-weekday">Mon</div>
        <div class="calendar-weekday">Tue</div>
        <div class="calendar-weekday">Wed</div>
        <div class="calendar-weekday">Thu</div>
        <div class="calendar-weekday">Fri</div>
        <div class="calendar-weekday">Sat</div>
  `;

  for (let i = 0; i < startPad; i++) {
    html += '<div class="calendar-day other-month"></div>';
  }

  for (let d = 1; d <= daysInMonth; d++) {
    const dateStr = `${year}-${String(month+1).padStart(2,'0')}-${String(d).padStart(2,'0')}`;
    const isToday = today.getFullYear() === year && today.getMonth() === month && today.getDate() === d;
    const mood = moodMap[dateStr];
    const milestone = milestoneMap[dateStr];

    html += `
      <div class="calendar-day ${isToday ? 'today' : ''}" onclick="openDay('${dateStr}')">
        ${d}
        ${mood ? `<div class="mood-indicator" style="background: ${moodColor(mood)}"></div>` : ''}
        ${milestone ? '<div class="milestone-icon">★</div>' : ''}
      </div>
    `;
  }

  html += '</div></div>';
  container.innerHTML = html;
}

async function renderMoodTracker(container) {
  const stats = await API.get('/api/moods/stats');

  const today = new Date().toISOString().split('T')[0];
  const currentMood = stats.current_mood;

  container.innerHTML = `
    <h2 class="text-xl font-bold mb-4">Mood Tracker</h2>
    <div class="card mb-4">
      <div class="stat-label">Today's Mood</div>
      <div class="mood-selector">${moodButtons(currentMood)}</div>
    </div>
    <div class="grid-cols-3">
      <div class="card">
        <div class="stat-value">${stats.average_mood?.toFixed(1) || '-'}</div>
        <div class="stat-label">Average Mood</div>
      </div>
      <div class="card">
        <div class="stat-value">${stats.streak || 0}</div>
        <div class="stat-label">Day Streak</div>
      </div>
      <div class="card">
        <div class="stat-value">${stats.current_mood ? moodEmoji(stats.current_mood) : '-'}</div>
        <div class="stat-label">Current Mood</div>
      </div>
    </div>
    <div class="mt-6">
      <h3 class="font-semibold mb-3">Mood Distribution</h3>
      ${['Sad', 'Melancholic', 'Neutral', 'Good', 'Happy'].map((label, i) => {
        const level = i + 1;
        const count = stats.mood_distribution?.find(m => m.level === level)?.count || 0;
        const total = stats.mood_distribution?.reduce((s, m) => s + m.count, 0) || 1;
        const pct = (count / total * 100).toFixed(0);
        return `
          <div class="flex items-center gap-3 mb-2">
            <span class="w-24 text-sm">${moodEmoji(level)} ${label}</span>
            <div class="flex-1 bg-stone-200 rounded-full h-3">
              <div class="h-3 rounded-full" style="width: ${pct}%; background: ${moodColor(level)}"></div>
            </div>
            <span class="text-sm text-stone-400 w-28 text-right">${pct}%</span>
          </div>
        `;
      }).join('')}
    </div>
  `;

  document.querySelectorAll('.mood-selector .mood-btn').forEach(btn => {
    btn.addEventListener('click', async () => {
      const level = parseInt(btn.dataset.mood);
      await API.post('/api/mood', { date: today, mood_level: level, note: '' });
      renderMoodTracker(container);
    });
  });
}

async function renderMilestones(container) {
  const milestones = await API.get('/api/milestones');

  container.innerHTML = `
    <h2 class="text-xl font-bold mb-4">Milestones</h2>
    <div class="card mb-4">
      <h3 class="font-semibold mb-3">Create Milestone</h3>
      <div class="grid grid-cols-2 gap-3">
        <input type="text" id="milestone-title" class="input-field" placeholder="Title (e.g., Birthday)">
        <input type="date" id="milestone-date" class="input-field">
      </div>
      <div class="mt-3">
        <label class="block text-sm mb-1">Mood</label>
        <div class="mood-selector">${moodButtons(null)}</div>
      </div>
      <div class="flex items-center gap-3 mt-3">
        <label class="flex items-center gap-2">
          <input type="checkbox" id="milestone-reminder">
          <span class="text-sm">Set Reminder</span>
        </label>
        <input type="date" id="reminder-date" class="input-field text-sm flex-1" disabled>
        <select id="milestone-recurrence" class="input-field text-sm">
          <option value="">No recurrence</option>
          <option value="yearly">Yearly</option>
          <option value="monthly">Monthly</option>
        </select>
      </div>
      <button onclick="createMilestone()" class="btn btn-primary mt-3">Add Milestone</button>
    </div>
    <div class="entry-list">
      ${milestones.length === 0 ? '<p class="text-stone-400 text-center py-8 italic">No milestones yet.</p>' : ''}
      ${milestones.map(m => `
        <div class="entry-card">
          <div class="flex justify-between items-start">
            <div>
              <div class="flex items-center gap-2">
                <span class="text-amber-500">★</span>
                <h3 class="font-semibold">${escapeHtml(m.title)}</h3>
              </div>
              <div class="text-sm text-stone-400 mt-1">${m.date}</div>
              ${m.mood_level ? `<span class="text-lg">${moodEmoji(m.mood_level)}</span>` : ''}
              ${m.recurrence ? `<span class="text-xs text-emerald-600">${m.recurrence}</span>` : ''}
            </div>
            <button onclick="deleteMilestone('${m.id}')" class="btn btn-danger text-xs">Delete</button>
          </div>
        </div>
      `).join('')}
    </div>
  `;

  document.getElementById('milestone-reminder')?.addEventListener('change', function() {
    document.getElementById('reminder-date').disabled = !this.checked;
  });
}

async function renderStats(container) {
  const stats = await API.get('/api/moods/stats');
  container.innerHTML = `
    <h2 class="text-xl font-bold mb-4">Statistics</h2>
    <div class="grid-cols-3 mb-6">
      <div class="card">
        <div class="stat-value">${stats.average_mood?.toFixed(1) || '-'}</div>
        <div class="stat-label">Average Mood</div>
      </div>
      <div class="card">
        <div class="stat-value">${stats.streak || 0}</div>
        <div class="stat-label">Day Streak</div>
      </div>
      <div class="card">
        <div class="stat-value">${stats.mood_distribution?.reduce((s, m) => s + m.count, 0) || 0}</div>
        <div class="stat-label">Total Moods Tracked</div>
      </div>
    </div>
    <div class="card">
      <h3 class="font-semibold mb-3">Export Data</h3>
      <button onclick="exportData()" class="btn btn-primary">Download Encrypted Backup</button>
    </div>
  `;
}

function renderSearch(container) {
  container.innerHTML = `
    <h2 class="text-xl font-bold mb-4">Search Entries</h2>
    <div class="mb-4">
      <input type="text" id="search-input" class="input-field" placeholder="Search across all entries..." value="${STATE.searchQuery}" onkeyup="if(event.key==='Enter') doSearch()">
    </div>
    <button onclick="doSearch()" class="btn btn-primary mb-4">Search</button>
    <div id="search-results" class="entry-list"></div>
  `;
  if (STATE.searchQuery) doSearch();
}

function renderSettings(container) {
  container.innerHTML = `
    <h2 class="text-xl font-bold mb-4">Settings</h2>
    <div class="card mb-4">
      <h3 class="font-semibold mb-3">Theme</h3>
      <div class="flex gap-3">
        <button class="btn ${STATE.theme === 'light' ? 'btn-primary' : 'btn-secondary'}" onclick="changeTheme('light')">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="5"/><line x1="12" y1="1" x2="12" y2="3"/><line x1="12" y1="21" x2="12" y2="23"/><line x1="4.22" y1="4.22" x2="5.64" y2="5.64"/><line x1="18.36" y1="18.36" x2="19.78" y2="19.78"/><line x1="1" y1="12" x2="3" y2="12"/><line x1="21" y1="12" x2="23" y2="12"/><line x1="4.22" y1="19.78" x2="5.64" y2="18.36"/><line x1="18.36" y1="5.64" x2="19.78" y2="4.22"/></svg>
          Light
        </button>
        <button class="btn ${STATE.theme === 'dark' ? 'btn-primary' : 'btn-secondary'}" onclick="changeTheme('dark')">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12.79A9 9 0 1111.21 3 7 7 0 0021 12.79z"/></svg>
          Dark
        </button>
      </div>
    </div>
    <div class="card mb-4">
      <h3 class="font-semibold mb-2">Export Backup</h3>
      <p class="text-sm" style="color:#a8a29e">Download all your diary entries, moods, and milestones as a JSON file.</p>
      <button onclick="exportData()" class="btn btn-primary mt-2">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 01-2 2H5a2 2 0 01-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/></svg>
        Download Backup
      </button>
    </div>
    <div class="card" style="border-color: #fecaca;">
      <h3 class="font-semibold mb-2" style="color:#f43f5e">Danger Zone</h3>
      <p class="text-sm mb-2" style="color:#a8a29e">Lock the diary (requires password to unlock) or shut down the server.</p>
      <div class="flex gap-2">
        <button onclick="handleLogout()" class="btn btn-secondary">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 21H5a2 2 0 01-2-2V5a2 2 0 012-2h4"/><polyline points="16 17 21 12 16 7"/><line x1="21" y1="12" x2="9" y2="12"/></svg>
          Lock Diary
        </button>
        <button onclick="handleShutdown()" class="btn btn-danger">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2v12m0 0l-3-3m3 3l3-3"/><path d="M5 15v3a2 2 0 002 2h10a2 2 0 002-2v-3"/></svg>
          Shutdown Server
        </button>
      </div>
    </div>
  `;
}

function moodButtons(selected) {
  const moods = [
    { level: 1, emoji: '😢', label: 'Sad', cls: 'mood-sad' },
    { level: 2, emoji: '😔', label: 'Melancholic', cls: 'mood-melancholic' },
    { level: 3, emoji: '😐', label: 'Neutral', cls: 'mood-neutral' },
    { level: 4, emoji: '😊', label: 'Good', cls: 'mood-good' },
    { level: 5, emoji: '😄', label: 'Happy', cls: 'mood-happy' },
  ];
  return moods.map(m => `
    <button class="mood-btn ${m.cls} ${selected === m.level ? 'selected' : ''}" data-mood="${m.level}" title="${m.label}">${m.emoji}</button>
  `).join('');
}

function setView(view, data) {
  STATE.currentView = view;
  if (data) STATE.currentEntry = data;
  render();
}

function attachEventListeners() {
  document.querySelectorAll('.mood-selector .mood-btn').forEach(btn => {
    btn.addEventListener('click', async function() {
      document.querySelectorAll('.mood-btn').forEach(b => b.classList.remove('selected'));
      this.classList.add('selected');
    });
  });
}

function handleSearch(e) {
  STATE.searchQuery = e.target.value;
  STATE.currentPage = 1;
  setView('entries');
}

function goToPage(page) {
  STATE.currentPage = page;
  setView('entries');
}

async function viewEntry(id) {
  const entry = await API.get(`/api/entries/${id}`);
  STATE.currentEntry = entry;
  STATE.currentView = 'view-entry';
  render();
}

function editEntry(id) {
  STATE.currentView = 'edit-entry';
  render();
}

async function deleteEntry(id) {
  if (!confirm('Delete this entry permanently?')) return;
  await API.del(`/api/entries/${id}`);
  setView('entries');
}

async function saveEntry(id) {
  const title = document.getElementById('entry-title')?.value || '';
  const content = document.getElementById('editor')?.value || '';
  const selectedMoodBtn = document.querySelector('.mood-selector .mood-btn.selected');
  const moodLevel = selectedMoodBtn ? parseInt(selectedMoodBtn.dataset.mood) : null;
  const isMilestone = document.getElementById('entry-milestone')?.checked || false;
  const milestoneLabel = document.getElementById('milestone-label')?.value || null;

  if (!title.trim()) { alert('Please enter a title'); return; }
  if (!content.trim()) { alert('Please write some content'); return; }

  if (id) {
    await API.put(`/api/entries/${id}`, { title, content, mood_level: moodLevel, is_milestone: isMilestone, milestone_label: milestoneLabel });
  } else {
    await API.post('/api/entries', { title, content, mood_level: moodLevel, is_milestone: isMilestone, milestone_label: milestoneLabel });
  }
  setView('entries');
}

function updatePreview(content) {
  STATE.editorContent = content;
  const preview = document.getElementById('preview') || document.getElementById('view-preview');
  if (preview) {
    renderMarkdownTo(preview, content);
  }
}

function insertMarkdown(before, after) {
  const editor = document.getElementById('editor');
  if (!editor) return;
  const start = editor.selectionStart;
  const end = editor.selectionEnd;
  const text = editor.value;
  const selection = text.substring(start, end);
  const newText = text.substring(0, start) + before + selection + after + text.substring(end);
  editor.value = newText;
  editor.focus();
  editor.selectionStart = start + before.length;
  editor.selectionEnd = start + before.length + selection.length;
  updatePreview(editor.value);
}

function insertCodeBlock() {
  insertMarkdown('```\n', '\n```');
}

function insertTable() {
  insertMarkdown('\n| Header | Header |\n|--------|--------|\n| Cell | Cell |\n', '');
}

function togglePreview() {
  STATE.previewEnabled = !STATE.previewEnabled;
  if (STATE.currentView === 'new-entry' || STATE.currentView === 'edit-entry') {
    render();
  }
}

function toggleFullscreen() {
  STATE.editorFullscreen = !STATE.editorFullscreen;
  if (STATE.currentView === 'new-entry' || STATE.currentView === 'edit-entry') {
    render();
    const editor = document.getElementById('editor');
    if (editor) updatePreview(editor.value);
  }
}

async function handleFileUpload(e) {
  const files = e.target.files;
  if (!files.length) return;
  for (const file of files) {
    const result = await API.upload('/api/files/upload', file);
    const editor = document.getElementById('editor');
    if (editor && result.length) {
      const fileRef = result[0];
      const isImage = fileRef.mime_type.startsWith('image/');
      const isVideo = fileRef.mime_type.startsWith('video/');
      const isAudio = fileRef.mime_type.startsWith('audio/');
      let md = '';
      if (isImage) md = `![${fileRef.original_name}](/files/${fileRef.id})`;
      else if (isVideo) md = `<video controls><source src="/files/${fileRef.id}" type="${fileRef.mime_type}"></video>`;
      else if (isAudio) md = `<audio controls><source src="/files/${fileRef.id}" type="${fileRef.mime_type}"></audio>`;
      else md = `[${fileRef.original_name}](/files/${fileRef.id})`;
      editor.value += (editor.value ? '\n' : '') + md;
      updatePreview(editor.value);
    }
  }
}

async function renderFileManager(container) {
  const files = await API.get('/api/files');

  const nameCount = {};
  files.forEach(f => {
    nameCount[f.original_name] = (nameCount[f.original_name] || 0) + 1;
  });

  container.innerHTML = `
    <div class="flex justify-between items-center mb-4">
      <h2 class="text-xl font-bold">File Manager</h2>
      <button onclick="toggleUploadPanel()" class="btn btn-primary flex items-center gap-2">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>
        Upload
      </button>
    </div>
    <div class="files-list">
      <div class="files-list-header">
        <span class="fl-name">Name</span>
        <span class="fl-size">Size</span>
        <span class="fl-date">Date</span>
        <span class="fl-actions"></span>
      </div>
      ${files.length === 0 ? '<div class="files-list-empty">No files uploaded yet.</div>' : ''}
      ${files.map(f => {
        const isImage = f.mime_type.startsWith('image/');
        const isVideo = f.mime_type.startsWith('video/');
        const isAudio = f.mime_type.startsWith('audio/');
        const displayName = nameCount[f.original_name] > 1
          ? `${escapeHtml(f.original_name)} (${formatDate(f.created_at)})`
          : escapeHtml(f.original_name);
        const fileId = f.id;
        const isViewable = isImage || isVideo;
        return `
          <div class="files-list-row">
            <span class="fl-name">
              <span class="fl-icon">${isImage ? '🖼' : isVideo ? '🎬' : isAudio ? '🎵' : '📄'}</span>
              ${isViewable ? `<a href="#" onclick="event.preventDefault(); showViewer('${isVideo ? 'video' : 'image'}', '/files/${fileId}')" title="${escapeHtml(f.original_name)}">${displayName}</a>` : `<span title="${escapeHtml(f.original_name)}">${displayName}</span>`}
            </span>
            <span class="fl-size">${formatFileSize(f.size)}</span>
            <span class="fl-date">${formatDate(f.created_at)}</span>
            <span class="fl-actions">
              <span class="file-menu-wrap">
                <button onclick="event.stopPropagation(); toggleFileMenu(this)" class="file-menu-btn" title="Actions">⋯</button>
                <div class="file-menu hidden">
                  ${isViewable ? `<button onclick="event.stopPropagation(); closeFileMenu(this); showViewer('${isVideo ? 'video' : 'image'}', '/files/${fileId}')">🖼 View</button>` : ''}
                  <button onclick="event.stopPropagation(); closeFileMenu(this); copyFileLink('${fileId}')">🔗 Copy Link</button>
                  <a href="/files/${fileId}" target="_blank" onclick="event.stopPropagation(); closeFileMenu(this)">⬇ Download</a>
                  <button onclick="event.stopPropagation(); closeFileMenu(this); deleteFile('${fileId}')">✕ Delete</button>
                </div>
              </span>
            </span>
          </div>
        `;
      }).join('')}
    </div>
  `;
}

function toggleFileMenu(btn) {
  const menu = btn.nextElementSibling;
  const isOpen = !menu.classList.contains('hidden');
  closeAllFileMenus();
  if (isOpen) return;
  const rect = btn.getBoundingClientRect();
  menu.style.left = Math.min(rect.right - 150, window.innerWidth - 160) + 'px';
  menu.style.top = rect.bottom + 4 + 'px';
  menu.classList.remove('hidden');
  btn.classList.add('active');
}

function closeFileMenu(el) {
  const menu = el.closest('.file-menu');
  if (menu) menu.classList.add('hidden');
  const btn = menu?.previousElementSibling;
  if (btn) btn.classList.remove('active');
}

function closeAllFileMenus() {
  document.querySelectorAll('.file-menu:not(.hidden)').forEach(m => m.classList.add('hidden'));
  document.querySelectorAll('.file-menu-btn.active').forEach(b => b.classList.remove('active'));
}

document.addEventListener('click', (e) => {
  if (!e.target.closest('.file-menu-wrap')) closeAllFileMenus();
});

async function deleteFile(id) {
  if (!confirm('Delete this file permanently?')) return;
  await API.del(`/api/files/${id}`);
  if (STATE.currentView === 'files') render();
}

/* ====== UPLOAD PANEL ====== */

function toggleUploadPanel() {
  const panel = document.getElementById('upload-panel');
  uploadState.panelOpen = !uploadState.panelOpen;
  panel.classList.toggle('hidden', !uploadState.panelOpen);
  if (!uploadState.panelOpen) return;
  renderUploadPanel();
}

function closeUploadPanel() {
  uploadState.panelOpen = false;
  document.getElementById('upload-panel').classList.add('hidden');
}

function addFilesToUpload(e) {
  const files = e.target.files;
  if (!files.length) return;
  e.target.value = '';
  for (const file of files) {
    uploadState.items.push({
      id: null,
      file,
      status: 'pending',
      result: null,
    });
  }
  renderUploadPanel();
  processUploadQueue();
}

function renderUploadPanel() {
  const list = document.getElementById('upload-panel-list');
  if (!list) return;

  if (uploadState.items.length === 0) {
    list.innerHTML = '<div class="upload-empty">No files selected. Click "Add Files" to choose.</div>';
    return;
  }

  list.innerHTML = uploadState.items.map((item, idx) => {
    const statusIcon = item.status === 'pending' ? '⏳'
      : item.status === 'uploading' ? '🔄'
      : item.status === 'success' ? '✅'
      : '❌';
    const link = item.result && item.result.id ? `/files/${item.result.id}` : null;
    return `
      <div class="upload-item ${item.status}" data-idx="${idx}">
        <div class="upload-item-info">
          <span class="upload-item-icon">${statusIcon}</span>
          <span class="upload-item-name">${escapeHtml(item.file.name)}</span>
          <span class="upload-item-size">${formatFileSize(item.file.size)}</span>
        </div>
        <div class="upload-item-actions">
          ${link ? `<button onclick="copyLink('${link}')" class="btn btn-xs btn-ghost upload-copy-btn" title="Copy link">🔗 Copy</button>` : ''}
        </div>
      </div>
    `;
  }).join('');
}

async function processUploadQueue() {
  if (uploadState.processing) return;
  uploadState.processing = true;

  for (let i = 0; i < uploadState.items.length; i++) {
    const item = uploadState.items[i];
    if (item.status !== 'pending') continue;

    item.status = 'uploading';
    renderUploadPanel();

    try {
      const results = await API.upload('/api/files/upload', item.file);
      const result = Array.isArray(results) && results.length > 0 ? results[0] : results;
      item.status = 'success';
      item.result = result;
    } catch (err) {
      item.status = 'failed';
      item.result = null;
    }
    renderUploadPanel();
  }

  uploadState.processing = false;
  if (STATE.currentView === 'files') render();
}

function copyLink(link) {
  navigator.clipboard.writeText(link).then(() => {
    const toast = document.createElement('div');
    toast.className = 'copy-toast';
    toast.textContent = 'Link copied!';
    document.body.appendChild(toast);
    setTimeout(() => toast.remove(), 2000);
  }).catch(() => {
    const ta = document.createElement('textarea');
    ta.value = link;
    document.body.appendChild(ta);
    ta.select();
    document.execCommand('copy');
    document.body.removeChild(ta);
  });
}

function copyFileLink(id) {
  copyLink(`/files/${id}`);
}

function formatFileSize(bytes) {
  if (bytes < 1024) return bytes + ' B';
  if (bytes < 1048576) return (bytes / 1024).toFixed(1) + ' KB';
  return (bytes / 1048576).toFixed(1) + ' MB';
}

function changeMonth(delta) {
  STATE.calendarDate.setMonth(STATE.calendarDate.getMonth() + delta);
  render();
}

function goToToday() {
  STATE.calendarDate = new Date();
  render();
}

function openDay(dateStr) {
  const entry = prompt(`Create entry for ${dateStr}? Enter title (or cancel):`);
  if (entry !== null) {
    STATE.currentView = 'new-entry';
    STATE.pendingDate = dateStr;
    render();
    setTimeout(() => {
      const titleInput = document.getElementById('entry-title');
      if (titleInput) titleInput.value = entry;
    }, 100);
  }
}

async function createMilestone() {
  const title = document.getElementById('milestone-title')?.value;
  const date = document.getElementById('milestone-date')?.value;
  if (!title || !date) { alert('Please enter a title and date'); return; }
  const selectedMoodBtn = document.querySelector('#view-content .mood-selector .mood-btn.selected');
  const moodLevel = selectedMoodBtn ? parseInt(selectedMoodBtn.dataset.mood) : null;
  const reminderEnabled = document.getElementById('milestone-reminder')?.checked || false;
  const reminderDate = reminderEnabled ? document.getElementById('reminder-date')?.value : null;
  const recurrence = document.getElementById('milestone-recurrence')?.value || null;

  await API.post('/api/milestones', { title, date, mood_level: moodLevel, reminder_enabled: reminderEnabled, reminder_date: reminderDate, recurrence });
  render();
}

async function deleteMilestone(id) {
  if (!confirm('Delete this milestone?')) return;
  await API.del(`/api/milestones/${id}`);
  render();
}

async function doSearch() {
  const query = document.getElementById('search-input')?.value || '';
  STATE.searchQuery = query;
  STATE.currentPage = 1;
  setView('entries');
}

function changeTheme(theme) {
  STATE.theme = theme;
  document.documentElement.classList.toggle('dark', theme === 'dark');
  const hljsTheme = document.getElementById('hljs-theme');
  if (hljsTheme) {
    hljsTheme.href = theme === 'dark'
      ? 'https://cdnjs.cloudflare.com/ajax/libs/highlight.js/11.11.1/styles/github-dark.min.css'
      : 'https://cdnjs.cloudflare.com/ajax/libs/highlight.js/11.11.1/styles/github.min.css';
  }
}

async function exportData() {
  const data = await API.get('/api/export');
  const blob = new Blob([JSON.stringify(data, null, 2)], { type: 'application/json' });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = `freate-diary-backup-${new Date().toISOString().split('T')[0]}.json`;
  a.click();
  URL.revokeObjectURL(url);
}

async function handleSetup(e) {
  e.preventDefault();
  const password = document.getElementById('password').value;
  const confirm = document.getElementById('confirm-password').value;
  const errorDiv = document.getElementById('setup-error');

  if (password !== confirm) {
    errorDiv.textContent = 'Passwords do not match';
    errorDiv.classList.remove('hidden');
    return;
  }
  if (password.length < 8) {
    errorDiv.textContent = 'Password must be at least 8 characters';
    errorDiv.classList.remove('hidden');
    return;
  }

  errorDiv.classList.add('hidden');
  try {
    const result = await API.post('/api/setup', { password });
    if (result.token) {
      STATE.token = result.token;
      STATE.authenticated = true;
      STATE.initialized = true;
      localStorage.setItem('freate_auth_token', result.token);
      render();
    } else {
      errorDiv.textContent = result.error || 'Setup failed';
      errorDiv.classList.remove('hidden');
    }
  } catch (err) {
    errorDiv.textContent = 'Connection error';
    errorDiv.classList.remove('hidden');
  }
}

async function handleLogin(e) {
  e.preventDefault();
  const password = document.getElementById('password').value;
  const errorDiv = document.getElementById('login-error');

  errorDiv.classList.add('hidden');
  try {
    const result = await API.post('/api/login', { password });
    if (result.token) {
      STATE.token = result.token;
      STATE.authenticated = true;
      localStorage.setItem('freate_auth_token', result.token);
      render();
    } else {
      errorDiv.textContent = result.error || 'Invalid password';
      errorDiv.classList.remove('hidden');
    }
  } catch (err) {
    errorDiv.textContent = 'Connection error';
    errorDiv.classList.remove('hidden');
  }
}

async function handleLogout() {
  await API.post('/api/logout');
  STATE.token = null;
  STATE.authenticated = false;
  localStorage.removeItem('freate_auth_token');
  render();
}

async function handleShutdown() {
  if (!confirm('Shut down the Freate Diary server? All unsaved data will be lost.')) return;
  try {
    await API.post('/api/shutdown');
  } catch (e) {}
  showShutdownScreen();
}

function showShutdownScreen() {
  const app = document.getElementById('app');
  app.innerHTML = `
    <div class="shutdown-overlay">
      <div class="shutdown-card">
        <div class="shutdown-icon">
          <svg width="64" height="64" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
            <path d="M12 2v12m0 0l-3-3m3 3l3-3"/>
            <path d="M5 15v3a2 2 0 002 2h10a2 2 0 002-2v-3"/>
          </svg>
        </div>
        <h1 class="text-2xl font-bold mt-4 font-serif">Server Shut Down</h1>
        <p class="text-stone-500 mt-2">The diary server has been safely shut down.</p>
        <p class="text-sm text-stone-400 mt-1">You may close this browser tab.</p>
      </div>
    </div>
  `;
}

/* ====== FONT LOADING ====== */
const loadedFonts = {};

function loadFontFromUrl(fontName, fontUrl) {
  if (loadedFonts[fontName]) return;

  if (fontUrl.includes('fonts.googleapis.com/css')) {
    const link = document.createElement('link');
    link.rel = 'stylesheet';
    link.href = fontUrl;
    document.head.appendChild(link);
    loadedFonts[fontName] = true;
    return;
  }

  let format = 'woff2';
  if (fontUrl.endsWith('.woff')) format = 'woff';
  else if (fontUrl.endsWith('.ttf')) format = 'truetype';
  else if (fontUrl.endsWith('.otf')) format = 'opentype';

  const style = document.createElement('style');
  style.textContent = `@font-face {
    font-family: "${fontName}";
    src: url("${fontUrl}") format("${format}");
    font-display: swap;
  }`;
  document.head.appendChild(style);
  loadedFonts[fontName] = true;
}

function detectAndLoadFonts(text) {
  const regex = /%%font:([^:]+):([^%]+)%%/g;
  let match;
  while ((match = regex.exec(text)) !== null) {
    loadFontFromUrl(match[1].trim(), match[2].trim());
  }
  return text.replace(regex, '');
}

function renderMarkdown(text) {
  if (!text) return '';
  try {
    const noFonts = detectAndLoadFonts(text);
    const html = marked.parse(noFonts, { breaks: true, gfm: true });
    if (window.MathJax && window.MathJax.typesetPromise) {
      const temp = document.createElement('div');
      temp.innerHTML = html;
      return html;
    }
    return html;
  } catch (e) {
    return `<pre>${escapeHtml(text)}</pre>`;
  }
}

function renderMarkdownTo(container, text) {
  if (!text) { container.innerHTML = ''; return; }
  try {
    const noFonts = detectAndLoadFonts(text);
    const html = buildSizedHtml(noFonts);
    container.innerHTML = html;
    container.style.removeProperty('font-size');
    applyHighlighting();
    attachViewerHandlers(container);
  } catch (e) {
    container.innerHTML = `<pre>${escapeHtml(text)}</pre>`;
  }
}

function buildSizedHtml(text) {
  const parts = text.split(/(%%(?:size|align):[^%]+%%)/g);
  if (parts.length === 1) return marked.parse(text, { breaks: true, gfm: true });

  let html = '';
  let currentSize = '';
  let currentAlign = '';
  for (const part of parts) {
    const match = part.match(/^%%(size|align):([^%]+)%%$/);
    if (match) {
      if (match[1] === 'size') {
        currentSize = match[2].trim();
      } else if (match[1] === 'align') {
        currentAlign = match[2].trim();
      }
    } else if (part.trim()) {
      const segmentHtml = marked.parse(part, { breaks: true, gfm: true });
      const styles = [];
      if (currentSize) styles.push(`font-size:${currentSize}`);
      if (currentAlign) styles.push(`text-align:${currentAlign}`);
      if (styles.length) {
        html += `<div style="${styles.join('; ')}">${segmentHtml}</div>`;
      } else {
        html += segmentHtml;
      }
    }
  }
  return html;
}

function applyHighlighting() {
  document.querySelectorAll('pre code').forEach(block => {
    if (window.hljs) hljs.highlightElement(block);
  });
  if (window.MathJax && window.MathJax.typesetPromise) {
    window.MathJax.typesetPromise();
  }
}

function moodColor(level) {
  const colors = { 1: '#6b7280', 2: '#6366f1', 3: '#eab308', 4: '#22c55e', 5: '#ec4899' };
  return colors[level] || '#6b7280';
}

function moodEmoji(level) {
  return ['😢', '😔', '😐', '😊', '😄'][level - 1] || '😐';
}

function moodLabel(level) {
  return ['Sad', 'Melancholic', 'Neutral', 'Good', 'Happy'][level - 1] || '';
}

function formatDate(dateStr) {
  if (!dateStr) return '';
  const d = new Date(dateStr);
  return d.toLocaleDateString('en-US', { year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
}

function stripHtml(html) {
  const div = document.createElement('div');
  div.innerHTML = html;
  return div.textContent || div.innerText || '';
}

function escapeHtml(str) {
  if (!str) return '';
  return str.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

/* ====== FILE VIEWER (image/video) ====== */
let currentViewerInstance = null;

function showViewer(type, src) {
  closeViewer();

  if (type !== 'video') {
    const img = document.createElement('img');
    img.src = src;
    img.alt = '';
    img.style.display = 'none';
    document.body.appendChild(img);

    const viewer = new Viewer(img, {
      inline: false,
      title: false,
      navbar: false,
      button: true,
      toolbar: {
        zoomIn: 1,
        zoomOut: 1,
        oneToOne: 1,
        reset: 1,
        rotateLeft: 1,
        rotateRight: 1,
      },
      hidden() {
        currentViewerInstance = null;
        if (img.parentNode) img.parentNode.removeChild(img);
      }
    });
    currentViewerInstance = viewer;
    viewer.show();
    return;
  }

  const overlay = document.createElement('div');
  overlay.className = 'viewer-overlay';

  const closeBtn = document.createElement('button');
  closeBtn.className = 'viewer-close';
  closeBtn.textContent = '✕';
  closeBtn.onclick = closeViewer;
  overlay.appendChild(closeBtn);

  const content = document.createElement('div');
  content.className = 'viewer-content';

  const video = document.createElement('video');
  video.src = src;
  video.controls = true;
  video.autoplay = true;
  content.appendChild(video);

  overlay.appendChild(content);

  overlay.addEventListener('click', (e) => {
    if (e.target === overlay) closeViewer();
  });

  document.addEventListener('keydown', onViewerKeydown);
  document.body.appendChild(overlay);
}

function closeViewer() {
  if (currentViewerInstance) {
    const viewer = currentViewerInstance;
    currentViewerInstance = null;
    viewer.hide();
    return;
  }
  const overlay = document.querySelector('.viewer-overlay');
  if (overlay) {
    const video = overlay.querySelector('video');
    if (video) video.pause();
    overlay.remove();
  }
  document.removeEventListener('keydown', onViewerKeydown);
}

function onViewerKeydown(e) {
  if (e.key === 'Escape') closeViewer();
}

function attachViewerHandlers(container) {
  container.querySelectorAll('.preview-pane img, .preview-pane video').forEach(el => {
    if (el.closest('.viewer-overlay')) return;
    el.addEventListener('click', () => {
      const src = el.src || el.querySelector('source')?.src || '';
      if (el.tagName === 'VIDEO') {
        showViewer('video', el.querySelector('source')?.src || el.src);
      } else {
        showViewer('image', src);
      }
    });
  });
}

document.addEventListener('DOMContentLoaded', init);
