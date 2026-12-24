const navItems = document.querySelectorAll('.nav-item');
const tabs = document.querySelectorAll('.tab');

let currentLang = 'pt';
let isInstalling = false;
let isUpdating = false;
let isUpdatingAll = false;
let powerPlanMode = 'balanced';
let visualFxMode = 'default';
let guideStep = 1;
const GUIDE_TOTAL_STEPS = 4;

let currentAppVersion = '';
let latestUpdateInfo = null;
let updateStageState = null; // null | { stage: 'downloading'|'applying'|'error', pct?: number, error?: string }

const packageStatuses = {}; // pkg -> 'install' | 'update' | 'installed'
const activePkgUiState = {}; // pkg -> 'idle' | 'downloading' | 'installing' | 'done'
let isAnalyzingPackages = true;
let analyzingDotsStep = 0;
let analyzingTimer = null;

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

function labelForPkgState(state) {
  if (state === 'installed') return t('pkgStatusInstalled');
  if (state === 'update') return t('pkgStatusUpdate');
  return t('install');
}

function renderAnalyzingLabel(btn) {
  const base = t('pkgStatusAnalyzing');
  const dotsCount = analyzingDotsStep % 4;
  const padSpan = document.createElement('span');
  padSpan.className = 'analyzing-pad';
  padSpan.setAttribute('aria-hidden', 'true');
  padSpan.textContent = '.'.repeat(3 - dotsCount);
  btn.replaceChildren(
    document.createTextNode(`${base}${'.'.repeat(dotsCount)}`),
    padSpan
  );
}

function startAnalyzingAnimation() {
  stopAnalyzingAnimation();
  const prefersReduced =
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  analyzingDotsStep = prefersReduced ? 3 : 0;
  refreshAllPackageButtons();
  if (prefersReduced) return;
  analyzingTimer = setInterval(() => {
    if (!isAnalyzingPackages) {
      stopAnalyzingAnimation();
      return;
    }
    analyzingDotsStep = (analyzingDotsStep + 1) % 4;
    document.querySelectorAll('[data-install]').forEach((btn) => {
      if (btn.dataset.state === 'analyzing') {
        renderAnalyzingLabel(btn);
      }
    });
  }, 380);
}

function stopAnalyzingAnimation() {
  if (analyzingTimer) {
    clearInterval(analyzingTimer);
    analyzingTimer = null;
  }
}

function syncInstallButton(btn, pkg) {
  const uiState = activePkgUiState[pkg] || 'idle';
  const row = btn.closest('.action-card');
  const progressBar = row?.querySelector('.progress-bar');
  const progressFill = row?.querySelector('.progress-fill');

  if (uiState === 'downloading' || uiState === 'installing') {
    btn.dataset.state = uiState;
    btn.textContent = t('installing');
    btn.disabled = true;
    if (progressBar) progressBar.classList.remove('hidden');
  } else if (isAnalyzingPackages && !packageStatuses[pkg]) {
    btn.dataset.state = 'analyzing';
    renderAnalyzingLabel(btn);
    btn.disabled = true;
    if (progressBar) progressBar.classList.add('hidden');
  } else {
    const pkgState = packageStatuses[pkg] || 'install';
    btn.dataset.state = pkgState;
    btn.textContent = labelForPkgState(pkgState);
    btn.disabled = isInstalling;
    if (progressBar) progressBar.classList.add('hidden');
    if (progressFill && uiState === 'idle') progressFill.style.width = '0%';
  }
}

function refreshAllPackageButtons() {
  document.querySelectorAll('[data-install]').forEach((btn) => {
    const pkg = btn.dataset.install;
    if (pkg) syncInstallButton(btn, pkg);
  });
}

function refreshUpdateStatusText() {
  const info = document.getElementById('update-info');
  const btn = document.getElementById('update-btn');
  if (!info || !btn) return;

  if (updateStageState) {
    info.classList.add('has-update');
    info.classList.remove('blink');
    if (updateStageState.stage === 'applying') {
      info.textContent = t('updateApplying');
    } else if (updateStageState.stage === 'error') {
      info.textContent = updateStageState.error || t('updateError');
    } else {
      info.textContent = t('updateDownloading', { pct: updateStageState.pct ?? 0 });
    }
    return;
  }

  if (latestUpdateInfo && latestUpdateInfo.hasUpdate) {
    btn.classList.remove('hidden');
    info.textContent = t('updateAvailable', { v: latestUpdateInfo.latest });
    info.classList.add('has-update', 'blink');
  } else {
    btn.classList.add('hidden');
    info.classList.remove('has-update', 'blink');
    info.textContent = currentAppVersion
      ? t('appUpToDate', { v: `v${currentAppVersion}` })
      : '';
  }
}

let lastGpuData = null;

function refreshGpuDisplays() {
  const homeGpu = document.getElementById('home-gpu-name');
  const drvGpu = document.getElementById('gpu-name');
  if (!lastGpuData) return;

  const text = lastGpuData.vendors && lastGpuData.vendors.length
    ? (lastGpuData.raw || t('detectedGpu'))
    : t('noGpuDetected');

  if (homeGpu) homeGpu.textContent = text;
  if (drvGpu) drvGpu.textContent = text;
}

function applyLang(lang) {
  currentLang = lang;
  document.querySelectorAll('.lang-btn').forEach((b) => b.classList.toggle('active', b.dataset.lang === lang));

  document.querySelectorAll('[data-i18n]').forEach((el) => {
    if (el.dataset.task && el.disabled) return;
    if (el.id === 'update-all-runtimes-btn' && isUpdatingAll) {
      el.textContent = t('updatingAllRuntimes');
      return;
    }
    el.textContent = t(el.dataset.i18n);
  });

  document.querySelectorAll('[data-i18n-ph]').forEach((el) => {
    el.placeholder = t(el.dataset.i18nPh);
  });

  sortAllLists();
  refreshLogPlaceholders();
  refreshAllLogsLanguage();
  refreshAllPackageButtons();
  refreshOptimizeButtons();
  refreshUpdateStatusText();
  refreshGpuDisplays();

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

function switchTab(name) {
  if (!name) return;
  document.body.classList.toggle('on-home', name === 'home');
  navItems.forEach((b) => b.classList.toggle('active', b.dataset.tab === name));
  tabs.forEach((tabEl) => {
    const isTarget = tabEl.id === `tab-${name}`;
    tabEl.classList.toggle('active', isTarget);
    if (isTarget) tabEl.scrollTop = 0;
  });
}

navItems.forEach((btn) => {
  btn.addEventListener('click', () => switchTab(btn.dataset.tab));
});

document.querySelectorAll('[data-goto]').forEach((el) => {
  el.addEventListener('click', () => switchTab(el.dataset.goto));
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

function getButtonsByInstall(pkg) {
  return Array.from(document.querySelectorAll(`[data-install="${pkg}"]`));
}

function setCardState(pkg, state) {
  if (state === 'done') {
    packageStatuses[pkg] = 'installed';
    activePkgUiState[pkg] = 'idle';
  } else if (state === 'error' || state === 'idle') {
    activePkgUiState[pkg] = 'idle';
  } else {
    activePkgUiState[pkg] = state;
  }

  getButtonsByInstall(pkg).forEach((btn) => syncInstallButton(btn, pkg));
}

function setGlobalInstallLock(locked) {
  isInstalling = locked;
  const selectors = [
    '[data-install]',
    '#update-all-runtimes-btn',
    '[data-task]',
    '[data-clear]',
    '[data-tutorial]',
    '[data-powerplan-set]',
    '[data-visualfx-set]',
    '#powerplan-btn',
    '#visualfx-btn',
    '#cleantemp-btn',
    '#home-cleantemp-btn',
    '#create-restore-btn'
  ];
  selectors.forEach((sel) => {
    document.querySelectorAll(sel).forEach((btn) => {
      if (
        !locked &&
        ((btn.dataset?.install && isAnalyzingPackages && btn.dataset.state === 'analyzing') ||
          (btn.id === 'update-all-runtimes-btn' && isAnalyzingPackages))
      ) {
        btn.disabled = true;
      } else {
        btn.disabled = locked;
      }
    });
  });
}

const notifiedPackages = new Set();

function notifyOnce(pkg) {
  if (notifiedPackages.has(pkg)) return;
  notifiedPackages.add(pkg);
  const btn = document.querySelector(`[data-install="${pkg}"]`);
  const card = btn?.closest('.action-card');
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

async function installSinglePackage(pkg) {
  notifiedPackages.delete(pkg);
  setCardState(pkg, 'downloading');
  appendLog('runtimes-log', '', 'info', null, {
    prefix: '\n> ',
    key: 'logInstallPkgHeader',
    vars: { pkg }
  });
  appendInstallNotice('runtimes-log');
  scrollLogToBottom('runtimes-log');
  startSpinner('runtimes-log');
  try {
    const res = await window.api.installPackage(pkg);
    stopSpinner('runtimes-log');
    if (res && res.ok) {
      setCardState(pkg, 'done');
      notifyOnce(pkg);
      return true;
    }
    setCardState(pkg, 'error');
    return false;
  } catch (err) {
    stopSpinner('runtimes-log');
    appendLog('runtimes-log', '', 'error', null, {
      key: 'unexpectedError',
      vars: { msg: err.message }
    });
    setCardState(pkg, 'error');
    return false;
  }
}

document.querySelectorAll('[data-install]').forEach((btn) => {
  btn.addEventListener('click', async () => {
    if (isInstalling || isAnalyzingPackages || btn.dataset.state === 'analyzing') return;
    const pkg = btn.dataset.install;
    try {
      setGlobalInstallLock(true);
      await installSinglePackage(pkg);
    } finally {
      setGlobalInstallLock(false);
    }
  });
});

document.getElementById('update-all-runtimes-btn')?.addEventListener('click', async () => {
  const btn = document.getElementById('update-all-runtimes-btn');
  if (!btn || isInstalling || isAnalyzingPackages || isUpdatingAll) return;

  const allBtns = Array.from(document.querySelectorAll('#tab-runtimes [data-install]'));
  const seen = new Set();
  const orderedPkgs = allBtns
    .map((b) => b.dataset.install)
    .filter((pkg) => {
      if (!pkg || seen.has(pkg)) return false;
      seen.add(pkg);
      return true;
    });

  const toProcess = orderedPkgs.filter((pkg) => packageStatuses[pkg] !== 'installed');
  const skippedCount = orderedPkgs.length - toProcess.length;

  if (toProcess.length === 0) {
    appendLog('runtimes-log', '', 'success', null, {
      key: 'logUpdateAllNone'
    });
    scrollLogToBottom('runtimes-log');
    return;
  }

  isUpdatingAll = true;
  setGlobalInstallLock(true);
  btn.textContent = t('updatingAllRuntimes');

  appendLog('runtimes-log', '', 'info', null, {
    key: 'logUpdateAllStart',
    vars: { count: toProcess.length, skipped: skippedCount }
  });
  scrollLogToBottom('runtimes-log');

  let okCount = 0;
  let failCount = 0;

  try {
    for (const pkg of toProcess) {
      const ok = await installSinglePackage(pkg);
      if (ok) okCount++;
      else failCount++;
    }
    appendLog('runtimes-log', '', failCount > 0 ? 'progress' : 'success', null, {
      key: 'logUpdateAllSummary',
      vars: { ok: okCount, skipped: skippedCount, fail: failCount }
    });
    scrollLogToBottom('runtimes-log');
  } finally {
    isUpdatingAll = false;
    setGlobalInstallLock(false);
    btn.textContent = t('updateAllRuntimes');
  }
});

document.querySelectorAll('[data-url]').forEach((btn) => {
  btn.addEventListener('click', async () => {
    try {
      await window.api.openExternal(btn.dataset.url);
    } catch (_) {}
  });
});

document.querySelectorAll('[data-task]').forEach((btn) => {
  btn.addEventListener('click', async () => {
    if (isInstalling) return;
    const task = btn.dataset.task;
    try {
      setGlobalInstallLock(true);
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
      setGlobalInstallLock(false);
      btn.textContent = btn.dataset.i18n ? t(btn.dataset.i18n) : t('run');
    }
  });
});

document.querySelectorAll('[data-clear]').forEach((btn) => {
  btn.addEventListener('click', () => {
    if (isInstalling) return;
    const logId = btn.dataset.clear;
    const log = document.getElementById(logId);
    if (!log) return;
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
  document.querySelectorAll('[data-powerplan-set]').forEach((b) => {
    const isHighTarget = b.dataset.powerplanSet === 'high';
    b.classList.toggle('active', powerPlanMode === 'high' ? isHighTarget : !isHighTarget);
  });
  document.querySelectorAll('[data-visualfx-set]').forEach((b) => {
    const isPerfTarget = b.dataset.visualfxSet === 'performance';
    b.classList.toggle('active', visualFxMode === 'performance' ? isPerfTarget : !isPerfTarget);
  });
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

async function applyPowerPlanChange(targetMode) {
  if (isInstalling) return;
  setGlobalInstallLock(true);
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
    setGlobalInstallLock(false);
  }
}

async function applyVisualFxChange(targetMode) {
  if (isInstalling) return;
  setGlobalInstallLock(true);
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
    setGlobalInstallLock(false);
  }
}

async function runCleanTemp(triggerBtn) {
  if (isInstalling) return;
  setGlobalInstallLock(true);
  if (triggerBtn) triggerBtn.textContent = t('running');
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
    setGlobalInstallLock(false);
    if (triggerBtn) triggerBtn.textContent = t(triggerBtn.dataset.i18n || 'cleanTempBtn');
  }
}

document.getElementById('powerplan-btn')?.addEventListener('click', () => {
  applyPowerPlanChange(powerPlanMode === 'high' ? 'balanced' : 'high');
});

document.querySelectorAll('[data-powerplan-set]').forEach((btn) => {
  btn.addEventListener('click', () => {
    const targetMode = btn.dataset.powerplanSet === 'high' ? 'high' : 'balanced';
    applyPowerPlanChange(targetMode);
  });
});

document.getElementById('visualfx-btn')?.addEventListener('click', () => {
  applyVisualFxChange(visualFxMode === 'performance' ? 'default' : 'performance');
});

document.querySelectorAll('[data-visualfx-set]').forEach((btn) => {
  btn.addEventListener('click', () => {
    const targetMode = btn.dataset.visualfxSet === 'performance' ? 'performance' : 'default';
    applyVisualFxChange(targetMode);
  });
});

document.getElementById('cleantemp-btn')?.addEventListener('click', (e) => runCleanTemp(e.currentTarget));
document.getElementById('home-cleantemp-btn')?.addEventListener('click', (e) => runCleanTemp(e.currentTarget));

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

document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') {
    const tutModal = document.getElementById('tutorial-modal');
    if (tutModal && !tutModal.classList.contains('hidden')) closeTutorial();
    const gModal = document.getElementById('guide-modal');
    if (gModal && !gModal.classList.contains('hidden')) closeGuide();
  }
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
    getButtonsByInstall(pkg).forEach((btn) => {
      const card = btn.closest('.action-card');
      const progressFill = card?.querySelector('.progress-fill');
      const progressBar = card?.querySelector('.progress-bar');
      if (progressFill && progressBar) {
        progressBar.classList.remove('hidden');
        const scaled = 40 + Math.round((installPct / 100) * 60);
        progressFill.style.width = `${scaled}%`;
      }
    });
    return;
  }

  appendLog('runtimes-log', msg, type, progressId, {
    prefix: `[${pkg}] `,
    key: msgKey,
    vars: msgVars,
    fallback: msg
  });

  const pctVal = msgVars && typeof msgVars.pct === 'number' ? msgVars.pct : null;
  let resolvedDownloadPct = pctVal;
  if (resolvedDownloadPct === null && msg && msg.includes('%')) {
    const match = msg.match(/(\d+)%/);
    if (match) resolvedDownloadPct = parseInt(match[1], 10);
  }

  if (resolvedDownloadPct !== null) {
    const scaled = Math.round((resolvedDownloadPct / 100) * 40);
    getButtonsByInstall(pkg).forEach((btn) => {
      const card = btn.closest('.action-card');
      const progressFill = card?.querySelector('.progress-fill');
      const progressBar = card?.querySelector('.progress-bar');
      if (progressFill && progressBar) {
        progressBar.classList.remove('hidden');
        progressFill.style.width = `${scaled}%`;
      }
    });
  }

  if (type === 'success') {
    getButtonsByInstall(pkg).forEach((btn) => {
      const pf = btn.closest('.action-card')?.querySelector('.progress-fill');
      if (pf) pf.style.width = '100%';
    });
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
    prefix: '[restore] ',
    key: msgKey,
    vars: msgVars,
    fallback: msg
  });
});

document.getElementById('create-restore-btn')?.addEventListener('click', async () => {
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

document.getElementById('open-restore-btn')?.addEventListener('click', () => {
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
      card.classList.toggle('hidden', Boolean(query && !name.includes(query)));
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
  const colors = ['#22c55e', '#ff6b1a', '#f4f4f0', '#ec4899', '#06b6d4', '#eab308'];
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

async function hydratePackagesStatus() {
  if (typeof window.api.checkPackagesStatus !== 'function') {
    isAnalyzingPackages = false;
    stopAnalyzingAnimation();
    refreshAllPackageButtons();
    return;
  }
  try {
    const statuses = await window.api.checkPackagesStatus();
    if (statuses && typeof statuses === 'object') {
      Object.keys(statuses).forEach((pkg) => {
        const val = statuses[pkg];
        if (val === 'installed' || val === 'update' || val === 'install') {
          packageStatuses[pkg] = val;
        }
      });
    }
  } catch (_) {
  } finally {
    isAnalyzingPackages = false;
    stopAnalyzingAnimation();
    refreshAllPackageButtons();
    const updateAllBtn = document.getElementById('update-all-runtimes-btn');
    if (updateAllBtn) updateAllBtn.disabled = isInstalling || isUpdatingAll;
  }
}

async function init() {
  isAnalyzingPackages = true;
  applyLang('pt');
  startAnalyzingAnimation();
  sortAllLists();
  refreshLogPlaceholders();

  // Start local optimization and package status probes immediately instead of queuing behind GitHub checkUpdate
  loadOptimizeState();
  hydratePackagesStatus();

  currentAppVersion = await window.api.getVersion();
  refreshUpdateStatusText();

  try {
    latestUpdateInfo = await window.api.checkUpdate();
    refreshUpdateStatusText();

    if (latestUpdateInfo && latestUpdateInfo.hasUpdate) {
      const btn = document.getElementById('update-btn');

      if (typeof window.api.onUpdateProgress === 'function') {
        window.api.onUpdateProgress(({ pct, stage }) => {
          updateStageState = { stage: stage === 'applying' ? 'applying' : 'downloading', pct: pct ?? 0 };
          refreshUpdateStatusText();
        });
      }

      btn?.addEventListener('click', async () => {
        if (isUpdating || isInstalling) return;
        if (!latestUpdateInfo.assetUrl) {
          if (latestUpdateInfo.url) window.api.openExternal(latestUpdateInfo.url);
          return;
        }

        isUpdating = true;
        btn.disabled = true;
        updateStageState = { stage: 'downloading', pct: 0 };
        refreshUpdateStatusText();

        try {
          const res = await window.api.applyUpdate({
            assetUrl: latestUpdateInfo.assetUrl,
            assetName: latestUpdateInfo.assetName
          });
          if (!res || !res.ok) {
            updateStageState = { stage: 'error', error: res?.error };
            refreshUpdateStatusText();
            isUpdating = false;
            btn.disabled = false;
          }
        } catch (e) {
          updateStageState = { stage: 'error' };
          refreshUpdateStatusText();
          isUpdating = false;
          btn.disabled = false;
        }
      });
    }
  } catch (_) {}

  try {
    lastGpuData = await window.api.detectGpu();
    refreshGpuDisplays();
    const gpuTags = document.getElementById('gpu-tags');
    if (gpuTags && lastGpuData?.vendors?.length) {
      gpuTags.innerHTML = '';
      ['amd', 'nvidia', 'intel'].forEach((v) => {
        const tag = document.createElement('span');
        tag.className = 'gpu-tag' + (lastGpuData.vendors.includes(v) ? ' active' : '');
        tag.textContent = v;
        gpuTags.appendChild(tag);
      });

      document.querySelectorAll('[data-vendor]').forEach((card) => {
        const vendor = card.dataset.vendor;
        if (!lastGpuData.vendors.includes(vendor)) {
          card.style.opacity = '0.52';
        } else {
          card.classList.add('is-detected');
        }
      });
    }
  } catch (_) {}
}

init();
