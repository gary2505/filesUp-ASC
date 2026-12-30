/* MIT; derived from FilesUP's recovery shell. No application imports are permitted here. */
(function installRecovery(window, document, suppliedConfig) {
	'use strict';
	if (window.__filesupRecovery) return;
	var config = suppliedConfig || {};
	var catalogs = config.localeCatalogs || {};
	var recoveryLocale = resolveLocale(window.navigator && window.navigator.language);
	var appId = safeIdentity(config.appId, 'filesup');
	var buildId = safeIdentity(config.buildId, 'development');
	var watchdogMs = duration(config.watchdogMs, 180000, 30000, 600000);
	var healthyMs = duration(config.healthyMs, 30000, 1000, 300000);
	var threshold = Math.max(2, Math.min(10, Number(config.bootFailureThreshold) || 3));
	var storageKey = appId + '.recovery.boots.v1';
	var modeKey = appId + '.recovery.minimal.once';
	var reportId =
		'recovery-' + Date.now().toString(36) + '-' + Math.random().toString(36).slice(2, 10);
	var attemptId = reportId;
	var firstCause = null;
	var causeEvidence = null;
	var fatalAt = 0;
	var ready = false;
	var successful = false;
	var secondaryCount = 0;
	var lastSecondaryAt = 0;
	var saveHandler = null;
	var baseReport = null;
	var reviewed = null;
	var policy = {
		allowExport: true,
		allowPersist: true,
		allowComments: false,
		allowDetail: true,
		redactComment: null
	};
	var watchdog = null;
	var healthyTimer = null;
	var minimalMode = readMinimalMode();
	var bootCount = recordBootAttempt();
	var titles = {
		startup: 'Application startup failed.',
		module: 'A required application module could not load.',
		resource: 'A required application script could not load.',
		watchdog: 'Application startup did not finish within the configured time.',
		runtime: 'The application encountered a critical error.',
		render: 'The application could not render safely.',
		native: 'The desktop connection was interrupted.',
		fatal: 'The application encountered a critical error.'
	};

	function safeIdentity(value, fallback) {
		return typeof value === 'string' && /^[a-zA-Z0-9_.-]{1,96}$/.test(value) ? value : fallback;
	}
	function duration(value, fallback, min, max) {
		if (value === 0) return 0;
		return typeof value === 'number' && isFinite(value)
			? Math.max(min, Math.min(max, value))
			: fallback;
	}
	function byteLength(text) {
		var bytes = 0;
		for (var i = 0; i < text.length; i++) {
			var code = text.charCodeAt(i);
			if (code < 128) bytes++;
			else if (code < 2048) bytes += 2;
			else if (
				code >= 0xd800 &&
				code <= 0xdbff &&
				i + 1 < text.length &&
				text.charCodeAt(i + 1) >= 0xdc00 &&
				text.charCodeAt(i + 1) <= 0xdfff
			) {
				bytes += 4;
				i++;
			} else bytes += 3;
		}
		return bytes;
	}
	function element(id) {
		return document.getElementById(id);
	}
	function resolveLocale(language) {
		var code = typeof language === 'string' ? language.toLowerCase().split('-')[0] : 'en';
		return Object.prototype.hasOwnProperty.call(catalogs, code) ? code : 'en';
	}
	function translate(key, fallback, values) {
		var catalog = catalogs[recoveryLocale];
		var text = (catalog && catalog['ui.recovery.boot.' + key]) || fallback;
		return values ? text.replace(/\{(\w+)\}/g, function (part, name) {
			return Object.prototype.hasOwnProperty.call(values, name) ? String(values[name]) : part;
		}) : text;
	}
	function localizeView() {
		['loading-fallback', 'error-fallback'].forEach(function (id) {
			var region = element(id);
			if (!region) return;
			region.setAttribute('lang', recoveryLocale);
			region.setAttribute('dir', recoveryLocale === 'ar' ? 'rtl' : 'ltr');
			var label = region.getAttribute('data-recovery-label');
			if (label) region.setAttribute('aria-label', translate(label, region.getAttribute('aria-label')));
			region.querySelectorAll('[data-recovery-text]').forEach(function (node) {
				if ((node.id === 'error-details' && firstCause) || (node.id === 'error-message' && firstCause)) return;
				node.textContent = translate(node.getAttribute('data-recovery-text'), node.textContent);
			});
		});
	}
	function updateCauseMessage() {
		var message = element('error-message');
		if (message && firstCause)
			message.textContent = translate('cause_' + firstCause.category, firstCause.message);
	}
	function setLocale(language) {
		var next = resolveLocale(language);
		if (next === recoveryLocale) return;
		recoveryLocale = next;
		if (!ready) return;
		localizeView();
		updateCauseMessage();
		updateBootOptions();
	}
	function status(message) {
		var target = element('recovery-status');
		if (target) target.textContent = message;
	}
	function readStorage(storage, key) {
		try {
			return window[storage].getItem(key);
		} catch (_) {
			return null;
		}
	}
	function writeStorage(storage, key, value) {
		try {
			window[storage].setItem(key, value);
			return true;
		} catch (_) {
			return false;
		}
	}
	function readMinimalMode() {
		var requested = readStorage('sessionStorage', modeKey) === buildId;
		try {
			window.sessionStorage.removeItem(modeKey);
		} catch (_) {
			/* Best effort only. */
		}
		return requested;
	}
	function readBootRecord() {
		try {
			var raw = readStorage('localStorage', storageKey);
			if (!raw || raw.length > 512) return null;
			var value = JSON.parse(raw);
			if (
				value.appId !== appId ||
				value.buildId !== buildId ||
				!Number.isInteger(value.count) ||
				value.count < 0 ||
				value.count > 10 ||
				typeof value.attemptId !== 'string' ||
				typeof value.updatedAt !== 'number' ||
				Date.now() - value.updatedAt > 604800000 ||
				value.updatedAt > Date.now() + 60000
			)
				return null;
			return value;
		} catch (_) {
			return null;
		}
	}
	function recordBootAttempt() {
		var previous = readBootRecord();
		var count = Math.min(10, (previous ? previous.count : 0) + 1);
		writeStorage(
			'localStorage',
			storageKey,
			JSON.stringify({
				appId: appId,
				buildId: buildId,
				count: count,
				attemptId: attemptId,
				updatedAt: Date.now()
			})
		);
		return count;
	}
	function invalidateReview(message) {
		reviewed = null;
		var preview = element('error-details');
		if (preview)
			preview.textContent = translate('preview_required' /* Choose Review report to preview the current allowed evidence. */, "Choose Review report to preview the current allowed evidence.");
		updateActions();
		if (message) status(message);
	}
	function updateActions() {
		['recovery-copy', 'recovery-download', 'recovery-email'].forEach(function (id) {
			var button = element(id);
			if (button) button.disabled = !reviewed || !policy.allowExport;
		});
		var save = element('recovery-save');
		if (save) save.disabled = !reviewed || !policy.allowPersist || !saveHandler;
	}
	function minimalReport() {
		var category =
			firstCause.category === 'watchdog'
				? 'startup'
				: ['module', 'resource'].indexOf(firstCause.category) >= 0
					? 'resource'
					: firstCause.category === 'startup' || firstCause.category === 'runtime'
						? firstCause.category
						: 'fatal';
		var first = { category: category };
		if (causeEvidence && policy.allowDetail) {
			if (causeEvidence.message) first.message = causeEvidence.message;
			if (causeEvidence.source) first.source = causeEvidence.source;
			if (causeEvidence.stack) first.stack = causeEvidence.stack;
		}
		return {
			schemaVersion: 1,
			reportId: reportId,
			sessionId: attemptId,
			buildId: buildId,
			capturedAt: fatalAt,
			category: category,
			firstCause: first,
			logs: [],
			telemetry: [],
			activeOps: [],
			recentCompletedOps: [],
			native: null,
			captureStatus: {
				logs: 'unavailable',
				telemetry: 'disabled',
				operations: 'unavailable',
				native: 'disabled'
			},
			comment: '',
			truncated: false
		};
	}
	function fatal(cause) {
		if (firstCause) {
			// Never rebuild evidence on secondary errors or let an error storm grow a queue.
			if (Date.now() - lastSecondaryAt >= 5000) {
				secondaryCount = Math.min(100, secondaryCount + 1);
				lastSecondaryAt = Date.now();
			}
			return false;
		}
		var category = 'runtime';
		try {
			if (cause && Object.prototype.hasOwnProperty.call(titles, cause.category))
				category = cause.category;
		} catch (_) {
			/* An unsafe Error/getter must not break recovery. */
		}
		// The fixed title stays the only display text; the minimal report additionally
		// keeps bounded boot-error text (dev text by design) until host policy says otherwise.
		causeEvidence = errorEvidence(cause && cause.error);
		firstCause = Object.freeze({ category: category, message: titles[category] });
		fatalAt = Date.now();
		if (watchdog !== null) window.clearTimeout(watchdog);
		if (healthyTimer !== null) window.clearTimeout(healthyTimer);
		baseReport = minimalReport();
		if (ready) showFatal();
		try {
			window.dispatchEvent(new window.CustomEvent('filesup:fatal', { detail: firstCause }));
		} catch (_) {
			/* Recovery is independent of host coordination. */
		}
		return true;
	}
	function showFatal() {
		var loading = element('loading-fallback');
		var fallback = element('error-fallback');
		var app = document.querySelector('.app-body');
		if (loading) loading.hidden = true;
		if (app) {
			app.hidden = true;
			app.inert = true;
			app.setAttribute('aria-hidden', 'true');
		}
		if (fallback) {
			fallback.hidden = false;
			fallback.classList.add('show');
		}
		updateCauseMessage();
		var details = element('error-details');
		if (details) details.textContent = JSON.stringify(baseReport, null, 2);
		var title = element('recovery-title');
		if (title) title.focus();
		invalidateReview(
			translate('review_required' /* Review the report before copying, downloading, saving or opening an email draft. */, "Review the report before copying, downloading, saving or opening an email draft.")
		);
		updateBootOptions();
	}
	function successfulBoot() {
		if (firstCause || successful) return false;
		successful = true;
		if (watchdog !== null) window.clearTimeout(watchdog);
		var loading = element('loading-fallback');
		if (loading) loading.hidden = true;
		// DOM presence is deliberately insufficient: only this explicit signal starts the healthy interval.
		healthyTimer = window.setTimeout(function () {
			if (firstCause) return;
			var current = readBootRecord();
			if (current && current.attemptId === attemptId) {
				current.count = 0;
				current.updatedAt = Date.now();
				writeStorage('localStorage', storageKey, JSON.stringify(current));
			}
		}, healthyMs);
		return true;
	}
	function armWatchdog() {
		if (!watchdogMs) return;
		watchdog = window.setTimeout(function checkBoot() {
			if (successful || firstCause) return;
			// A backgrounded/paused renderer is not evidence of a failed boot.
			if (document.visibilityState === 'hidden') {
				watchdog = window.setTimeout(checkBoot, 30000);
				return;
			}
			fatal({ category: 'watchdog' });
		}, watchdogMs);
	}
	function isExpected(reason) {
		try {
			return !!reason && (reason.name === 'AbortError' || reason.code === 'ERR_CANCELED');
		} catch (_) {
			return false;
		}
	}
	function isModuleFailure(reason) {
		try {
			var message = typeof reason === 'string' ? reason : reason && reason.message;
			return (
				typeof message === 'string' &&
				/failed to fetch dynamically imported module|error loading dynamically imported module|importing a module script failed|failed to load module script/i.test(
					message.slice(0, 1000)
				)
			);
		} catch (_) {
			return false;
		}
	}
	function errorEvidence(value) {
		// Best-effort bounded boot-error text for the minimal report: dev text by design,
		// but the value is never trusted to be a safe Error and must not break recovery.
		try {
			var message = null;
			var stack = null;
			var source = null;
			if (typeof value === 'string') message = value;
			else if (value && typeof value === 'object') {
				if (typeof value.message === 'string' && value.message.trim()) message = value.message;
				if (typeof value.stack === 'string' && value.stack.trim()) stack = value.stack;
				if (typeof value.filename === 'string' && value.filename)
					source = value.filename + ':' + value.lineno + ':' + value.colno;
				else if (typeof value.src === 'string' && value.src) source = value.src;
			}
			if (message === null && stack === null && source === null) return null;
			var detail = {};
			if (message !== null) detail.message = message.slice(0, 256);
			if (source !== null) detail.source = source.slice(0, 256);
			if (stack !== null)
				detail.stack = stack
					.split('\n')
					.slice(0, 12)
					.map(function (line) {
						return line.slice(0, 512);
					})
					.join('\n');
			return detail;
		} catch (_) {
			return null;
		}
	}
	window.addEventListener(
		'error',
		function (event) {
			var target = event.target;
			if (target && target !== window) {
					if (
						target.tagName === 'SCRIPT' &&
						target.getAttribute('data-recovery-optional') !== 'true'
					) {
						fatal({ category: 'resource', error: target });
					}
				return; // Optional images, stylesheets and preload hints cannot force fatal recovery.
			}
			if (typeof event.message === 'string' && event.message.indexOf('ResizeObserver loop') !== -1)
				return;
			if (!successful) fatal({ category: 'startup', error: event.error || event });
		},
		true
	);
	window.addEventListener('unhandledrejection', function (event) {
		if (isExpected(event.reason)) return;
		if (!successful || isModuleFailure(event.reason)) {
			fatal({
				category: isModuleFailure(event.reason) ? 'module' : 'startup',
				error: event.reason
			});
			if (event.cancelable) event.preventDefault();
		}
	});
	['click', 'keydown', 'submit', 'pointerdown'].forEach(function (name) {
		document.addEventListener(
			name,
			function (event) {
				var app = document.querySelector('.app-body');
				if (firstCause && app && event.target && app.contains(event.target)) {
					event.preventDefault();
					event.stopImmediatePropagation();
				}
			},
			true
		);
	});
	function setSnapshot(json, options) {
		try {
			if (
				(!policy.allowExport && !policy.allowPersist) ||
				!firstCause ||
				typeof json !== 'string' ||
				json.length > 65536 ||
				byteLength(json) > 65536
			)
				return false;
			var parsed = JSON.parse(json);
			if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return false;
			baseReport = parsed; // This boundary accepts only the host core's already redacted JSON.
			reportId = safeIdentity(parsed.reportId, reportId);
			if (options && typeof options.redactComment === 'function') {
				policy.redactComment = options.redactComment;
			}
			invalidateReview(translate('evidence_changed' /* Report evidence changed. Review it again before exporting. */, "Report evidence changed. Review it again before exporting."));
			return true;
		} catch (_) {
			status(translate('detailed_unavailable' /* The detailed report is unavailable. The minimal report remains usable. */, "The detailed report is unavailable. The minimal report remains usable."));
			return false;
		}
	}
	function setPolicy(next) {
		if (!next) return;
		['allowExport', 'allowPersist', 'allowComments', 'allowDetail'].forEach(function (key) {
			if (typeof next[key] === 'boolean') policy[key] = next[key];
		});
		if (typeof next.redactComment === 'function') policy.redactComment = next.redactComment;
		// Host policy revisions can reduce detail even when export remains permitted.
		baseReport = firstCause ? minimalReport() : null;
		if (!policy.allowExport && !policy.allowPersist) {
			policy.allowComments = false;
		}
		invalidateReview(translate('policy_changed' /* Diagnostic policy changed. Review the allowed report again. */, "Diagnostic policy changed. Review the allowed report again."));
	}
	function review() {
		if (!firstCause || !baseReport) return null;
		try {
			var report = JSON.parse(JSON.stringify(baseReport));
			var comment = element('crash-user-comment');
			if (Object.prototype.hasOwnProperty.call(report, 'comment')) report.comment = '';
			// User-entered free text is never an exception to the diagnostic policy.
			if (comment && comment.value && policy.allowComments && policy.redactComment) {
				try {
					report.comment = String(policy.redactComment(comment.value.slice(0, 2000))).slice(
						0,
						2000
					);
				} catch (_) {
					report.comment = '[comment omitted: redaction unavailable]';
				}
			}
			var json = JSON.stringify(report, null, 2);
			if (byteLength(json) > 70000) json = JSON.stringify(report);
			if (byteLength(json) > 70000) {
				report.comment = '[comment omitted: report byte limit]';
				json = JSON.stringify(report);
			}
			if (byteLength(json) > 70000) throw new Error('limit');
			reviewed = json;
			var preview = element('error-details');
			if (preview) preview.textContent = reviewed;
			var disclosure = element('recovery-report-preview');
			if (disclosure) disclosure.open = true;
			updateActions();
			status(
				comment && comment.value && !policy.allowComments
					? translate('reviewed_minimal' /* Report reviewed. Comments are omitted from minimal reports. */, "Report reviewed. Comments are omitted from minimal reports.")
					: translate('reviewed' /* Report reviewed. The preview is the exact report used by every action. */, "Report reviewed. The preview is the exact report used by every action.")
			);
			return reviewed;
		} catch (_) {
			baseReport = minimalReport();
			invalidateReview(translate('review_failed' /* Detailed report review failed. Review again to use the minimal report. */, "Detailed report review failed. Review again to use the minimal report."));
			return null;
		}
	}
	function getReviewed(action) {
		if (!reviewed || (action === 'save' ? !policy.allowPersist : !policy.allowExport)) {
			status(translate('review_for_export' /* Review the report first. Exports must also be permitted by diagnostic settings. */, "Review the report first. Exports must also be permitted by diagnostic settings."));
			return null;
		}
		return reviewed;
	}
	async function copy() {
		var snapshot = getReviewed('export');
		if (!snapshot) return false;
		try {
			if (!window.navigator.clipboard || !window.navigator.clipboard.writeText)
				throw new Error('unavailable');
			await window.navigator.clipboard.writeText(snapshot);
			status(translate('copied' /* Report copied. */, "Report copied."));
			return true;
		} catch (_) {
			status(translate('copy_failed' /* Copy failed. Download the report or select and copy the preview. */, "Copy failed. Download the report or select and copy the preview."));
			return false;
		}
	}
	function download() {
		var snapshot = getReviewed('export');
		if (!snapshot) return false;
		var url = null;
		var link = null;
		try {
			url = window.URL.createObjectURL(
				new window.Blob([snapshot], { type: 'application/json;charset=utf-8' })
			);
			link = document.createElement('a');
			link.href = url;
			link.download = 'filesup-report-' + reportId + '.json';
			document.body.appendChild(link);
			link.click();
			status(translate('downloaded' /* Report download requested. Check your downloads. */, "Report download requested. Check your downloads."));
			return true;
		} catch (_) {
			status(translate('download_failed' /* Download failed. Copy the reviewed report or select its preview. */, "Download failed. Copy the reviewed report or select its preview."));
			return false;
		} finally {
			if (link) link.remove();
			if (url)
				window.setTimeout(function () {
					window.URL.revokeObjectURL(url);
				}, 1000);
		}
	}
	async function save() {
		var snapshot = getReviewed('save');
		if (!snapshot) return false;
		if (!saveHandler) {
			status(translate('save_unavailable' /* Local saving is unavailable. Copy or download the report. */, "Local saving is unavailable. Copy or download the report."));
			return false;
		}
		try {
			var result = await saveHandler(snapshot);
			if (!result || result.ok !== true) throw new Error('save failed');
			// The host may show local paths separately; never add them to exported evidence.
			status(
				result.error
					? translate('saved_cleanup_failed' /* Report saved locally; cleanup of older reports failed. */, "Report saved locally; cleanup of older reports failed.")
					: translate('saved' /* Report saved locally in application data. */, "Report saved locally in application data.")
			);
			return true;
		} catch (_) {
			status(translate('save_failed' /* Local save failed. The reviewed report remains available to copy or download. */, "Local save failed. The reviewed report remains available to copy or download."));
			return false;
		}
	}
	function email() {
		if (!getReviewed('export')) return false;
		var recipient =
			typeof config.email === 'string' && /^[a-zA-Z0-9_.+-]+@[a-zA-Z0-9.-]+$/.test(config.email)
				? config.email
				: '';
		var body =
			'FilesUP recovery report ' +
			reportId +
			'\nCategory: ' +
			firstCause.category +
			'\nPlease attach the reviewed JSON report downloaded or copied from the recovery page.';
		var url =
			'mailto:' +
			recipient +
			'?subject=' +
			encodeURIComponent('FilesUP report ' + reportId) +
			'&body=' +
			encodeURIComponent(body);
		if (url.length > 1800) {
			status(translate('draft_long' /* Email draft is too long. Copy or download the full report. */, "Email draft is too long. Copy or download the full report."));
			return false;
		}
		try {
			var draft = window.open(url, '_blank', 'noopener,noreferrer');
			status(
				draft === null
					? translate('draft_unavailable' /* An email handler may be blocked or unavailable. Copy or download the report; delivery is not confirmed. */, "An email handler may be blocked or unavailable. Copy or download the report; delivery is not confirmed.")
					: translate('draft_requested' /* Email draft requested. Attach the reviewed report. Opening a draft does not confirm delivery. */, "Email draft requested. Attach the reviewed report. Opening a draft does not confirm delivery.")
			);
			return true;
		} catch (_) {
			status(
				translate('draft_failed' /* Could not open an email draft. Copy or download the report; delivery is not confirmed. */, "Could not open an email draft. Copy or download the report; delivery is not confirmed.")
			);
			return false;
		}
	}
	function reloadMinimal() {
		if (!writeStorage('sessionStorage', modeKey, buildId)) {
			status(
				translate('minimal_failed' /* Minimal mode could not be selected because session storage is unavailable. No settings were changed. */, "Minimal mode could not be selected because session storage is unavailable. No settings were changed.")
			);
			return false;
		}
		window.location.reload();
		return true;
	}
	function updateBootOptions() {
		var options = element('boot-recovery-options');
		if (options) options.hidden = bootCount < threshold;
		var mode = element('recovery-mode');
		if (mode) mode.textContent = minimalMode ? translate('minimal_selected' /* Minimal mode selected for this launch. */, "Minimal mode selected for this launch.") : '';
	}
	function bind(id, handler) {
		var target = element(id);
		if (target) target.addEventListener('click', handler);
	}
	function onReady() {
		if (ready) return;
		ready = true;
		localizeView();
		bind('recovery-review', review);
		bind('recovery-copy', copy);
		bind('recovery-download', download);
		bind('recovery-save', save);
		bind('recovery-email', email);
		bind('recovery-minimal', reloadMinimal);
		bind('boot-minimal', reloadMinimal);
		bind('recovery-reload', function () {
			window.location.reload();
		});
		var comment = element('crash-user-comment');
		if (comment)
			comment.addEventListener('input', function () {
				invalidateReview(translate('comment_changed' /* Comment changed. Review the report again before exporting. */, "Comment changed. Review the report again before exporting."));
			});
		updateBootOptions();
		updateActions();
		if (firstCause) showFatal();
	}
	window.__filesupRecovery = Object.freeze({
		fatal: fatal,
		successfulBoot: successfulBoot,
		isFatal: function () {
			return !!firstCause;
		},
		minimalMode: minimalMode,
		setLocale: setLocale,
		setSnapshot: setSnapshot,
		setPolicy: setPolicy,
		setSaveHandler: function (handler) {
			saveHandler = typeof handler === 'function' ? handler : null;
			updateActions();
		},
		getReportId: function () {
			return reportId;
		},
		getBuildId: function () {
			return buildId;
		},
		getSessionId: function () {
			return attemptId;
		},
		getCause: function () {
			return firstCause;
		},
		getReviewedSnapshot: function () {
			return reviewed;
		},
		getSecondaryCount: function () {
			return secondaryCount;
		},
		review: review,
		copy: copy,
		download: download,
		save: save,
		email: email
	});
	if (document.readyState === 'loading')
		document.addEventListener('DOMContentLoaded', onReady, { once: true });
	else onReady();
	armWatchdog();
})(window, document, /* FILESUP_RECOVERY_CONFIG */ {});
