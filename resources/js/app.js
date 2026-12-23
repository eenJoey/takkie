import * as Turbo from '@hotwired/turbo';
import Alpine from 'alpinejs';
import confetti from 'canvas-confetti';
import { recipeForm, taskBoard } from './forms';
import { registerPushWorker, takkieNotifications } from './push';
import './splash';

// Confetti bij het afvinken van een taak
window.addEventListener('task-completed', () => {
    confetti({
        particleCount: 80,
        spread: 70,
        origin: { y: 0.7 },
        colors: ['#f59e0b', '#10b981', '#ec4899', '#6366f1', '#fbbf24'],
        scalar: 0.9,
    });
});

// Level omhoog in "Mijn held": meer confetti, bij level 50 of prestige een flinke regen
window.addEventListener('hero-level-up', (event) => {
    const big = event.detail?.big;
    confetti({ particleCount: big ? 250 : 140, spread: big ? 120 : 90, startVelocity: big ? 55 : 40, origin: { y: 0.6 }, scalar: 1 });
});

// Als app op het beginscherm (PWA): laat de server dat weten, dan blijf je daar ingelogd (zie keep_signed_in)
if (window.matchMedia('(display-mode: standalone)').matches || window.navigator.standalone) {
    document.cookie = `takkie_pwa=1; max-age=${60 * 60 * 24 * 400}; path=/; samesite=lax${location.protocol === 'https:' ? '; secure' : ''}`;
}

const emit = (name, detail) => window.dispatchEvent(new CustomEvent(name, { detail }));

// Na elke actie stuurt de server terug naar de pagina, met de melding in #flash
function showFlash() {
    const element = document.getElementById('flash');

    if (!element) {
        return;
    }

    const { toast, celebration, confetti: tossConfetti } = JSON.parse(element.textContent);
    element.remove();

    if (toast) emit('toast', toast);
    if (tossConfetti) emit('task-completed');
    if (celebration) emit('hero-level-up', celebration);
}

// Verversen op dezelfde pagina past de DOM aan in plaats van hem te vervangen. Wat Alpine beheert, blijft staan.
let polling = false;

document.addEventListener('turbo:before-morph-attribute', (event) => {
    const { attributeName: name } = event.detail;
    const element = event.target;

    if (
        (element.hasAttribute('x-show') && (name === 'style' || name === 'x-cloak')) ||
        element.hasAttribute(`:${name}`) ||
        (name === 'open' && element.matches('details'))
    ) {
        event.preventDefault();
    }
});

document.addEventListener('turbo:before-morph-element', (event) => {
    // tijdens polling blijft staan wat iemand aan het typen of kiezen is
    if (polling && event.detail.newElement && event.target.matches('input:not([type=hidden]), textarea, select')) {
        event.preventDefault();
    }
});

let pollTimer;

function schedulePoll() {
    clearTimeout(pollTimer);
    const interval = Number(document.querySelector('[data-poll]')?.dataset.poll);

    if (interval) {
        pollTimer = setTimeout(poll, interval);
    }
}

let submitting = false;

function poll() {
    if (document.hidden || submitting || !navigator.onLine) {
        schedulePoll();
        return;
    }

    polling = true;
    Turbo.visit(location.href, { action: 'replace', shouldCacheSnapshot: false });
}

document.addEventListener('turbo:submit-start', () => {
    submitting = true;
    polling = false;
    clearTimeout(pollTimer);
});
document.addEventListener('turbo:submit-end', () => {
    submitting = false;
    schedulePoll();
});

document.addEventListener('turbo:load', () => {
    if (!polling && !document.querySelector('[data-dialog-errors]')) {
        emit('close-dialog');
    }

    polling = false;
    // <html> en <meta> horen niet bij de body die Turbo vervangt
    showFlash();
    schedulePoll();
});

document.addEventListener('turbo:before-render', (event) => {
    const page = event.detail.newBody.ownerDocument;
    const theme = page.documentElement.dataset.theme;

    if (theme) {
        document.documentElement.dataset.theme = theme;
    }
});

// Zoeken tijdens het typen
let searchTimer;

document.addEventListener('input', (event) => {
    const form = event.target.closest?.('form[data-live-search]');

    if (form) {
        clearTimeout(searchTimer);
        searchTimer = setTimeout(() => {
            const query = new URLSearchParams([...new FormData(form)].filter(([, value]) => value));
            const url = form.action + (query.size ? `?${query}` : '');
            polling = true; // het zoekveld blijft van de gebruiker
            history.replaceState(history.state, '', url);
            Turbo.visit(url, { action: 'replace', shouldCacheSnapshot: false });
        }, 300);
    }
});

Alpine.data('takkieNotifications', takkieNotifications);
Alpine.data('taskBoard', taskBoard);
Alpine.data('recipeForm', recipeForm);
Alpine.start();

registerPushWorker().catch(() => {});
