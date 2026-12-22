const navItems = document.querySelectorAll('.nav-item');
const tabs = document.querySelectorAll('.tab');
const pageTitle = document.getElementById('page-title');

let currentLang = 'pt';
let isAdmin = false;
let isInstalling = false;
let powerPlanMode = 'balanced';
let visualFxMode = 'default';
let guideStep = 1;
const GUIDE_TOTAL_STEPS = 4;

function t(key, vars = {}) {
  let str =
    (window.I18N[currentLang] && window.I18N[currentLang][key]) ||
    (window.I18N.pt && window.I18N.pt[key]) ||
    key;
  Object.keys(vars).forEach((k) => {
    str = str.replaceAll(`{${k}}`, String(vars[k] ?? ''));
  });
  return str;
}

function resolveI18nText(key, vars = {}, fallback = '') {
  if (!key) return fallback;
  if (key === 'logErrNested' && vars && vars.innerKey) {
    const inner = resolveI18nText(vars.innerKey, vars.innerVars || {}, fallback);
    return t('logErrMsg', { msg: inner });
  }
  if (key === 'logStoreAppStatus' && vars && vars.statusKey) {
    return `${vars.app}: ${t(vars.statusKey)}`;
  }
  if (key === 'logInstallPkgHeader') {
    return `${t('installing')}: ${vars.pkg}`;
  }
  if (key === 'logRunTaskHeader') {
    return `${t('run')}: ${vars.task}`;
  }
  if (
    (window.I18N[currentLang] && window.I18N[currentLang][key]) ||
    (window.I18N.pt && window.I18N.pt[key])
  ) {
    return t(key, vars);
  }
  return fallback || key;
}

function refreshAllLogsLanguage() {
  ['runtimes-log', 'maintenance-log', 'backup-log'].forEach((logId) => {
    const log = document.getElementById(logId);
    if (!log) return;
    log.querySelectorAll('.line').forEach((line) => {
      if (line.dataset.spinner === 'true') {
        const txt = line.querySelector('.spinner-text');
        if (txt) {
          txt.textContent = line.classList.contains('stuck')
            ? t('spinnerStuck')
            : t('spinnerProcessing');
        }
        return;
      }
      if (line.dataset.notice === 'true') {
        line.textContent = t('installNotice');
        return;
      }
      const key = line.dataset.i18nLogKey;
      if (key) {
        let vars = {};
        try { vars = JSON.parse(line.dataset.i18nLogVars || '{}'); } catch (_) {}
        const prefix = line.dataset.i18nPrefix || '';
        const fallback = line.dataset.i18nFallback || line.textContent;
        line.textContent = `${prefix}${resolveI18nText(key, vars, fallback)}`;
      }
    });
  });
}

function applyLang(lang) {
  currentLang = lang;
  document.querySelectorAll('.lang-btn').forEach((b) => b.classList.toggle('active', b.dataset.lang === lang));

  document.querySelectorAll('[data-i18n]').forEach((el) => {
    el.textContent = t(el.dataset.i18n);
  });

  document.querySelectorAll('[data-i18n-ph]').forEach((el) => {
    el.placeholder = t(el.dataset.i18nPh);
  });

  updatePageTitle();
  sortAllLists();
  refreshLogPlaceholders();
  refreshAllLogsLanguage();
  refreshAdminBadge();
  refreshOptimizeButtons();

  const modal = document.getElementById('tutorial-modal');
  if (modal && !modal.classList.contains('hidden')) {
    const currentTutorial = modal.dataset.tutorial;
    if (currentTutorial) renderTutorialContent(currentTutorial);
  }

  const guideModal = document.getElementById('guide-modal');
  if (guideModal && !guideModal.classList.contains('hidden')) {
    renderGuideStep();
  }
}

function updatePageTitle() {
  const active = document.querySelector('.nav-item.active');
  if (!active) return;
  pageTitle.textContent = t(active.dataset.tab);
}

function switchTab(name) {
  navItems.forEach((b) => b.classList.toggle('active', b.dataset.tab === name));
  tabs.forEach((t2) => t2.classList.toggle('active', t2.id === `tab-${name}`));
  updatePageTitle();
}

navItems.forEach((btn) => {
  btn.addEventListener('click', () => switchTab(btn.dataset.tab));
});

document.querySelectorAll('.card[data-goto]').forEach((c) => {
  c.addEventListener('click', () => switchTab(c.dataset.goto));
});

document.querySelectorAll('.lang-btn').forEach((b) => {
  b.addEventListener('click', () => applyLang(b.dataset.lang));
});

const progressLines = new Map();

const logPlaceholders = {
  'runtimes-log': 'logPlaceholderRuntimes',
  'maintenance-log': 'logPlaceholderMaintenance',
  'backup-log': 'logPlaceholderBackup'
};

function refreshLogPlaceholders() {
  Object.keys(logPlaceholders).forEach((logId) => {
    const log = document.getElementById(logId);
    if (!log) return;
    if (!log.querySelector('.line')) {
      log.innerHTML = '';
      const ph = document.createElement('div');
      ph.className = 'placeholder';
      ph.dataset.placeholder = 'true';
      ph.textContent = t(logPlaceholders[logId]);
      log.appendChild(ph);
    }
  });
}

function clearPlaceholder(log) {
  const ph = log.querySelector('[data-placeholder="true"]');
  if (ph) ph.remove();
}

function scrollLogToBottom(containerId) {
  const log = document.getElementById(containerId);
  if (!log) return;
  const tab = log.closest('.tab');
  if (!tab) return;
  requestAnimationFrame(() => {
    tab.scrollTo({ top: tab.scrollHeight, behavior: 'smooth' });
  });
}

function appendLog(containerId, msg, type = 'info', progressId = null, i18nMeta = null) {
  const log = document.getElementById(containerId);
  if (!log) return;

  clearPlaceholder(log);
  stopSpinner(containerId);

  const prefix = i18nMeta?.prefix || '';
  const renderedMsg = i18nMeta?.key
    ? resolveI18nText(i18nMeta.key, i18nMeta.vars || {}, i18nMeta.fallback ?? msg)
    : msg;

  const applyLineMeta = (el, fixedPrefix) => {
    el.textContent = `${fixedPrefix}${renderedMsg}`;
    if (i18nMeta?.key) {
      el.dataset.i18nLogKey = i18nMeta.key;
      el.dataset.i18nLogVars = JSON.stringify(i18nMeta.vars || {});
      el.dataset.i18nPrefix = fixedPrefix;
      el.dataset.i18nFallback = i18nMeta.fallback ?? msg;
    } else {
      delete el.dataset.i18nLogKey;
      delete el.dataset.i18nLogVars;
      delete el.dataset.i18nPrefix;
      delete el.dataset.i18nFallback;
    }
  };

  if (progressId && progressLines.has(progressId)) {
    const existing = progressLines.get(progressId);
    const keepPrefix = existing.dataset.i18nPrefix !== undefined ? existing.dataset.i18nPrefix : prefix;
    applyLineMeta(existing, keepPrefix);
    existing.className = `line ${type}`;
    log.scrollTop = log.scrollHeight;
    scrollLogToBottom(containerId);
    return;
  }

  const line = document.createElement('div');
  line.className = `line ${type}`;
  applyLineMeta(line, prefix);
  log.appendChild(line);
  if (progressId) progressLines.set(progressId, line);
  log.scrollTop = log.scrollHeight;
  scrollLogToBottom(containerId);
}

const spinnerTimers = {};
const spinnerElements = {};
const stuckTimers = {};

function startSpinner(containerId) {
  stopSpinner(containerId);
  const log = document.getElementById(containerId);
  if (!log) return;

  spinnerTimers[containerId] = setTimeout(() => {
    const spinner = document.createElement('div');
    spinner.className = 'line spinner-line';
    spinner.dataset.spinner = 'true';
    spinner.innerHTML = '<span class="spinner-dot"></span><span class="spinner-dot"></span><span class="spinner-dot"></span><span class="spinner-text"></span>';
    spinner.querySelector('.spinner-text').textContent = t('spinnerProcessing');
    log.appendChild(spinner);
    log.scrollTop = log.scrollHeight;
    scrollLogToBottom(containerId);
    spinnerElements[containerId] = spinner;

    stuckTimers[containerId] = setTimeout(() => {
      const existing = spinnerElements[containerId];
      if (existing && document.body.contains(existing)) {
        existing.classList.add('stuck');
        existing.querySelector('.spinner-text').textContent = t('spinnerStuck');
      }
    }, 480000);
  }, 800);
}

function stopSpinner(containerId) {
  if (spinnerTimers[containerId]) {
    clearTimeout(spinnerTimers[containerId]);
    delete spinnerTimers[containerId];
  }
  if (stuckTimers[containerId]) {
    clearTimeout(stuckTimers[containerId]);
    delete stuckTimers[containerId];
  }
  const spinner = spinnerElements[containerId];
  if (spinner && spinner.parentElement) {
    spinner.parentElement.removeChild(spinner);
  }
  delete spinnerElements[containerId];
}

function refreshAdminBadge() {
  const badge = document.getElementById('admin-badge');
  if (!badge) return;
  if (isAdmin) {
    badge.textContent = t('adminOk');
    badge.classList.add('ok');
    badge.classList.remove('bad');
  } else {
    badge.textContent = t('adminBad');
    badge.classList.add('bad');
    badge.classList.remove('ok');
  }
}

function getCardByInstall(pkg) {
  return document.querySelector(`[data-install="${pkg}"]`)?.closest('.action-card');
}

function setCardState(pkg, state) {
  const card = getCardByInstall(pkg);
  if (!card) return;
  const installBtn = card.querySelector('[data-install]');
  const progressBar = card.querySelector('.progress-bar');
  const progressFill = card.querySelector('.progress-fill');

  if (state === 'idle') {
    if (installBtn) installBtn.disabled = isInstalling;
    if (progressBar) progressBar.classList.add('hidden');
    if (progressFill) progressFill.style.width = '0%';
  } else if (state === 'downloading') {
    if (installBtn) installBtn.disabled = true;
    if (progressBar) progressBar.classList.remove('hidden');
  } else if (state === 'installing') {
    if (installBtn) installBtn.disabled = true;
    if (progressBar) progressBar.classList.remove('hidden');
  } else if (state === 'done') {
    if (installBtn) installBtn.disabled = isInstalling;
    if (progressBar) progressBar.classList.add('hidden');
  } else if (state === 'error') {
    setCardState(pkg, 'idle');
  }
}

function setGlobalInstallLock(locked) {
  isInstalling = locked;
  document.querySelectorAll('[data-install]').forEach((btn) => {
    btn.disabled = locked;
    btn.style.opacity = locked ? '0.5' : '';
    btn.style.cursor = locked ? 'not-allowed' : '';
  });
  document.querySelectorAll('[data-task]').forEach((btn) => {
    btn.disabled = locked;
    btn.style.opacity = locked ? '0.5' : '';
    btn.style.cursor = locked ? 'not-allowed' : '';
  });
  document.querySelectorAll('[data-clear]').forEach((btn) => {
    btn.disabled = locked;
    btn.style.opacity = locked ? '0.5' : '';
    btn.style.cursor = locked ? 'not-allowed' : '';
  });
  document.querySelectorAll('[data-tutorial]').forEach((btn) => {
    btn.disabled = locked;
    btn.style.opacity = locked ? '0.5' : '';
    btn.style.cursor = locked ? 'not-allowed' : '';
  });
  const pp = document.getElementById('powerplan-btn');
  if (pp) { pp.disabled = locked; pp.style.opacity = locked ? '0.5' : ''; pp.style.cursor = locked ? 'not-allowed' : ''; }
  const vfx = document.getElementById('visualfx-btn');
  if (vfx) { vfx.disabled = locked; vfx.style.opacity = locked ? '0.5' : ''; vfx.style.cursor = locked ? 'not-allowed' : ''; }
  const ct = document.getElementById('cleantemp-btn');
  if (ct) { ct.disabled = locked; ct.style.opacity = locked ? '0.5' : ''; ct.style.cursor = locked ? 'not-allowed' : ''; }
}

const notifiedPackages = new Set();

function notifyOnce(pkg) {
  if (notifiedPackages.has(pkg)) return;
  notifiedPackages.add(pkg);
  const card = getCardByInstall(pkg);
  const displayName = card?.dataset?.name || pkg;
  window.api.notify({
    title: t('notifyInstalledTitle'),
    body: t('notifyInstalledBody', { name: displayName })
  });
}

function appendInstallNotice(containerId, extraText) {
  const log = document.getElementById(containerId);
  if (!log) return;
  const notice = document.createElement('div');
  notice.className = 'line notice';
  notice.dataset.notice = 'true';
  notice.textContent = extraText || t('installNotice');
  log.appendChild(notice);
  log.scrollTop = log.scrollHeight;
  scrollLogToBottom(containerId);
}

document.querySelectorAll('[data-install]').forEach((btn) => {
  btn.addEventListener('click', async () => {
    if (isInstalling) return;
    const pkg = btn.dataset.install;
    notifiedPackages.delete(pkg);
    try {
      setGlobalInstallLock(true);
      setCardState(pkg, 'downloading');
      appendLog('runtimes-log', '', 'info', null, {
        prefix: '\n> ',
        key: 'logInstallPkgHeader',
        vars: { pkg }
      });
      appendInstallNotice('runtimes-log');
      scrollLogToBottom('runtimes-log');
      startSpinner('runtimes-log');
      const res = await window.api.installPackage(pkg);
      stopSpinner('runtimes-log');
      if (res && res.ok) {
        setCardState(pkg, 'done');
        notifyOnce(pkg);
      } else {
        setCardState(pkg, 'error');
      }
    } catch (err) {
      stopSpinner('runtimes-log');
      appendLog('runtimes-log', '', 'error', null, {
        key: 'unexpectedError',
        vars: { msg: err.message }
      });
    } finally {
      setGlobalInstallLock(false);
    }
  });
});

document.querySelectorAll('[data-url]').forEach((btn) => {
  btn.addEventListener('click', () => {
    window.api.openExternal(btn.dataset.url);
  });
});

document.querySelectorAll('[data-task]').forEach((btn) => {
  btn.addEventListener('click', async () => {
    if (isInstalling) return;
    const task = btn.dataset.task;
    const original = btn.textContent;
    try {
      setGlobalInstallLock(true);
      btn.disabled = true;
      btn.textContent = t('running');
      appendLog('maintenance-log', '', 'info', null, {
        prefix: '\n> ',
        key: 'logRunTaskHeader',
        vars: { task }
      });
      scrollLogToBottom('maintenance-log');
      startSpinner('maintenance-log');
      await window.api.runTask(task);
    } catch (err) {
      appendLog('maintenance-log', '', 'error', null, {
        key: 'unexpectedError',
        vars: { msg: err.message }
      });
    } finally {
      stopSpinner('maintenance-log');
      btn.disabled = false;
      btn.textContent = original;
      setGlobalInstallLock(false);
    }
  });
});

document.querySelectorAll('[data-clear]').forEach((btn) => {
  btn.addEventListener('click', () => {
    if (isInstalling) return;
    const logId = btn.dataset.clear;
    const log = document.getElementById(logId);
    log.innerHTML = '';
    progressLines.forEach((value, key) => {
      if (value.parentElement === log) progressLines.delete(key);
    });
    refreshLogPlaceholders();
  });
});

function refreshOptimizeButtons() {
  const pp = document.getElementById('powerplan-btn');
  if (pp) {
    pp.textContent = powerPlanMode === 'high' ? t('powerPlanHighActive') : t('powerPlanDefaultActive');
  }
  const vfx = document.getElementById('visualfx-btn');
  if (vfx) {
    vfx.textContent = visualFxMode === 'performance' ? t('visualFxPerformanceActive') : t('visualFxDefaultActive');
  }
}

async function loadOptimizeState() {
  try {
    const pp = await window.api.getPowerPlan();
    powerPlanMode = pp.plan === 'high' ? 'high' : 'balanced';
  } catch (e) {
    powerPlanMode = 'balanced';
  }
  try {
    const vfx = await window.api.getVisualEffects();
    visualFxMode = vfx.mode === 'performance' ? 'performance' : 'default';
  } catch (e) {
    visualFxMode = 'default';
  }
  refreshOptimizeButtons();
}

document.getElementById('powerplan-btn')?.addEventListener('click', async () => {
  if (isInstalling) return;
  const btn = document.getElementById('powerplan-btn');
  const targetMode = powerPlanMode === 'high' ? 'balanced' : 'high';
  setGlobalInstallLock(true);
  btn.disabled = true;
  appendLog('maintenance-log', '', 'info', null, {
    prefix: '\n> ',
    key: targetMode === 'high' ? 'powerPlanApplyingHigh' : 'powerPlanApplyingBalanced'
  });
  scrollLogToBottom('maintenance-log');
  startSpinner('maintenance-log');
  try {
    const res = await window.api.setPowerPlan(targetMode);
    if (res?.ok) {
      powerPlanMode = targetMode;
      refreshOptimizeButtons();
    }
  } catch (err) {
    appendLog('maintenance-log', '', 'error', null, {
      prefix: '> ',
      key: 'logErrMsg',
      vars: { msg: err?.message || err }
    });
    scrollLogToBottom('maintenance-log');
  } finally {
    stopSpinner('maintenance-log');
    btn.disabled = false;
    setGlobalInstallLock(false);
  }
});

document.getElementById('visualfx-btn')?.addEventListener('click', async () => {
  if (isInstalling) return;
  const btn = document.getElementById('visualfx-btn');
  const targetMode = visualFxMode === 'performance' ? 'default' : 'performance';
  setGlobalInstallLock(true);
  btn.disabled = true;
  appendLog('maintenance-log', '', 'info', null, {
    prefix: '\n> ',
    key: targetMode === 'performance' ? 'visualFxApplyingPerf' : 'visualFxApplyingDefault'
  });
  scrollLogToBottom('maintenance-log');
  startSpinner('maintenance-log');
  try {
    const res = await window.api.setVisualEffects(targetMode);
    if (res?.ok) {
      visualFxMode = targetMode;
      refreshOptimizeButtons();
    }
  } catch (err) {
    appendLog('maintenance-log', '', 'error', null, {
      prefix: '> ',
      key: 'logErrMsg',
      vars: { msg: err?.message || err }
    });
    scrollLogToBottom('maintenance-log');
  } finally {
    stopSpinner('maintenance-log');
    btn.disabled = false;
    setGlobalInstallLock(false);
  }
});

document.getElementById('cleantemp-btn')?.addEventListener('click', async () => {
  if (isInstalling) return;
  const btn = document.getElementById('cleantemp-btn');
  setGlobalInstallLock(true);
  btn.disabled = true;
  const original = btn.textContent;
  btn.textContent = t('running');
  appendLog('maintenance-log', '', 'info', null, {
    prefix: '\n> ',
    key: 'cleanTempStarting'
  });
  scrollLogToBottom('maintenance-log');
  startSpinner('maintenance-log');
  try {
    await window.api.cleanTempFiles();
  } catch (err) {
    appendLog('maintenance-log', '', 'error', null, {
      prefix: '> ',
      key: 'logErrMsg',
      vars: { msg: err?.message || err }
    });
    scrollLogToBottom('maintenance-log');
  } finally {
    stopSpinner('maintenance-log');
    btn.disabled = false;
    btn.textContent = original;
    setGlobalInstallLock(false);
  }
});

function showCopyFeedback(codeEl) {
  const feedback = document.createElement('span');
  feedback.className = 'copy-feedback';
  feedback.textContent = t('copied');
  codeEl.appendChild(feedback);
  setTimeout(() => {
    if (feedback.parentElement === codeEl) codeEl.removeChild(feedback);
  }, 1200);
}

function setupCopyableCode(container) {
  container.querySelectorAll('code').forEach((codeEl) => {
    codeEl.classList.add('copyable');
    codeEl.style.cursor = 'pointer';
    codeEl.addEventListener('click', async () => {
      const text = codeEl.textContent.replace(/\s*copiado!?\s*$/i, '').trim();
      try {
        await navigator.clipboard.writeText(text);
        showCopyFeedback(codeEl);
      } catch (e) {
        const range = document.createRange();
        range.selectNodeContents(codeEl);
        const sel = window.getSelection();
        sel.removeAllRanges();
        sel.addRange(range);
      }
    });
  });
}

function renderTutorialContent(tutorialKey) {
  const modal = document.getElementById('tutorial-modal');
  const title = document.getElementById('tutorial-title');
  const body = document.getElementById('tutorial-body');

  modal.dataset.tutorial = tutorialKey;

  if (tutorialKey === 'chkdsk') {
    title.textContent = t('tutorialChkdskTitle');
    body.innerHTML = `
      <p class="tutorial-desc">${t('tutorialChkdskDesc')}</p>
      <h4 class="tutorial-steps-title">${t('tutorialStepsTitle')}</h4>
      <ol class="tutorial-steps">
        <li>${t('tutorialChkdskStep1')}</li>
        <li>${t('tutorialChkdskStep2')} <code>chkdsk /f /r</code></li>
        <li>${t('tutorialStep3')}</li>
        <li>${t('tutorialStep4')}</li>
      </ol>
    `;
  } else if (tutorialKey === 'chkdsk-scan') {
    title.textContent = t('tutorialChkdskScanTitle');
    body.innerHTML = `
      <p class="tutorial-desc">${t('tutorialChkdskScanDesc')}</p>
      <h4 class="tutorial-steps-title">${t('tutorialStepsTitle')}</h4>
      <ol class="tutorial-steps">
        <li>${t('tutorialChkdskScanStep1')}</li>
        <li>${t('tutorialChkdskScanStep2')} <code>chkdsk /scan</code></li>
        <li>${t('tutorialStep3')}</li>
        <li>${t('tutorialStep4')}</li>
      </ol>
    `;
  }

  setupCopyableCode(body);
}

function openTutorial(tutorialKey) {
  renderTutorialContent(tutorialKey);
  document.getElementById('tutorial-modal').classList.remove('hidden');
}

function closeTutorial() {
  document.getElementById('tutorial-modal').classList.add('hidden');
}

document.querySelectorAll('[data-tutorial]').forEach((btn) => {
  btn.addEventListener('click', () => {
    openTutorial(btn.dataset.tutorial);
  });
});

document.getElementById('tutorial-close-btn')?.addEventListener('click', closeTutorial);
document.getElementById('tutorial-close-x')?.addEventListener('click', closeTutorial);
document.getElementById('tutorial-modal')?.addEventListener('click', (e) => {
  if (e.target.id === 'tutorial-modal') closeTutorial();
});

function renderGuideStep() {
  const countEl = document.getElementById('guide-step-count');
  const videoEl = document.getElementById('guide-step-media-video');
  const titleEl = document.getElementById('guide-step-title');
  const descEl = document.getElementById('guide-step-desc');
  const backBtn = document.getElementById('guide-back-btn');
  const nextBtn = document.getElementById('guide-next-btn');

  const langCode = t('guideLangCode');
  const src = `../assets/guide/Guide ${guideStep}-${langCode}.mp4`;

  countEl.textContent = `${guideStep} / ${GUIDE_TOTAL_STEPS}`;
  titleEl.textContent = t(`guideStep${guideStep}Title`);
  descEl.textContent = t(`guideStep${guideStep}Desc`);

  videoEl.pause();
  videoEl.removeAttribute('src');
  videoEl.load();
  videoEl.src = src;
  videoEl.load();
  const playPromise = videoEl.play();
  if (playPromise && typeof playPromise.catch === 'function') {
    playPromise.catch(() => {});
  }

  backBtn.style.visibility = guideStep === 1 ? 'hidden' : 'visible';

  if (guideStep === GUIDE_TOTAL_STEPS) {
    nextBtn.textContent = t('guideFinishBtn');
  } else {
    nextBtn.textContent = t('guideNextBtn');
  }
}

function openGuide() {
  guideStep = 1;
  renderGuideStep();
  document.getElementById('guide-modal').classList.remove('hidden');
}

function closeGuide() {
  const videoEl = document.getElementById('guide-step-media-video');
  if (videoEl) {
    videoEl.pause();
    videoEl.removeAttribute('src');
    videoEl.load();
  }
  document.getElementById('guide-modal').classList.add('hidden');
  guideStep = 1;
}

function guideNext() {
  if (guideStep >= GUIDE_TOTAL_STEPS) {
    closeGuide();
    return;
  }
  guideStep += 1;
  renderGuideStep();
}

function guideBack() {
  if (guideStep <= 1) return;
  guideStep -= 1;
  renderGuideStep();
}

document.getElementById('open-guide-btn')?.addEventListener('click', openGuide);
document.getElementById('guide-close-x')?.addEventListener('click', closeGuide);
document.getElementById('guide-next-btn')?.addEventListener('click', guideNext);
document.getElementById('guide-back-btn')?.addEventListener('click', guideBack);
document.getElementById('guide-modal')?.addEventListener('click', (e) => {
  if (e.target.id === 'guide-modal') closeGuide();
});

const INSTALLING_LOG_KEYS = new Set([
  'logDownloadDoneExec',
  'logDownloadDoneExtract',
  'logOpenalExtracting',
  'logStoreDownloadDoneInstalling',
  'logStoreReinstallingWithDeps',
  'logExeValidatedSilent',
  'logExeValidatedInstalling',
  'logJavaExtractingMsi',
  'logJavaTry2'
]);

window.api.onInstallProgress(({ pkg, msg, msgKey, msgVars, type, progressId, installPct }) => {
  if (type === 'install-progress' && typeof installPct === 'number') {
    const card = getCardByInstall(pkg);
    if (!card) return;
    const progressFill = card.querySelector('.progress-fill');
    const progressBar = card.querySelector('.progress-bar');
    if (progressFill && progressBar) {
      progressBar.classList.remove('hidden');
      const scaled = 40 + Math.round((installPct / 100) * 60);
      progressFill.style.width = scaled + '%';
    }
    return;
  }

  appendLog('runtimes-log', msg, type, progressId, {
    prefix: `[${pkg}] `,
    key: msgKey,
    vars: msgVars,
    fallback: msg
  });

  const card = getCardByInstall(pkg);
  if (!card) return;
  const progressFill = card.querySelector('.progress-fill');
  const progressBar = card.querySelector('.progress-bar');

  const pctVal = msgVars && typeof msgVars.pct === 'number' ? msgVars.pct : null;
  if (progressFill && progressBar) {
    if (pctVal !== null) {
      progressBar.classList.remove('hidden');
      const scaled = Math.round((pctVal / 100) * 40);
      progressFill.style.width = scaled + '%';
    } else if (msg && msg.includes('%')) {
      const match = msg.match(/(\d+)%/);
      if (match) {
        progressBar.classList.remove('hidden');
        const scaled = Math.round((parseInt(match[1], 10) / 100) * 40);
        progressFill.style.width = scaled + '%';
      }
    }
  }

  if (type === 'success') {
    const pf = card.querySelector('.progress-fill');
    if (pf) pf.style.width = '100%';
    setCardState(pkg, 'done');
    notifyOnce(pkg);
  } else if (type === 'error') {
    setCardState(pkg, 'error');
  } else if (type === 'progress') {
    setCardState(pkg, 'downloading');
  } else if (
    (msgKey && INSTALLING_LOG_KEYS.has(msgKey)) ||
    (msg && (msg.includes('Executando instalador') || msg.includes('Extraindo') || msg.includes('Instalando pacote')))
  ) {
    setCardState(pkg, 'installing');
  }
});

window.api.onTaskProgress(({ task, msg, msgKey, msgVars, type }) => {
  appendLog('maintenance-log', msg, type, null, {
    prefix: `[${task}] `,
    key: msgKey,
    vars: msgVars,
    fallback: msg
  });
});

window.api.onBackupProgress(({ msg, msgKey, msgVars, type }) => {
  appendLog('backup-log', msg, type, null, {
    prefix: `[${Date.now()}] `,
    key: msgKey,
    vars: msgVars,
    fallback: msg
  });
});

document.getElementById('create-restore-btn').addEventListener('click', async () => {
  if (isInstalling) return;
  const btn = document.getElementById('create-restore-btn');
  try {
    setGlobalInstallLock(true);
    btn.disabled = true;
    appendLog('backup-log', '', 'info', null, { key: 'backupCreating' });
    scrollLogToBottom('backup-log');
    startSpinner('backup-log');
    const res = await window.api.createRestorePoint('Regirako Restore Point');
    stopSpinner('backup-log');
    if (!res || !res.ok) appendLog('backup-log', '', 'error', null, { key: 'backupError' });
  } catch (err) {
    stopSpinner('backup-log');
    appendLog('backup-log', '', 'error', null, {
      key: 'unexpectedError',
      vars: { msg: err.message }
    });
  } finally {
    btn.disabled = false;
    setGlobalInstallLock(false);
  }
});

document.getElementById('open-restore-btn').addEventListener('click', () => {
  window.api.openRestoreTool();
});

document.querySelectorAll('.search-input').forEach((input) => {
  input.addEventListener('input', () => {
    const query = input.value.toLowerCase();
    const tabId = input.dataset.search;
    const tab = document.getElementById(`tab-${tabId}`);
    if (!tab) return;
    tab.querySelectorAll('.action-card').forEach((card) => {
      const name = (card.dataset.name || '').toLowerCase();
      card.classList.toggle('hidden', query && !name.includes(query));
    });
  });
});

function sortAllLists() {
  document.querySelectorAll('.action-list').forEach((list) => {
    const cards = Array.from(list.querySelectorAll('.action-card'));
    cards.sort((a, b) => (a.dataset.name || '').localeCompare(b.dataset.name || ''));
    cards.forEach((c) => list.appendChild(c));
  });
}

const canvas = document.getElementById('confetti-canvas');
const ctx = canvas.getContext('2d');
let confettiParticles = [];
let confettiActive = false;

function resizeCanvas() {
  canvas.width = window.innerWidth;
  canvas.height = window.innerHeight;
}
resizeCanvas();
window.addEventListener('resize', resizeCanvas);

function launchConfetti() {
  confettiParticles = [];
  const colors = ['#22c55e', '#ff7a1a', '#fafafa', '#ec4899', '#06b6d4', '#eab308'];
  for (let i = 0; i < 180; i++) {
    confettiParticles.push({
      x: Math.random() * canvas.width,
      y: -20 - Math.random() * canvas.height * 0.5,
      vx: (Math.random() - 0.5) * 4,
      vy: 2 + Math.random() * 4,
      size: 6 + Math.random() * 6,
      color: colors[Math.floor(Math.random() * colors.length)],
      rotation: Math.random() * Math.PI * 2,
      vr: (Math.random() - 0.5) * 0.3
    });
  }
  if (!confettiActive) {
    confettiActive = true;
    requestAnimationFrame(updateConfetti);
  }
}

function updateConfetti() {
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  confettiParticles.forEach((p) => {
    p.x += p.vx;
    p.y += p.vy;
    p.vy += 0.05;
    p.rotation += p.vr;

    ctx.save();
    ctx.translate(p.x, p.y);
    ctx.rotate(p.rotation);
    ctx.fillStyle = p.color;
    ctx.fillRect(-p.size / 2, -p.size / 2, p.size, p.size * 0.6);
    ctx.restore();
  });

  confettiParticles = confettiParticles.filter((p) => p.y < canvas.height + 40);

  if (confettiParticles.length > 0) {
    requestAnimationFrame(updateConfetti);
  } else {
    confettiActive = false;
    ctx.clearRect(0, 0, canvas.width, canvas.height);
  }
}

async function init() {
  applyLang('pt');

  const version = await window.api.getVersion();
  document.getElementById('current-version').textContent = `v${version}`;

  isAdmin = await window.api.getAdminStatus();
  refreshAdminBadge();

  const update = await window.api.checkUpdate();
  if (update.hasUpdate) {
    const btn = document.getElementById('update-btn');
    const info = document.getElementById('update-info');
    btn.classList.remove('hidden');
    info.textContent = t('updateAvailable', { v: update.latest });
    info.classList.add('blink');

    if (typeof window.api.onUpdateProgress === 'function') {
      window.api.onUpdateProgress(({ pct, stage }) => {
        info.classList.remove('blink');
        if (stage === 'applying') {
          info.textContent = t('updateApplying');
        } else {
          info.textContent = t('updateDownloading', { pct: pct ?? 0 });
        }
      });
    }

    let isUpdating = false;
    btn.addEventListener('click', async () => {
      if (isUpdating || isInstalling) return;
      if (!update.assetUrl) {
        if (update.url) window.api.openExternal(update.url);
        return;
      }

      isUpdating = true;
      btn.disabled = true;
      btn.style.opacity = '0.6';
      btn.style.cursor = 'not-allowed';
      info.classList.remove('blink');
      info.textContent = t('updateDownloading', { pct: 0 });

      try {
        const res = await window.api.applyUpdate({
          assetUrl: update.assetUrl,
          assetName: update.assetName
        });
        if (!res || !res.ok) {
          info.textContent = (res && res.error) ? res.error : t('updateError');
          isUpdating = false;
          btn.disabled = false;
          btn.style.opacity = '';
          btn.style.cursor = '';
        }
      } catch (e) {
        info.textContent = t('updateError');
        isUpdating = false;
        btn.disabled = false;
        btn.style.opacity = '';
        btn.style.cursor = '';
      }
    });
  }

  const gpu = await window.api.detectGpu();
  const gpuName = document.getElementById('gpu-name');
  const gpuTags = document.getElementById('gpu-tags');
  if (!gpu.vendors.length) {
    gpuName.textContent = t('noGpuDetected');
  } else {
    gpuName.textContent = gpu.raw || t('detectedGpu');
    ['amd', 'nvidia', 'intel'].forEach((v) => {
      const tag = document.createElement('span');
      tag.className = 'gpu-tag' + (gpu.vendors.includes(v) ? ' active' : '');
      tag.textContent = v;
      gpuTags.appendChild(tag);
    });

    document.querySelectorAll('[data-vendor]').forEach((card) => {
      const vendor = card.dataset.vendor;
      if (!gpu.vendors.includes(vendor)) {
        card.style.opacity = '0.55';
      } else {
        card.style.borderColor = 'var(--border-strong)';
      }
    });
  }

  sortAllLists();
  refreshLogPlaceholders();
  loadOptimizeState();
}

init();